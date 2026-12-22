#[cfg(target_os = "android")]
#[path = "capture/android.rs"]
mod platform;
#[cfg(not(target_os = "android"))]
#[path = "capture/desktop.rs"]
mod platform;

pub(super) use platform::{Capture, DeviceId, devices, id, missing, open};
#[cfg(not(target_os = "android"))]
pub(super) use platform::with_host;

#[cfg(target_os = "android")]
pub mod android_audio {
    pub use super::platform::{Driver, deliver, playback_ready, register, wait_playback};
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Microphone,
    System,
}

impl Source {
    pub const CHOICES: &'static [&'static str] = &["microphone", "system", "both"];

    pub fn choices() -> &'static [&'static str] {
        if platform::playable() {
            Self::CHOICES
        } else {
            &["microphone"]
        }
    }

    /// Output device selection for system audio is supported on Windows; macOS
    /// and Linux capture the default output monitor.
    pub const PICKS_OUTPUT: bool = cfg!(windows);

    pub fn key(saved: &str) -> &'static str {
        Self::choices().iter().copied().find(|key| *key == saved).unwrap_or("microphone")
    }

    pub fn chosen(key: &str) -> Vec<Source> {
        match Self::key(key) {
            "system" => vec![Source::System],
            "both" => vec![Source::Microphone, Source::System],
            _ => vec![Source::Microphone],
        }
    }
}

/// Devices chosen in settings; empty means default microphone or all outputs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    pub microphone: String,
    pub playback: String,
}

impl Chosen {
    pub(super) fn of(&self, source: Source) -> &str {
        match source {
            Source::Microphone => &self.microphone,
            Source::System => &self.playback,
        }
    }
}

/// Device feed inside a lane: system audio may open multiple outputs at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Feed {
    pub(super) lane: usize,
    pub(super) index: usize,
}

pub(super) enum Signal {
    Sound(Feed, Vec<f32>),
    Broken(Feed),
}
