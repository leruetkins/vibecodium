use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, DeviceId, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Microphone,
    System,
}

impl Source {
    pub const CHOICES: &'static [&'static str] = if cfg!(target_os = "android") {
        &["microphone"]
    } else {
        &["microphone", "system", "both"]
    };
    /// Output device selection for system audio is supported on Windows; macOS
    /// and Linux capture the default output monitor.
    pub const PICKS_OUTPUT: bool = cfg!(windows);

    pub fn key(saved: &str) -> &'static str {
        Self::CHOICES.iter().copied().find(|key| *key == saved).unwrap_or("microphone")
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

pub(super) struct Capture {
    _stream: Stream,
    pub(super) rate: u32,
    pub(super) device: DeviceId,
    pub(super) name: String,
}

pub(super) enum Signal {
    Sound(Feed, Vec<f32>),
    Broken(Feed),
}

pub(super) fn with_host<T>(work: impl FnOnce(&cpal::Host) -> T) -> T {
    static HOST: Mutex<Option<cpal::Host>> = Mutex::new(None);
    let mut slot = HOST.lock().unwrap_or_else(PoisonError::into_inner);
    let host = match slot.take() {
        Some(host) if !stale(&host) => slot.insert(host),
        _ => slot.insert(cpal::default_host()),
    };
    work(host)
}

fn stale(host: &cpal::Host) -> bool {
    cpal::available_hosts().first() != Some(&host.id()) || host.devices().is_err()
}

/// Devices to capture now: the chosen device if connected, or the fallback.
pub(super) fn devices(source: Source, chosen: &str) -> Vec<Device> {
    with_host(|host| {
        let device = chosen_device(host, chosen);
        match source {
            Source::Microphone => device.or_else(|| host.default_input_device()).into_iter().collect(),
            Source::System => device.map_or_else(|| playback(host), |device| vec![device]),
        }
    })
}

/// True when a specific device is configured in settings but currently absent.
pub(super) fn missing(chosen: &str) -> bool {
    !chosen.is_empty() && with_host(|host| chosen_device(host, chosen).is_none())
}

fn chosen_device(host: &cpal::Host, chosen: &str) -> Option<Device> {
    chosen.parse().ok().and_then(|id| host.device_by_id(&id))
}

pub(super) fn open(device: &Device, source: Source, feed: Feed, samples: Sender<Signal>) -> Result<Capture, String> {
    let id = device.id().map_err(|error| error.to_string())?;
    let name = device.description().map(|description| description.name().to_owned()).unwrap_or_else(|_| id.to_string());
    let supported = match source {
        Source::Microphone => device.default_input_config(),
        Source::System => device.default_output_config().or_else(|_| device.default_input_config()),
    };
    let supported = supported.map_err(|error| error.to_string())?;
    let rate = supported.sample_rate();
    let channels = usize::from(supported.channels()).max(1);
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let stream = match format {
        SampleFormat::F32 => build::<f32>(device, config, channels, feed, samples),
        SampleFormat::I16 => build::<i16>(device, config, channels, feed, samples),
        SampleFormat::I32 => build::<i32>(device, config, channels, feed, samples),
        SampleFormat::U16 => build::<u16>(device, config, channels, feed, samples),
        other => Err(format!("unsupported sample format {other}")),
    }?;
    stream.play().map_err(|error| error.to_string())?;
    Ok(Capture { _stream: stream, rate, device: id, name })
}

#[cfg(target_os = "linux")]
fn playback(host: &cpal::Host) -> Vec<Device> {
    let monitor = || {
        let monitor = format!("{}.monitor", host.default_output_device()?.id().ok()?).parse().ok()?;
        host.device_by_id(&monitor)
    };
    monitor().into_iter().collect()
}

/// Capture all active outputs on Windows when no specific output is chosen,
/// because calls or media may route to headphones rather than the default output.
#[cfg(windows)]
fn playback(host: &cpal::Host) -> Vec<Device> {
    host.output_devices().map(Iterator::collect).unwrap_or_default()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn playback(host: &cpal::Host) -> Vec<Device> {
    host.default_output_device().into_iter().collect()
}

fn build<T: SizedSample>(device: &Device, config: StreamConfig, channels: usize, feed: Feed, samples: Sender<Signal>) -> Result<Stream, String>
where
    f32: FromSample<T>,
{
    let broken = samples.clone();
    let data = move |data: &[T], _: &cpal::InputCallbackInfo| {
        let mono = data.chunks(channels).map(|frame| frame.iter().map(|&sample| f32::from_sample_(sample)).sum::<f32>() / frame.len() as f32);
        let _ = samples.send(Signal::Sound(feed, mono.collect()));
    };
    let error = move |error: cpal::Error| match error.kind() {
        ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated => {
            let _ = broken.send(Signal::Broken(feed));
        }
        ErrorKind::Xrun => {}
        _ => eprintln!("[dictation] audio capture: {error}"),
    };
    device.build_input_stream(config, data, error, None).map_err(|error| error.to_string())
}
