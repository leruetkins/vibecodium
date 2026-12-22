use super::Wake;
use super::capture::{Signal, Source};
use super::live::Live;
use super::shared::{DictationError, Heard, Order, Out, Phase};
use super::threads;
use super::wait::{Waited, meanwhile};
use crate::speech::{Session, Update};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(30);
pub(super) const POLL: Duration = Duration::from_millis(50);
const MUTED: Duration = Duration::from_secs(4);
const FOLLOW: Duration = Duration::from_secs(1);

type Loading = JoinHandle<Result<Session, String>>;

pub(super) struct Worker {
    orders: Sender<Order>,
    thread: JoinHandle<()>,
}

impl Worker {
    pub(super) fn spawn(root: PathBuf, shared: std::sync::Arc<Mutex<Heard>>, wake: Wake) -> Option<Worker> {
        let (orders, inbox) = mpsc::channel();
        let thread = threads::spawn("dictation", move || run(&root, &inbox, &shared, &wake))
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

fn open(root: &Path, english: bool) -> Result<Loading, String> {
    let root = root.to_path_buf();
    threads::spawn("dictation-models", move || Session::open(&root, threads::count(threads::Work::Burst), english))
        .map_err(|error| error.to_string())
}

fn labelled<'a>(sources: &'a [Source], out: &'a mut Vec<(usize, Update)>) -> impl Iterator<Item = (Option<Source>, Update)> + 'a {
    let many = sources.len() > 1;
    out.drain(..).map(move |(lane, update)| (many.then(|| sources[lane]), update))
}

fn run(root: &Path, inbox: &Receiver<Order>, shared: &Mutex<Heard>, wake: &Wake) {
    let mut cached: Option<(bool, Session)> = None;
    let mut loading: Option<(bool, Loading)> = None;
    let mut paused = false;
    let mut out = Out { shared, wake, round: 0 };
    loop {
        let order = if paused || cached.is_none() {
            inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            inbox.recv_timeout(IDLE)
        };
        let order = match order {
            Ok(order) => order,
            Err(RecvTimeoutError::Timeout) => {
                cached = None;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => {
                out.publish(|s| s.phase = Phase::Off);
                return;
            }
        };
        paused = false;
        if matches!(order, Order::Stop) {
            out.publish(|s| s.phase = Phase::Off);
        }
        let Order::Start(sources, chosen, terms, english, round) = order else {
            continue;
        };
        out.round = round;
        out.publish(|s| s.phase = Phase::Loading);
        let (sender, signals) = mpsc::channel();
        let begun = (|| {
            // Open audio capture before loading models so words spoken and
            // microphone levels stream continuously while models load.
            let mut live = Live::open(&sources, chosen, sender)?;
            out.publish(|s| s.phase = Phase::Listening);
            let (mut session, waiting) = match cached.take() {
                Some((language, session)) if language == english => (session, Vec::new()),
                _ => {
                    let job = match loading.take() {
                        Some((language, job)) if language == english => job,
                        _ => open(root, english)?,
                    };
                    let heard = |fresh: &[Signal]| {
                        fresh.iter().for_each(|signal| live.hear(signal));
                        live.levels()
                    };
                    match meanwhile(job, &signals, heard, &out) {
                        Waited::Ready(session, waiting) => (session?, waiting),
                        Waited::Left(job) => {
                            loading = Some((english, job));
                            return Ok(None);
                        }
                    }
                }
            };
            session.set_terms(&terms);
            session.start(&live.rates())?;
            let lane = |wanted: Source| sources.iter().position(|&source| source == wanted);
            if let (Some(microphone), Some(speakers)) = (lane(Source::Microphone), lane(Source::System)) {
                session.cancel_echo(microphone, speakers);
            }
            for signal in waiting {
                live.feed(signal, &mut session);
            }
            Ok::<_, String>(Some((session, live)))
        })();
        let (session, mut live) = match begun {
            Ok(Some((session, live))) => (&mut cached.insert((english, session)).1, live),
            Ok(None) => continue,
            Err(error) => {
                out.publish(|s| (s.phase, s.error) = (Phase::Off, Some(DictationError::Failed(error))));
                continue;
            }
        };
        let mut heard = Vec::new();
        let ended = listen(session, &mut live, inbox, &signals, &mut heard, &out);
        let forgotten = live.forget();
        drop(live);
        if out.held() {
            session.discard();
        } else {
            for signal in signals.try_iter() {
                if let Signal::Sound(feed, samples) = signal {
                    session.push(feed.lane, feed.index, &samples);
                }
            }
            session.finish(&mut heard);
        }
        out.publish(|s| {
            s.phase = if matches!(ended, End::Pause) { Phase::Paused } else { Phase::Off };
            s.levels.clear();
            s.updates.extend(labelled(&sources, &mut heard));
        });
        if let Some(notice) = forgotten {
            out.notify(notice);
        }
        paused = matches!(ended, End::Pause);
        if matches!(ended, End::Closed) {
            return;
        }
    }
}

enum End {
    Stop,
    Pause,
    Closed,
}

fn listen(
    session: &mut Session,
    live: &mut Live<'_>,
    inbox: &Receiver<Order>,
    signals: &Receiver<Signal>,
    heard: &mut Vec<(usize, Update)>,
    out: &Out<'_>,
) -> End {
    let started = live.started;
    let microphone = live.sources.iter().position(|&source| source == Source::Microphone);
    let mut warned = false;
    let mut followed = Instant::now();
    let mut levels = Vec::new();
    let mut behind = false;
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
        let first = match signals.recv_timeout(if behind { Duration::ZERO } else { POLL }) {
            Ok(signal) => Some(signal),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return End::Stop,
        };
        let mut broken = false;
        for signal in first.into_iter().chain(signals.try_iter()) {
            live.hear(&signal);
            broken |= live.feed(signal, session);
        }
        if broken || followed.elapsed() >= FOLLOW {
            followed = Instant::now();
            live.follow(session);
            if let Some(notice) = live.notice() {
                out.publish(|s| s.notice = Some(notice));
            }
        }
        behind = session.pull(started.elapsed(), heard);
        if !warned && started.elapsed() > MUTED && microphone.is_some_and(|lane| !session.heard(lane)) {
            warned = true;
            out.publish(|s| s.error = Some(DictationError::Muted));
        }
        let fresh = live.levels();
        let changed = fresh != levels;
        levels = fresh;
        if !heard.is_empty() || changed {
            out.publish(|s| {
                s.updates.extend(labelled(live.sources, heard));
                s.levels.clone_from(&levels);
            });
        }
    }
}
