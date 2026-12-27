use crate::{
    files::MAX_BATCH,
    processing::{process, JobContext, Operation, Options, Output, Task},
};
use anyhow::{ensure, Result};
use serde::Serialize;
use std::time::{Duration, Instant};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

#[derive(Serialize, Clone, Debug)]
pub struct Job {
    pub id: u64,
    pub batch: u64,
    pub duration: u64,
    pub source: PathBuf,
    pub options: Options,
    pub status: &'static str,
    pub progress: u8,
    pub output: Option<Output>,
    pub error: Option<String>,
}
impl Options {
    fn snapshot(&self) -> Options {
        let operation = match &self.operation {
            Operation::Workflow { ticket } => Operation::Workflow {
                ticket: crate::workflow::Ticket {
                    run: None,
                    ..ticket.clone()
                },
            },
            Operation::Vision { edit } => Operation::Vision {
                edit: Box::new(crate::vision::Edit {
                    model: edit.model.clone(),
                    format: edit.format.clone(),
                    ..Default::default()
                }),
            },
            Operation::Metadata { edit } => Operation::Metadata {
                edit: Box::new(crate::metadata::Edit {
                    action: edit.action.clone(),
                    ..Default::default()
                }),
            },
            Operation::Rename { .. } => Operation::Rename {
                edit: Default::default(),
            },
            Operation::Archive { edit } => Operation::Archive {
                edit: Box::new(crate::archive::Edit {
                    action: edit.action.clone(),
                    format: edit.format.clone(),
                    level: edit.level,
                    max_mib: edit.max_mib,
                    max_entries: edit.max_entries,
                    ..Default::default()
                }),
            },
            Operation::Pdf { edit } => Operation::Pdf {
                edit: Box::new(crate::pdf::Edit {
                    mode: edit.mode.clone(),
                    ..Default::default()
                }),
            },
            _ => self.operation.clone(),
        };
        Options {
            operation,
            directory: self.directory.clone(),
            suffix: self.suffix.clone(),
            overwrite: self.overwrite,
            report: self.report,
        }
    }
}
impl Job {
    fn for_retry(&mut self, task: &Task) {
        if let Operation::Pdf { edit } = &task.options.operation {
            let mut edit = edit.clone();
            edit.password = Default::default();
            edit.new_password = Default::default();
            self.options.operation = Operation::Pdf { edit };
        }
    }
}
struct Pending {
    job: Job,
    task: Task,
}
#[derive(Default)]
struct State {
    installing: bool,
    paused: bool,
    renaming: Option<u64>,
    waiting: VecDeque<Pending>,
    running: HashMap<u64, (Arc<AtomicBool>, bool, u64)>,
    workers: usize,
    image_limit: usize,
    media: std::collections::HashMap<u64, bool>,
    refreshed: Option<Instant>,
    next: u64,
    limit: usize,
}
pub struct Queue {
    state: Mutex<State>,
    cpu_limit: usize,
    notify: Box<dyn Fn(&Job) + Send + Sync>,
}
impl Queue {
    pub fn new(notify: impl Fn(&Job) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            cpu_limit: std::thread::available_parallelism()
                .map_or(1, usize::from)
                .saturating_sub(1)
                .clamp(1, 4),
            state: Mutex::new(State {
                limit: 1,
                ..Default::default()
            }),
            notify: Box::new(notify),
        })
    }
    pub fn busy(&self) -> bool {
        let state = self.state.lock().unwrap();
        !state.waiting.is_empty() || !state.running.is_empty()
    }
    // Check and reserve under the same lock as enqueue. A job that started
    // and finished during a download must also defer installation (history).
    pub fn idle_epoch(&self) -> Result<u64> {
        let s = self.state.lock().unwrap();
        ensure!(
            !s.installing && s.waiting.is_empty() && s.running.is_empty(),
            "Wait for the queue to finish"
        );
        Ok(s.next)
    }
    pub fn install_if_idle<T>(&self, epoch: u64, install: impl FnOnce() -> Result<T>) -> Result<T> {
        {
            let mut s = self.state.lock().unwrap();
            ensure!(
                !s.installing && s.next == epoch && s.waiting.is_empty() && s.running.is_empty(),
                "Queue changed. Install again after processing."
            );
            s.installing = true;
        }
        let result = install();
        self.state.lock().unwrap().installing = false;
        result
    }
    pub fn configure(self: &Arc<Self>, limit: usize) -> Result<()> {
        ensure!((1..=4).contains(&limit), "Concurrency must be 1–4");
        self.state.lock().unwrap().limit = limit.min(self.cpu_limit);
        self.dispatch();
        Ok(())
    }
    pub fn enqueue(self: &Arc<Self>, tasks: Vec<Task>) -> Result<()> {
        self.enqueue_batch(tasks, None)
    }
    pub fn enqueue_batch(self: &Arc<Self>, tasks: Vec<Task>, batch: Option<u64>) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        ensure!(!state.installing, "An update is being installed");
        ensure!(
            !tasks.is_empty()
                && tasks.len() + state.waiting.len() + state.running.len() <= MAX_BATCH,
            "Queue accepts up to 16,384 active files"
        );
        if tasks
            .iter()
            .any(|t| matches!(t.options.operation, Operation::Rename { .. }))
        {
            ensure!(
                tasks.len() == 1 && state.running.is_empty() && state.waiting.is_empty(),
                "Wait for other jobs before renaming"
            );
        }
        if tasks.iter().any(|t| {
            matches!(
                t.options.operation,
                Operation::Workflow { .. }
                    | Operation::Vision { .. }
                    | Operation::Metadata { .. }
                    | Operation::Archive { .. }
                    | Operation::Pdf { .. }
                    | Operation::Document { .. }
                    | Operation::Convert { .. }
                    | Operation::Image { .. }
                    | Operation::Media { .. }
            )
        }) {
            state.refresh_budget();
        }
        let batch = batch.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros() as u64
        });
        for task in tasks {
            if let Operation::Workflow { ticket } = &task.options.operation {
                ticket.accepted()
            }
            state.next += 1;
            // Only unsuccessful terminal updates need the plan for retry. Keep credentials
            // inside Task even while a client is slow to drain updates.
            let options = task.options.snapshot();
            let job = Job {
                id: state.next,
                batch,
                duration: 0,
                source: task.source.clone(),
                options,
                status: "Queued",
                progress: 0,
                output: None,
                error: None,
            };
            (self.notify)(&job);
            state.waiting.push_back(Pending { job, task });
        }
        drop(state);
        self.dispatch();
        Ok(())
    }
    pub fn pause(self: &Arc<Self>, paused: bool) {
        self.state.lock().unwrap().paused = paused;
        if !paused {
            self.dispatch()
        }
    }
    pub fn reorder(&self, id: u64, before: u64) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        let q = &mut state.waiting;
        let from = q
            .iter()
            .position(|p| p.job.id == id)
            .ok_or_else(|| anyhow::anyhow!("Job is no longer pending"))?;
        let to = q
            .iter()
            .position(|p| p.job.id == before)
            .ok_or_else(|| anyhow::anyhow!("Target already started"))?;
        let item = q.remove(from).unwrap();
        q.insert(to, item);
        Ok(())
    }
    pub fn cancel_all(&self) {
        self.cancel_batch(None)
    }
    pub fn cancel_batch(&self, batch: Option<u64>) {
        let mut state = self.state.lock().unwrap();
        for (flag, _, group) in state.running.values() {
            if batch.is_some_and(|b| b != *group) {
                continue;
            }
            flag.store(true, Ordering::Release)
        }
        state.waiting.retain_mut(|item| {
            if batch.is_some_and(|b| b != item.job.batch) {
                return true;
            }
            item.job.status = "Cancelled";
            item.job.for_retry(&item.task);
            (self.notify)(&item.job);
            false
        });
    }
    pub fn cancel(&self, id: u64) {
        let mut state = self.state.lock().unwrap();
        if let Some(index) = state.waiting.iter().position(|p| p.job.id == id) {
            let mut pending = state.waiting.remove(index).unwrap();
            pending.job.status = "Cancelled";
            pending.job.for_retry(&pending.task);
            (self.notify)(&pending.job);
        } else if let Some((flag, _, _)) = state.running.get(&id) {
            flag.store(true, Ordering::Release);
        }
    }
    fn dispatch(self: &Arc<Self>) {
        let mut state = self.state.lock().unwrap();
        if state.paused {
            return;
        }
        let desired = state.limit.min(state.running.len() + state.waiting.len());
        while state.workers < desired {
            state.workers += 1;
            let queue = self.clone();
            tauri::async_runtime::spawn_blocking(move || queue.worker());
        }
    }
    fn worker(&self) {
        loop {
            let (Pending { mut job, task }, cancel) = {
                let mut state = self.state.lock().unwrap();
                let Some(next) = state.next_task() else {
                    state.workers -= 1;
                    if state.waiting.is_empty() && state.waiting.capacity() > 1024 {
                        state.waiting = VecDeque::new();
                    }
                    return;
                };
                next
            };
            let started = Instant::now();
            let last = std::cell::Cell::new(None::<Instant>);
            job.status = "Running";
            // The synchronous callback borrows this worker's snapshot. Only
            // the receiving update buffer needs to own a separate copy.
            let running = std::cell::RefCell::new(job);
            let progress = |percent| {
                if percent <= running.borrow().progress {
                    return;
                }
                if last
                    .get()
                    .is_some_and(|stamp| stamp.elapsed() < Duration::from_millis(80))
                {
                    return;
                }
                let mut current = running.borrow_mut();
                current.progress = percent;
                last.set(Some(Instant::now()));
                (self.notify)(&current)
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                process(
                    &task,
                    &JobContext {
                        cancel: &cancel,
                        progress: &progress,
                    },
                )
            }))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Processing interrupted")));
            let mut job = running.into_inner();
            job.duration = started.elapsed().as_millis() as u64;
            match result {
                Ok(output) => {
                    job.output = Some(output);
                    job.status = "Completed";
                    job.progress = 100;
                }
                Err(ref e)
                    if cancel.load(Ordering::Acquire)
                        && !e.to_string().starts_with("Recovery required") =>
                {
                    job.status = "Cancelled"
                }
                Err(error) => {
                    job.status = "Failed";
                    job.error = Some(format!("{error:#}"));
                }
            }
            if job.status != "Completed" {
                // Failed and cancelled jobs have no committed output.
                job.progress = 0;
                job.for_retry(&task)
            }
            (self.notify)(&job);
            let mut state = self.state.lock().unwrap();
            state.running.remove(&job.id);
            state.media.remove(&job.id);
        }
    }
}

impl State {
    fn refresh_budget(&mut self) {
        if self
            .refreshed
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        let mut system = sysinfo::System::new();
        system.refresh_memory();
        // Reserve half of available RAM. Allow for codec buffers and orientation copies.
        self.image_limit =
            (system.available_memory() / (2 * 768 * 1024 * 1024)).clamp(1, 4) as usize;
        self.refreshed = Some(Instant::now());
    }
    fn next_task(&mut self) -> Option<(Pending, Arc<AtomicBool>)> {
        if self
            .renaming
            .is_some_and(|id| self.running.contains_key(&id))
        {
            return None;
        }
        self.renaming = None;
        if self.paused || self.running.len() >= self.limit {
            return None;
        }
        let image = matches!(
            self.waiting.front()?.task.options.operation,
            Operation::Workflow { .. }
                | Operation::Vision { .. }
                | Operation::Metadata { .. }
                | Operation::Archive { .. }
                | Operation::Pdf { .. }
                | Operation::Document { .. }
                | Operation::Convert { .. }
                | Operation::Image { .. }
                | Operation::Media { .. }
        );
        if image {
            self.refresh_budget();
            if self.running.values().filter(|(_, image, _)| *image).count() >= self.image_limit {
                return None;
            }
        }
        let front = self.waiting.front()?;
        if matches!(&front.task.options.operation, Operation::Workflow{ticket} if ticket.exclusive())
            || matches!(
                front.task.options.operation,
                Operation::Vision { .. }
                    | Operation::Metadata { .. }
                    | Operation::Archive { .. }
                    | Operation::Pdf { .. }
                    | Operation::Document { .. }
            )
        {
            if !self.media.is_empty() {
                return None;
            }
            self.media.insert(front.job.id, false);
        }
        if let Operation::Media { edit } = &front.task.options.operation {
            // One hardware session. Limit concurrent software decoders by mode and memory.
            let parallel = self.limit >= 3
                && self.image_limit >= 4
                && edit.mode == "performance"
                && !matches!(edit.video.as_str(), "auto" | "h264" | "hevc")
                && edit.extra.is_empty();
            if self.media.len()
                >= if parallel && self.media.values().all(|allowed| *allowed) {
                    2
                } else {
                    1
                }
            {
                return None;
            }
            self.media.insert(front.job.id, parallel);
        }
        if matches!(front.task.options.operation, Operation::Rename { .. }) {
            self.renaming = Some(front.job.id);
        }
        let pending = self.waiting.pop_front()?;
        let flag = Arc::new(AtomicBool::new(false));
        self.running
            .insert(pending.job.id, (flag.clone(), image, pending.job.batch));
        Some((pending, flag))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_reservation_excludes_jobs_and_releases_after_failure() {
        let q = Queue::new(|_| {});
        let epoch = q.idle_epoch().unwrap();
        q.state
            .lock()
            .unwrap()
            .running
            .insert(1, (Arc::default(), false, 1));
        assert!(q.install_if_idle(epoch, || Ok(())).is_err());
        q.state.lock().unwrap().running.clear();
        q.state.lock().unwrap().next += 1;
        assert!(q.install_if_idle(epoch, || Ok(())).is_err());
        let fresh = q.idle_epoch().unwrap();
        let result: Result<()> = q.install_if_idle(fresh, || {
            assert!(q.idle_epoch().is_err());
            assert!(q
                .enqueue(vec![])
                .unwrap_err()
                .to_string()
                .contains("update"));
            anyhow::bail!("installer failed")
        });
        assert!(result.is_err());
        assert_eq!(q.idle_epoch().unwrap(), fresh);
    }
    #[test]
    fn large_selection_stays_out_of_notifications() {
        let options = Options {
            operation: Operation::Archive {
                edit: Box::new(crate::archive::Edit {
                    action: "extract".into(),
                    format: "zip".into(),
                    selected: vec!["entry".into(); 10_000],
                    members: vec![("path".into(), "name".into()); 10_000],
                    ..Default::default()
                }),
            },
            directory: None,
            report: false,
            suffix: String::new(),
            overwrite: false,
        };
        let snapshot = options.snapshot();
        assert!(serde_json::to_vec(&snapshot).unwrap().len() < 512);
        let Operation::Archive { edit } = snapshot.operation else {
            panic!()
        };
        assert_eq!(edit.selected.capacity(), 0);
        assert_eq!(edit.members.capacity(), 0);
        assert_eq!(edit.action, "extract");
        let Operation::Archive { edit } = options.operation else {
            panic!()
        };
        assert_eq!(edit.selected.len(), 10_000);
    }
}
