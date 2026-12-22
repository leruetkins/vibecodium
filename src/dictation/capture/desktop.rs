use super::{Feed, Signal, Source};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, PoisonError};

pub(in crate::dictation) type Device = cpal::Device;
pub(in crate::dictation) type DeviceId = cpal::DeviceId;

pub(in crate::dictation) struct Capture {
    _stream: Stream,
    pub(in crate::dictation) rate: u32,
    pub(in crate::dictation) device: DeviceId,
    pub(in crate::dictation) name: String,
}

pub(in crate::dictation) fn playable() -> bool {
    true
}

pub(in crate::dictation) fn with_host<T>(work: impl FnOnce(&cpal::Host) -> T) -> T {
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
pub(in crate::dictation) fn devices(source: Source, chosen: &str) -> Vec<Device> {
    with_host(|host| {
        let device = chosen_device(host, chosen);
        match source {
            Source::Microphone => device.or_else(|| host.default_input_device()).into_iter().collect(),
            Source::System => device.map_or_else(|| playback(host), |device| vec![device]),
        }
    })
}

pub(in crate::dictation) fn id(device: &Device) -> Option<DeviceId> {
    device.id().ok()
}

/// True when a specific device is configured in settings but currently absent.
pub(in crate::dictation) fn missing(chosen: &str) -> bool {
    !chosen.is_empty() && with_host(|host| chosen_device(host, chosen).is_none())
}

fn chosen_device(host: &cpal::Host, chosen: &str) -> Option<Device> {
    chosen.parse().ok().and_then(|id| host.device_by_id(&id))
}

pub(in crate::dictation) fn open(device: &Device, source: Source, feed: Feed, samples: Sender<Signal>) -> Result<Capture, String> {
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
