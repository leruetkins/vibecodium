use super::capture::{self, Capture, Chosen, Feed, Signal, Source};
use crate::speech::Session;
use cpal::DeviceId;
use cpal::traits::DeviceTrait;
use std::sync::mpsc::Sender;
use std::time::Instant;

const FLOOR_DB: f32 = -60.0;
pub(super) const SEGMENTS: u8 = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    pub source: Source,
    pub value: u8,
    pub lost: bool,
    pub devices: Vec<String>,
}

/// Device fallback status: shown when a chosen device is missing and dictation
/// fell back to another device, and cleared when the device returns or dictation stops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceNotice {
    Show(Vec<(Source, String)>),
    Clear,
}

pub(super) struct Live<'a> {
    pub(super) sources: &'a [Source],
    chosen: Chosen,
    signals: Sender<Signal>,
    lanes: Vec<Vec<Option<Capture>>>,
    peaks: Vec<f32>,
    refused: Vec<DeviceId>,
    told: Vec<(Source, String)>,
    /// Start of track clocks: audio is captured from this moment even while models load.
    pub(super) started: Instant,
}

impl<'a> Live<'a> {
    pub(super) fn open(sources: &'a [Source], chosen: Chosen, signals: Sender<Signal>) -> Result<Live<'a>, String> {
        let lanes = sources.iter().map(|_| Vec::new()).collect();
        let mut live = Live {
            sources,
            chosen,
            signals,
            lanes,
            peaks: vec![0.0; sources.len()],
            refused: Vec::new(),
            told: Vec::new(),
            started: Instant::now(),
        };
        for (lane, &source) in sources.iter().enumerate() {
            let (_, failure) = live.sync(lane, source);
            if live.lanes[lane].is_empty() {
                let detail = failure.unwrap_or_else(|| "no audio device".to_owned());
                return Err(format!("{source:?}: {detail}"));
            }
        }
        live.started = Instant::now();
        Ok(live)
    }

    pub(super) fn rates(&self) -> Vec<Vec<u32>> {
        self.lanes
            .iter()
            .map(|feeds| feeds.iter().map(|capture| capture.as_ref().map_or(16_000, |capture| capture.rate)).collect())
            .collect()
    }

    /// Updates peak meters or drops broken streams; returns `true` if a stream broke.
    pub(super) fn record(&mut self, signal: &Signal) -> bool {
        match signal {
            Signal::Sound(feed, samples) => {
                self.peaks[feed.lane] = samples.iter().fold(self.peaks[feed.lane], |peak, sample| peak.max(sample.abs()));
                false
            }
            Signal::Broken(feed) => {
                if let Some(slot) = self.lanes[feed.lane].get_mut(feed.index) {
                    *slot = None;
                }
                true
            }
        }
    }

    pub(super) fn take(&mut self, signal: Signal, session: &mut Session) -> bool {
        let broken = self.record(&signal);
        if let Signal::Sound(feed, samples) = signal {
            session.push(feed.lane, feed.index, &samples);
        }
        broken
    }

    /// Reconciles live streams with connected devices: opens newly plugged
    /// devices and drops disconnected ones.
    pub(super) fn follow(&mut self, session: &mut Session) {
        let sources = self.sources;
        for (lane, &source) in sources.iter().enumerate() {
            for (index, rate) in self.sync(lane, source).0 {
                if let Err(error) = session.retune(lane, index, rate) {
                    eprintln!("[dictation] {source:?} retune failed: {error}");
                    self.lanes[lane][index] = None;
                }
            }
        }
    }

    fn sync(&mut self, lane: usize, source: Source) -> (Vec<(usize, u32)>, Option<String>) {
        let devices = capture::devices(source, self.chosen.of(source));
        let ids: Vec<Option<DeviceId>> = devices.iter().map(|device| device.id().ok()).collect();
        let present = |id: &DeviceId| ids.iter().flatten().any(|known| known == id);
        let feeds = &mut self.lanes[lane];
        for slot in feeds.iter_mut() {
            slot.take_if(|capture| !present(&capture.device));
        }
        self.refused.retain(present);
        let (mut opened, mut failure) = (Vec::new(), None);
        for (device, id) in devices.iter().zip(ids.iter()) {
            let Some(id) = id else { continue };
            if feeds.iter().flatten().any(|capture| capture.device == *id) {
                continue;
            }
            let index = feeds.iter().position(Option::is_none).unwrap_or(feeds.len());
            match capture::open(device, source, Feed { lane, index }, self.signals.clone()) {
                Ok(capture) => {
                    opened.push((index, capture.rate));
                    if index == feeds.len() {
                        feeds.push(None);
                    }
                    feeds[index] = Some(capture);
                }
                Err(error) => {
                    if !self.refused.contains(id) {
                        eprintln!("[dictation] {source:?} was not opened: {error}");
                        self.refused.push(id.clone());
                    }
                    failure = Some(error);
                }
            }
        }
        (opened, failure)
    }

    pub(super) fn choose(&mut self, chosen: Chosen) {
        self.chosen = chosen;
    }

    pub(super) fn notice(&mut self) -> Option<DeviceNotice> {
        let current: Vec<(Source, String)> = self
            .sources
            .iter()
            .zip(&self.lanes)
            .filter(|&(&source, _)| capture::missing(self.chosen.of(source)))
            .map(|(&source, feeds)| match source {
                Source::Microphone => {
                    let using = feeds.iter().flatten().next().map(|capture| capture.name.clone()).unwrap_or_default();
                    (Source::Microphone, using)
                }
                Source::System => (Source::System, String::new()),
            })
            .collect();
        let before = std::mem::replace(&mut self.told, current.clone());
        match (before == current, current.is_empty()) {
            (true, _) => None,
            (false, false) => Some(DeviceNotice::Show(current)),
            (false, true) => Some(DeviceNotice::Clear),
        }
    }

    pub(super) fn forget(&mut self) -> Option<DeviceNotice> {
        let told = std::mem::take(&mut self.told);
        (!told.is_empty()).then_some(DeviceNotice::Clear)
    }

    pub(super) fn levels(&mut self) -> Vec<Level> {
        self.sources
            .iter()
            .zip(&mut self.peaks)
            .zip(&self.lanes)
            .map(|((&source, peak), feeds)| {
                let devices: Vec<String> = feeds.iter().flatten().map(|capture| capture.name.clone()).collect();
                let lost = devices.is_empty();
                Level {
                    source,
                    value: if lost { 0 } else { step(std::mem::take(peak)) },
                    lost,
                    devices,
                }
            })
            .collect()
    }
}

fn step(peak: f32) -> u8 {
    let db = 20.0 * peak.max(1e-6).log10();
    ((db - FLOOR_DB) / -FLOOR_DB * f32::from(SEGMENTS)).round().clamp(0.0, f32::from(SEGMENTS)) as u8
}

#[cfg(test)]
mod tests {
    use super::{Chosen, Feed, Live, SEGMENTS, Signal, Source, step};
    use std::sync::mpsc;
    use std::time::Instant;

    #[test]
    fn levels_span_sixty_decibels() {
        assert_eq!(step(0.0), 0);
        assert_eq!(step(0.001), 0);
        assert_eq!(step(0.03), 3);
        assert_eq!(step(1.0), SEGMENTS);
    }

    #[test]
    fn record_accumulates_peaks_before_session_attaches() {
        let (tx, _rx) = mpsc::channel();
        let sources = [Source::Microphone];
        let mut live = Live {
            sources: &sources,
            chosen: Chosen::default(),
            signals: tx,
            lanes: vec![vec![None]],
            peaks: vec![0.0],
            refused: Vec::new(),
            told: Vec::new(),
            started: Instant::now(),
        };
        assert!(!live.record(&Signal::Sound(Feed { lane: 0, index: 0 }, vec![-0.25, 0.05])));
        assert_eq!(live.peaks[0], 0.25);
        assert!(live.record(&Signal::Broken(Feed { lane: 0, index: 0 })));
    }
}
