use media_toolbox::{files::MAX_BATCH, queue::Job};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Updates {
    order: VecDeque<u64>,
    latest: HashMap<u64, Job>,
    retry: HashMap<u64, (PathBuf, PathBuf, usize)>,
    retry_order: VecDeque<u64>,
}

#[derive(Serialize)]
pub struct Page {
    jobs: Vec<Job>,
    more: bool,
}

impl Updates {
    pub fn can_retry(&self, id: u64, path: &Path) -> bool {
        self.retry
            .get(&id)
            .is_some_and(|(original, _, _)| original == path)
    }
    pub fn placement(&self, id: u64) -> Option<(PathBuf, usize)> {
        self.retry
            .get(&id)
            .map(|(_, folder, index)| (folder.clone(), *index))
    }
    pub fn len(&self) -> usize {
        self.order.len()
    }
    // Only the empty -> nonempty transition needs to wake the webview.
    pub fn push(&mut self, job: &Job) -> bool {
        if matches!(job.status, "Failed" | "Cancelled") {
            let (folder, index) = match &job.options.operation {
                media_toolbox::processing::Operation::Image { edit } => {
                    (edit.relative.clone(), edit.index)
                }
                media_toolbox::processing::Operation::Media { edit } => {
                    (PathBuf::new(), edit.index)
                }
                _ => (PathBuf::new(), 1),
            };
            self.retry
                .insert(job.id, (job.source.clone(), folder, index));
            self.retry_order.push_back(job.id);
            if self.retry_order.len() > MAX_BATCH {
                self.retry.remove(&self.retry_order.pop_front().unwrap());
            }
        }
        let wake = self.order.is_empty();
        if self.latest.insert(job.id, job.clone()).is_none() {
            self.order.push_back(job.id);
        }
        wake
    }
    pub fn drain(&mut self) -> Page {
        let jobs = self
            .order
            .drain(..self.order.len().min(256))
            .map(|id| self.latest.remove(&id).unwrap())
            .collect();
        // A terminal 10,000-job burst can otherwise pin both high-water
        // allocations for the lifetime of the application. Keep retry grants.
        if self.order.is_empty() && self.latest.capacity() > 1024 {
            self.order = VecDeque::new();
            self.latest = HashMap::new();
        }
        Page {
            jobs,
            more: !self.order.is_empty(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_toolbox::processing::{Operation, Options};
    #[test]
    fn coalesces_and_preserves_terminals_across_pages() {
        let mut buffer = Updates::default();
        for id in 1..=10000 {
            let mut job = Job {
                id,
                batch: 1,
                duration: 0,
                source: "source".into(),
                options: Options {
                    operation: Operation::Info,
                    directory: None,
                    suffix: String::new(),
                    overwrite: false,
                    report: false,
                },
                status: "Queued",
                progress: 0,
                output: None,
                error: None,
            };
            assert_eq!(buffer.push(&job), id == 1);
            job.status = "Cancelled";
            assert!(!buffer.push(&job));
        }
        assert_eq!(buffer.len(), 10000);
        assert!(buffer.can_retry(1, Path::new("source")));
        assert!(!buffer.can_retry(1, Path::new("other")));
        let mut total = 0;
        loop {
            let page = buffer.drain();
            assert!(page.jobs.len() <= 256);
            for job in page.jobs {
                total += 1;
                assert_eq!(job.id, total);
                assert_eq!(job.status, "Cancelled");
            }
            if !page.more {
                break;
            }
        }
        assert_eq!(total, 10000);
        assert_eq!(buffer.latest.capacity(), 0);
        assert_eq!(buffer.order.capacity(), 0);
        assert!(buffer.can_retry(1, Path::new("source")));
    }
}
