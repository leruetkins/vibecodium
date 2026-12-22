use super::{Feed, Signal, Source};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock, PoisonError};

/// Host-supplied Android audio hooks (implemented via JNI in the mobile core).
pub struct Driver {
    pub playable: fn() -> bool,
    pub start: fn(Source) -> Option<u32>,
    pub stop: fn(Source),
}

static DRIVER: OnceLock<Driver> = OnceLock::new();
static PLAYBACK_RATE: Mutex<Option<Sender<u32>>> = Mutex::new(None);
type Sink = Box<dyn Fn(Option<Vec<f32>>) + Send>;
static SINKS: Mutex<[Option<Sink>; 2]> = Mutex::new([None, None]);

pub fn register(driver: Driver) {
    let _ = DRIVER.set(driver);
}

/// Called by the Java `Recording` layer when a `MediaProjection` playback
/// capture starts (with its sample rate) or fails (`0`).
pub fn playback_ready(rate: i32) {
    if let Some(sender) = PLAYBACK_RATE.lock().unwrap_or_else(PoisonError::into_inner).take() {
        let _ = sender.send(u32::try_from(rate).unwrap_or(0));
    }
}

/// Stores a one-shot waiter for `MediaProjection` sample rate negotiation.
pub fn wait_playback() -> std::sync::mpsc::Receiver<u32> {
    let (sender, receiver) = std::sync::mpsc::channel();
    *PLAYBACK_RATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    receiver
}

/// Delivers raw PCM16 samples from Android `AudioRecord` (or `None` on stream error).
pub fn deliver(lane: i32, samples: Option<&[i16]>) {
    let sinks = SINKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(sink) = usize::try_from(lane).ok().and_then(|lane| sinks.get(lane)).and_then(Option::as_ref) {
        sink(samples.map(|samples| samples.iter().map(|&sample| f32::from(sample) / 32768.0).collect()));
    }
}

#[derive(Clone, PartialEq)]
pub(in crate::dictation) struct Device;
pub(in crate::dictation) type DeviceId = Device;

pub(in crate::dictation) struct Capture {
    pub(in crate::dictation) rate: u32,
    pub(in crate::dictation) device: DeviceId,
    pub(in crate::dictation) name: String,
    source: Source,
}

impl Drop for Capture {
    fn drop(&mut self) {
        SINKS.lock().unwrap_or_else(PoisonError::into_inner)[self.source as usize].take();
        if let Some(driver) = DRIVER.get() {
            (driver.stop)(self.source);
        }
    }
}

pub(in crate::dictation) fn playable() -> bool {
    DRIVER.get().is_some_and(|driver| (driver.playable)())
}

pub(in crate::dictation) fn devices(_: Source, _: &str) -> Vec<Device> {
    vec![Device]
}

pub(in crate::dictation) fn id(_: &Device) -> Option<DeviceId> {
    Some(Device)
}

pub(in crate::dictation) fn missing(_: &str) -> bool {
    false
}

pub(in crate::dictation) fn open(_: &Device, source: Source, feed: Feed, samples: Sender<Signal>) -> Result<Capture, String> {
    let driver = DRIVER.get().ok_or_else(|| "Android audio driver is not registered".to_owned())?;
    let sink: Sink = Box::new(move |sound: Option<Vec<f32>>| {
        let _ = samples.send(sound.map_or(Signal::Broken(feed), |sound| Signal::Sound(feed, sound)));
    });
    SINKS.lock().unwrap_or_else(PoisonError::into_inner)[source as usize] = Some(sink);
    let rate = (driver.start)(source).filter(|&rate| rate > 0);
    let Some(rate) = rate else {
        SINKS.lock().unwrap_or_else(PoisonError::into_inner)[source as usize].take();
        return Err(match source {
            Source::Microphone => "microphone could not be started".to_owned(),
            Source::System => "phone audio could not be captured".to_owned(),
        });
    };
    let name = match source {
        Source::Microphone => "Microphone",
        Source::System => "Phone audio",
    };
    Ok(Capture { rate, device: Device, name: name.to_owned(), source })
}
