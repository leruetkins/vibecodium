use super::engine::Fine;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;

enum Job {
    Terms(Vec<String>),
    Phrase(usize, Vec<f32>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Opening,
    Ready,
    Failed,
}

pub(super) struct Finals {
    jobs: Option<Sender<Job>>,
    done: Receiver<(usize, String)>,
    opened: Receiver<bool>,
    status: Status,
    worker: Option<JoinHandle<()>>,
    waiting: usize,
}

impl Finals {
    /// Opens the accurate model on its own background thread in parallel with the draft model.
    pub(super) fn start(open: impl FnOnce() -> Option<Fine> + Send + 'static) -> Result<Finals, String> {
        let (jobs, inbox) = mpsc::channel();
        let (finished, done) = mpsc::channel();
        let (ready, opened) = mpsc::channel();
        let worker = crate::dictation::threads::background("dictation-fine", move || {
            let Some(mut fine) = open() else {
                let _ = ready.send(false);
                return;
            };
            if ready.send(true).is_err() {
                return;
            }
            for job in inbox {
                match job {
                    Job::Terms(terms) => fine.set_terms(&terms),
                    Job::Phrase(channel, audio) => {
                        if finished.send((channel, fine.transcribe(&audio))).is_err() {
                            return;
                        }
                    }
                }
            }
        })
        .map_err(|error| error.to_string())?;
        Ok(Finals { jobs: Some(jobs), done, opened, status: Status::Opening, worker: Some(worker), waiting: 0 })
    }

    /// Returns `true` once background opening has failed; non-blocking so `Draft` can stream immediately.
    pub(super) fn failed(&mut self) -> bool {
        if self.status == Status::Opening {
            match self.opened.try_recv() {
                Ok(true) => self.status = Status::Ready,
                Ok(false) | Err(TryRecvError::Disconnected) => self.status = Status::Failed,
                Err(TryRecvError::Empty) => {}
            }
        }
        self.status == Status::Failed
    }

    pub(super) fn terms(&self, terms: &[String]) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Job::Terms(terms.to_vec()));
        }
    }

    pub(super) fn transcribe(&mut self, channel: usize, audio: Vec<f32>) -> bool {
        let sent = self.jobs.as_ref().is_some_and(|jobs| jobs.send(Job::Phrase(channel, audio)).is_ok());
        self.waiting += usize::from(sent);
        sent
    }

    pub(super) fn ready(&mut self) -> Vec<(usize, String)> {
        let ready: Vec<_> = self.done.try_iter().collect();
        self.waiting -= ready.len();
        ready
    }

    pub(super) fn rest(&mut self) -> Vec<(usize, String)> {
        let rest: Vec<_> = self.done.iter().take(self.waiting).collect();
        self.waiting = 0;
        rest
    }
}

impl Drop for Finals {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Finals;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn failed_is_non_blocking_while_opening_and_reports_failure() {
        let (release, gate) = mpsc::channel::<()>();
        let mut finals = Finals::start(move || {
            let _ = gate.recv();
            None
        })
        .unwrap();

        assert!(!finals.failed());
        release.send(()).unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        while !finals.failed() {
            assert!(Instant::now() < deadline, "Finals::failed did not observe background open failure");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(finals.rest().is_empty());
    }
}
