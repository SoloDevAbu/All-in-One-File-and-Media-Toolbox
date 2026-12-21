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
    pub source: PathBuf,
    pub options: Options,
    pub status: &'static str,
    pub progress: u8,
    pub output: Option<Output>,
    pub error: Option<String>,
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
    renaming: Option<u64>,
    waiting: VecDeque<Pending>,
    running: HashMap<u64, (Arc<AtomicBool>, bool)>,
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
    pub fn configure(self: &Arc<Self>, limit: usize) -> Result<()> {
        ensure!((1..=4).contains(&limit), "Concurrency must be 1–4");
        self.state.lock().unwrap().limit = limit.min(self.cpu_limit);
        self.dispatch();
        Ok(())
    }
    pub fn enqueue(self: &Arc<Self>, tasks: Vec<Task>) -> Result<()> {
        let mut state = self.state.lock().unwrap();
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
                Operation::Metadata { .. }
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
        for task in tasks {
            state.next += 1;
            // Only unsuccessful terminal updates need the plan for retry. Keep credentials
            // inside Task even while a client is slow to drain updates.
            let mut options = task.options.clone();
            if let Operation::Metadata { edit } = &mut options.operation {
                edit.set.clear();
                edit.remove.clear();
            }
            if let Operation::Rename { edit } = &mut options.operation {
                **edit = Default::default();
            }
            if let Operation::Archive { edit } = &mut options.operation {
                edit.password = Default::default();
                edit.members.clear();
            }
            if let Operation::Pdf { edit } = &mut options.operation {
                **edit = crate::pdf::Edit {
                    mode: edit.mode.clone(),
                    ..Default::default()
                };
            }
            let job = Job {
                id: state.next,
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
    pub fn cancel(&self, id: u64) {
        let mut state = self.state.lock().unwrap();
        if let Some(index) = state.waiting.iter().position(|p| p.job.id == id) {
            let mut pending = state.waiting.remove(index).unwrap();
            pending.job.status = "Cancelled";
            pending.job.for_retry(&pending.task);
            (self.notify)(&pending.job);
        } else if let Some((flag, _)) = state.running.get(&id) {
            flag.store(true, Ordering::Release);
        }
    }
    fn dispatch(self: &Arc<Self>) {
        let mut state = self.state.lock().unwrap();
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
                    return;
                };
                next
            };
            let last = std::cell::Cell::new(None::<Instant>);
            job.status = "Running";
            let highest = std::cell::Cell::new(0);
            let progress = |percent| {
                if percent <= highest.get() {
                    return;
                }
                if last
                    .get()
                    .is_some_and(|stamp| stamp.elapsed() < Duration::from_millis(80))
                {
                    return;
                }
                highest.set(percent);
                last.set(Some(Instant::now()));
                (self.notify)(&Job {
                    progress: percent,
                    ..job.clone()
                })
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
        if self.running.len() >= self.limit {
            return None;
        }
        let image = matches!(
            self.waiting.front()?.task.options.operation,
            Operation::Metadata { .. }
                | Operation::Archive { .. }
                | Operation::Pdf { .. }
                | Operation::Document { .. }
                | Operation::Convert { .. }
                | Operation::Image { .. }
                | Operation::Media { .. }
        );
        if image {
            self.refresh_budget();
            if self.running.values().filter(|(_, image)| *image).count() >= self.image_limit {
                return None;
            }
        }
        let front = self.waiting.front()?;
        if matches!(
            front.task.options.operation,
            Operation::Metadata { .. }
                | Operation::Archive { .. }
                | Operation::Pdf { .. }
                | Operation::Document { .. }
        ) {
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
        self.running.insert(pending.job.id, (flag.clone(), image));
        Some((pending, flag))
    }
}
