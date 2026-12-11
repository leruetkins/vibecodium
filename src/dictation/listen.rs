use super::capture::{Chosen, Signal, Source};
use super::live::{DeviceNotice, Level, Live};
use super::threads::{self, Work};
use crate::speech::{Session, Update};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);
const MUTED: Duration = Duration::from_secs(4);
const FOLLOW: Duration = Duration::from_secs(1);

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
}

pub(super) enum Order {
    Start(Vec<Source>, Chosen, Vec<String>, bool),
    Choose(Chosen),
    Stop,
    Pause,
}

pub(super) struct Worker {
    orders: Sender<Order>,
    thread: JoinHandle<()>,
}

impl Worker {
    pub(super) fn spawn(root: PathBuf, shared: Arc<Mutex<Heard>>) -> Option<Worker> {
        let (orders, inbox) = mpsc::channel();
        let thread = threads::spawn("dictation", move || run(&root, &inbox, &shared))
            .map_err(|error| eprintln!("[dictation] worker did not start: {error}"))
            .ok()?;
        Some(Worker { orders, thread })
    }

    pub(super) fn alive(&self) -> bool {
        !self.thread.is_finished()
    }

    pub(super) fn send(&self, order: Order) -> bool {
        self.orders.send(order).is_ok()
    }

    pub(super) fn close(self) {
        drop(self.orders);
        let _ = self.thread.join();
    }
}

fn publish(shared: &Mutex<Heard>, change: impl FnOnce(&mut Heard)) {
    change(&mut shared.lock().unwrap_or_else(|e| e.into_inner()));
}

fn labelled<'a>(sources: &'a [Source], out: &'a mut Vec<(usize, Update)>) -> impl Iterator<Item = (Option<Source>, Update)> + 'a {
    let many = sources.len() > 1;
    out.drain(..).map(move |(lane, update)| (many.then(|| sources[lane]), update))
}

fn run(root: &Path, inbox: &Receiver<Order>, shared: &Mutex<Heard>) {
    let mut cached: Option<(bool, Session)> = None;
    let mut paused = false;
    loop {
        let order = if paused || cached.is_none() { inbox.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { inbox.recv_timeout(IDLE) };
        let order = match order {
            Ok(order) => order,
            Err(RecvTimeoutError::Timeout) => {
                cached = None;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => {
                publish(shared, |s| s.phase = Phase::Off);
                return;
            }
        };
        paused = false;
        if matches!(order, Order::Stop) {
            publish(shared, |s| s.phase = Phase::Off);
        }
        let Order::Start(sources, chosen, terms, english) = order else {
            continue;
        };
        publish(shared, |s| s.phase = Phase::Loading);
        let (sender, signals) = mpsc::channel();
        let prepared = (|| {
            // Open audio capture before loading models so words spoken and
            // microphone levels stream continuously while models load.
            let mut live = Live::open(&sources, chosen, sender)?;
            publish(shared, |s| s.phase = Phase::Listening);
            let loaded = match cached.take() {
                Some((language, session)) if language == english => Loaded {
                    session,
                    backlog: Vec::new(),
                    ended: None,
                    rechosen: false,
                },
                _ => open_session(root, english, &mut live, inbox, &signals, shared)?,
            };
            let mut session = loaded.session;
            session.set_terms(&terms);
            session.start(&live.rates())?;
            if loaded.rechosen {
                live.follow(&mut session);
            }
            let lane = |wanted: Source| sources.iter().position(|&source| source == wanted);
            if let Some(microphone) = lane(Source::Microphone) {
                session.process_microphone(microphone, lane(Source::System));
            }
            for signal in loaded.backlog {
                live.take(signal, &mut session);
            }
            Ok::<_, String>((session, live, loaded.ended))
        })();
        let (session, mut live, early_end) = match prepared {
            Ok((session, live, ended)) => (&mut cached.insert((english, session)).1, live, ended),
            Err(error) => {
                publish(shared, |s| (s.phase, s.error) = (Phase::Off, Some(DictationError::Failed(error))));
                continue;
            }
        };
        let mut out = Vec::new();
        let ended = early_end.unwrap_or_else(|| listen(session, &mut live, inbox, &signals, &mut out, shared));
        let forgotten = live.forget();
        drop(live);
        for signal in signals.try_iter() {
            if let Signal::Sound(feed, samples) = signal {
                session.push(feed.lane, feed.index, &samples);
            }
        }
        session.finish(&mut out);
        if matches!(ended, End::Failed(_)) {
            cached = None;
        }
        let is_paused = matches!(ended, End::Pause);
        let is_closed = matches!(ended, End::Closed);
        publish(shared, |s| {
            s.phase = if is_paused { Phase::Paused } else { Phase::Off };
            s.levels.clear();
            if let End::Failed(error) = ended {
                s.error = Some(DictationError::Failed(error));
            }
            if forgotten.is_some() {
                s.notice = forgotten;
            }
            s.updates.extend(labelled(&sources, &mut out));
        });
        paused = is_paused;
        if is_closed {
            return;
        }
    }
}

enum End {
    Stop,
    Pause,
    Closed,
    Failed(String),
}

struct Loaded {
    session: Session,
    backlog: Vec<Signal>,
    ended: Option<End>,
    rechosen: bool,
}

fn publish_levels(live: &mut Live, levels: &mut Vec<Level>, out: &mut Vec<(usize, Update)>, shared: &Mutex<Heard>) {
    let fresh = live.levels();
    let changed = fresh != *levels;
    *levels = fresh;
    if !out.is_empty() || changed {
        publish(shared, |s| {
            s.updates.extend(labelled(live.sources, out));
            s.levels.clone_from(levels);
        });
    }
}

fn open_session(
    root: &Path,
    english: bool,
    live: &mut Live,
    inbox: &Receiver<Order>,
    signals: &Receiver<Signal>,
    shared: &Mutex<Heard>,
) -> Result<Loaded, String> {
    std::thread::scope(|scope| {
        let (done_tx, done_rx) = mpsc::channel();
        scope.spawn(move || {
            let _ = done_tx.send(Session::open(root, threads::count(Work::Burst), english));
        });
        let mut backlog = Vec::new();
        let mut levels = Vec::new();
        let mut empty = Vec::new();
        let mut ended = None;
        let mut rechosen = false;
        loop {
            if let Ok(result) = done_rx.try_recv() {
                return result.map(|session| Loaded { session, backlog, ended, rechosen });
            }
            match inbox.try_recv() {
                Ok(Order::Stop) => ended = Some(End::Stop),
                Ok(Order::Pause) => ended = Some(End::Pause),
                Err(TryRecvError::Disconnected) => ended = Some(End::Closed),
                Ok(Order::Choose(chosen)) => {
                    live.choose(chosen);
                    rechosen = true;
                }
                Ok(Order::Start(..)) | Err(TryRecvError::Empty) => {}
            }
            let first = match signals.recv_timeout(POLL) {
                Ok(signal) => Some(signal),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => {
                    ended.get_or_insert(End::Stop);
                    None
                }
            };
            for signal in first.into_iter().chain(signals.try_iter()) {
                live.record(&signal);
                if matches!(signal, Signal::Sound(..)) {
                    backlog.push(signal);
                }
            }
            publish_levels(live, &mut levels, &mut empty, shared);
        }
    })
}

fn listen(
    session: &mut Session,
    live: &mut Live,
    inbox: &Receiver<Order>,
    signals: &Receiver<Signal>,
    out: &mut Vec<(usize, Update)>,
    shared: &Mutex<Heard>,
) -> End {
    let started = live.started;
    let microphone = live.sources.iter().position(|&source| source == Source::Microphone);
    let mut warned = false;
    let mut followed = Instant::now();
    let mut levels = Vec::new();
    loop {
        match inbox.try_recv() {
            Ok(Order::Stop) => return End::Stop,
            Ok(Order::Pause) => return End::Pause,
            Err(TryRecvError::Disconnected) => return End::Closed,
            Ok(Order::Choose(chosen)) => {
                live.choose(chosen);
                live.follow(session);
            }
            Ok(Order::Start(..)) | Err(TryRecvError::Empty) => {}
        }
        let first = match signals.recv_timeout(POLL) {
            Ok(signal) => Some(signal),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return End::Stop,
        };
        let mut broken = false;
        for signal in first.into_iter().chain(signals.try_iter()) {
            broken |= live.take(signal, session);
        }
        if broken || followed.elapsed() >= FOLLOW {
            followed = Instant::now();
            live.follow(session);
            if let Some(notice) = live.notice() {
                publish(shared, |s| s.notice = Some(notice));
            }
        }
        session.pull(started.elapsed(), out);
        if let Some(error) = session.fine_error() {
            return End::Failed(error.to_owned());
        }
        if !warned && started.elapsed() > MUTED && microphone.is_some_and(|lane| !session.heard(lane)) {
            warned = true;
            publish(shared, |s| s.error = Some(DictationError::Muted));
        }
        publish_levels(live, &mut levels, out, shared);
    }
}
