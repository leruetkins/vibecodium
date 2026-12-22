use super::Wake;
use super::threads;
use crate::speech::{self, Failure, Tier};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Clone, Debug, PartialEq)]
pub enum DownloadError {
    Unsupported,
    Network(String),
    Corrupt(String),
    Disk(String),
    Thread(String),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Progress {
    #[default]
    Idle,
    Running { done: u64, total: u64 },
    Failed(DownloadError),
}

#[derive(Default)]
pub(super) struct Downloads {
    progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
}

impl Downloads {
    pub(super) fn progress(&self) -> Progress {
        self.progress.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(super) fn start(&self, root: PathBuf, tier: Tier, english: bool, wake: Wake) -> Option<JoinHandle<()>> {
        if matches!(self.progress(), Progress::Running { .. }) {
            return None;
        }
        self.cancel.store(false, Ordering::Relaxed);
        let (progress, cancel) = (Arc::clone(&self.progress), Arc::clone(&self.cancel));
        let set = move |value: Progress| {
            *progress.lock().unwrap_or_else(|e| e.into_inner()) = value;
            wake();
        };
        set(Progress::Running { done: 0, total: speech::missing_bytes(&root, tier, english) });
        let job = move || {
            let mut shown = 0;
            let mut step = |done: u64, total: u64| {
                let percent = done * 100 / total.max(1);
                if percent != shown {
                    shown = percent;
                    set(Progress::Running { done, total });
                }
            };
            let result = speech::install(&root, tier, english, &mut step, &cancel);
            set(match result {
                Ok(()) | Err(Failure::Cancelled) => Progress::Idle,
                Err(failure) => Progress::Failed(describe(failure)),
            });
        };
        match threads::background("dictation model download", job) {
            Ok(handle) => Some(handle),
            Err(error) => {
                *self.progress.lock().unwrap_or_else(|e| e.into_inner()) = Progress::Failed(DownloadError::Thread(error.to_string()));
                None
            }
        }
    }

    pub(super) fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for Downloads {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn describe(failure: Failure) -> DownloadError {
    match failure {
        Failure::Unsupported => DownloadError::Unsupported,
        Failure::Network(message) => DownloadError::Network(message),
        Failure::Corrupt(url) => DownloadError::Corrupt(url),
        Failure::Disk(error) => DownloadError::Disk(error.to_string()),
        Failure::Cancelled => DownloadError::Thread("cancelled".to_owned()),
    }
}
