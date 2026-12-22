mod capture;
mod devices;
mod download;
mod listen;
mod live;
mod shared;
pub(crate) mod threads;
mod wait;

use crate::speech::{self, Tier};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[cfg(target_os = "android")]
pub use capture::android_audio;
pub use capture::{Chosen, Source};
pub use devices::{AudioDevice, AudioDevices};
pub use download::{DownloadError, Progress};
pub use live::{DeviceNotice, Level};
pub use shared::{DictationError, Heard, Phase};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct Dictation {
    inner: Arc<Inner>,
}

struct Inner {
    root: PathBuf,
    wake: Wake,
    shared: Arc<Mutex<Heard>>,
    downloads: download::Downloads,
    watch: devices::Watch,
    worker: Mutex<Option<listen::Worker>>,
    download_thread: Mutex<Option<JoinHandle<()>>>,
}

impl Dictation {
    pub fn new(data_dir: &Path) -> Dictation {
        Self::with_wake(data_dir, Arc::new(|| {}))
    }

    pub fn with_wake(data_dir: &Path, wake: Wake) -> Dictation {
        let root = speech::root(data_dir);
        speech::tidy(&root);
        Dictation {
            inner: Arc::new(Inner {
                root,
                wake,
                shared: Arc::default(),
                downloads: download::Downloads::default(),
                watch: devices::Watch::default(),
                worker: Mutex::new(None),
                download_thread: Mutex::new(None),
            }),
        }
    }

    pub fn watch(&self, on: bool) {
        self.inner.watch.set(on);
    }

    pub fn audio_devices(&self) -> AudioDevices {
        self.inner.watch.list()
    }

    pub fn ready(&self, english: bool) -> bool {
        !matches!(self.progress(), Progress::Running { .. }) && self.installed(english).is_some()
    }

    pub fn installed(&self, english: bool) -> Option<Tier> {
        speech::installed(&self.inner.root, english)
    }

    pub fn progress(&self) -> Progress {
        self.inner.downloads.progress()
    }

    pub fn download(&self, tier: Tier, english: bool) {
        if let Some(handle) = self.inner.downloads.start(self.inner.root.clone(), tier, english, Arc::clone(&self.inner.wake)) {
            let mut slot = self.inner.download_thread.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(previous) = slot.replace(handle) {
                let _ = previous.join();
            }
        }
    }

    pub fn cancel(&self) {
        self.inner.downloads.cancel();
    }

    pub fn remove(&self) -> io::Result<()> {
        self.inner.downloads.cancel();
        if let Some(handle) = self.inner.download_thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
        self.close();
        speech::remove(&self.inner.root)
    }

    pub fn disk(&self) -> u64 {
        speech::disk_bytes(&self.inner.root)
    }

    pub fn missing_bytes(&self, tier: Tier, english: bool) -> u64 {
        speech::missing_bytes(&self.inner.root, tier, english)
    }

    pub fn start(&self, sources: Vec<Source>, chosen: Chosen, terms: Vec<String>, english: bool) {
        let round = {
            let mut shared = self.inner.shared.lock().unwrap_or_else(|e| e.into_inner());
            shared.phase = Phase::Loading;
            shared.round += 1;
            shared.round
        };
        let mut worker = self.inner.worker.lock().unwrap_or_else(|e| e.into_inner());
        if !worker.as_ref().is_some_and(listen::Worker::alive) {
            if let Some(old) = worker.take() {
                old.close();
            }
            *worker = listen::Worker::spawn(self.inner.root.clone(), Arc::clone(&self.inner.shared), Arc::clone(&self.inner.wake));
        }
        if !worker.as_ref().is_some_and(|worker| worker.send(shared::Order::Start(sources, chosen, terms, english, round))) {
            let mut shared = self.inner.shared.lock().unwrap_or_else(|e| e.into_inner());
            shared.phase = Phase::Off;
            shared.error = Some(DictationError::Failed("could not start the dictation worker".to_owned()));
            drop(shared);
            (self.inner.wake)();
        }
    }

    pub fn choose(&self, chosen: Chosen) {
        if let Some(worker) = self.inner.worker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            worker.send(shared::Order::Choose(chosen));
        }
    }

    pub fn pause(&self) {
        if let Some(worker) = self.inner.worker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            worker.send(shared::Order::Pause);
        }
    }

    pub fn stop(&self) {
        if let Some(worker) = self.inner.worker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            worker.send(shared::Order::Stop);
        }
    }

    /// Aborts the current dictation round without waiting for pending accurate phrases.
    pub fn discard(&self) {
        {
            let mut shared = self.inner.shared.lock().unwrap_or_else(|e| e.into_inner());
            shared.round += 1;
            shared.phase = Phase::Off;
            shared.updates.clear();
            shared.levels.clear();
            shared.error = None;
        }
        if let Some(worker) = self.inner.worker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            worker.send(shared::Order::Stop);
        }
        (self.inner.wake)();
    }

    pub fn take(&self) -> Heard {
        let mut shared = self.inner.shared.lock().unwrap_or_else(|e| e.into_inner());
        let (phase, levels, round) = (shared.phase, shared.levels.clone(), shared.round);
        std::mem::replace(&mut *shared, Heard { phase, levels, round, ..Heard::default() })
    }

    pub fn close(&self) {
        if let Some(worker) = self.inner.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            worker.close();
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.downloads.cancel();
        if let Some(worker) = self.worker.get_mut().unwrap_or_else(|e| e.into_inner()).take() {
            worker.close();
        }
    }
}
