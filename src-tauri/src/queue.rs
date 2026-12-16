use crate::processing::{process, JobContext, Options, Output, Task};
use anyhow::{ensure, Result};
use serde::Serialize;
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
struct Pending {
    job: Job,
    task: Task,
}
#[derive(Default)]
struct State {
    waiting: VecDeque<Pending>,
    running: HashMap<u64, Arc<AtomicBool>>,
    next: u64,
    limit: usize,
}
pub struct Queue {
    state: Mutex<State>,
    notify: Box<dyn Fn(&Job) + Send + Sync>,
}
impl Queue {
    pub fn new(notify: impl Fn(&Job) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                limit: 2,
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
        self.state.lock().unwrap().limit = limit;
        self.dispatch();
        Ok(())
    }
    pub fn enqueue(self: &Arc<Self>, tasks: Vec<Task>) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        ensure!(
            !tasks.is_empty() && tasks.len() + state.waiting.len() + state.running.len() <= 200,
            "Queue accepts up to 200 active files"
        );
        for task in tasks {
            state.next += 1;
            let job = Job {
                id: state.next,
                source: task.source.clone(),
                options: task.options.clone(),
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
            (self.notify)(&pending.job);
        } else if let Some(flag) = state.running.get(&id) {
            flag.store(true, Ordering::Release);
        }
    }
    fn dispatch(self: &Arc<Self>) {
        let mut state = self.state.lock().unwrap();
        while state.running.len() < state.limit {
            let Some(Pending { mut job, task }) = state.waiting.pop_front() else {
                break;
            };
            let cancel = Arc::new(AtomicBool::new(false));
            state.running.insert(job.id, cancel.clone());
            let queue = self.clone();
            tauri::async_runtime::spawn_blocking(move || {
                job.status = "Running";
                let progress = |percent| {
                    (queue.notify)(&Job {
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
                    Err(_) if cancel.load(Ordering::Acquire) => job.status = "Cancelled",
                    Err(error) => {
                        job.status = "Failed";
                        job.error = Some(format!("{error:#}"));
                    }
                }
                (queue.notify)(&job);
                queue.state.lock().unwrap().running.remove(&job.id);
                queue.dispatch();
            });
        }
    }
}
