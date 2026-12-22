use super::capture::{Chosen, Source};
use super::live::{DeviceNotice, Level};
use super::Wake;
use crate::speech::Update;
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Off,
    Loading,
    Listening,
    Paused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DictationError {
    MicrophoneDenied,
    Failed(String),
    Muted,
}

#[derive(Default)]
pub struct Heard {
    pub phase: Phase,
    pub updates: Vec<(Option<Source>, Update)>,
    pub error: Option<DictationError>,
    pub notice: Option<DeviceNotice>,
    pub levels: Vec<Level>,
    pub(super) round: u64,
}

pub(super) enum Order {
    Start(Vec<Source>, Chosen, Vec<String>, bool, u64),
    Choose(Chosen),
    Stop,
    Pause,
}

pub(super) struct Out<'a> {
    pub(super) shared: &'a Mutex<Heard>,
    pub(super) wake: &'a Wake,
    pub(super) round: u64,
}

impl Out<'_> {
    pub(super) fn publish(&self, change: impl FnOnce(&mut Heard)) {
        let mut heard = self.lock();
        if heard.round != self.round {
            return;
        }
        change(&mut heard);
        drop(heard);
        (self.wake)();
    }

    pub(super) fn notify(&self, notice: DeviceNotice) {
        self.lock().notice = Some(notice);
        (self.wake)();
    }

    pub(super) fn held(&self) -> bool {
        self.lock().round != self.round
    }

    fn lock(&self) -> MutexGuard<'_, Heard> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }
}
