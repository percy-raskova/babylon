//! The client owns one request at a time. Hashing, process startup and inference stay off the frame.

use std::fmt::{Display, Formatter, Result as FmtResult};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError};
use std::sync::Mutex;
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use super::protocol::Patterns;
use super::server::Server;

/// A reason to keep the authored copy. None contains a prompt, response, token or local path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    Busy,
    Input,
    Unavailable,
    Integrity,
    Launch,
    Gpu,
    Timeout,
    Transport,
    Response,
    Storage,
    Worker,
}

impl Display for Failure {
    fn fmt(&self, out: &mut Formatter<'_>) -> FmtResult {
        out.write_str(match self {
            Self::Busy => "A local story is already in progress.",
            Self::Input => "The local story prompt is empty or too long.",
            Self::Unavailable => "Local narration files are unavailable.",
            Self::Integrity => "The local narration files failed verification.",
            Self::Launch => "The local narration server could not start.",
            Self::Gpu => "The local model did not load fully on the GPU.",
            Self::Timeout => "The local story timed out.",
            Self::Transport => "The local narration connection failed.",
            Self::Response => "The local narration reply was invalid.",
            Self::Storage => "Check local storage and reopen this turn to try again.",
            Self::Worker => "The local narration worker stopped.",
        })
    }
}

/// One bounded wait, interrupted on shutdown even while the server is silent.
pub(super) struct Deadline<'worker> {
    stop: &'worker Receiver<()>,
    until: Instant,
}

impl<'worker> Deadline<'worker> {
    pub(super) fn after(stop: &'worker Receiver<()>, duration: Duration) -> Self {
        Self {
            stop,
            until: Instant::now() + duration,
        }
    }

    /// Limit any one blocking operation so the worker can notice cancellation.
    pub(super) fn slice(&self) -> Result<Duration, Failure> {
        if self.stop.try_recv() != Err(TryRecvError::Empty) {
            return Err(Failure::Worker);
        }
        self.until
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .map(|left| left.min(Duration::from_millis(80)))
            .ok_or(Failure::Timeout)
    }
}

struct Request {
    system: String,
    evidence: String,
    pattern: Patterns,
}

type Answer = Result<String, Failure>;

/// A lazy local server. Even a completed request occupies its slot until the owner polls it.
#[derive(Default)]
pub(crate) struct Narrator {
    worker: Option<Worker>,
    pending: Option<u64>,
}

impl Narrator {
    /// Submit only the instructions and the already visible evidence. The id stays in the client.
    ///
    /// # Errors
    /// Returns immediately on busy, invalid input or failure to start a worker.
    pub(crate) fn submit(
        &mut self,
        id: u64,
        system: String,
        evidence: String,
        pattern: Patterns,
    ) -> Result<(), Failure> {
        if self.pending.is_some() {
            return Err(Failure::Busy);
        }
        if system.len().saturating_add(evidence.len()) > 8192
            || system.trim().is_empty()
            || evidence.trim().is_empty()
        {
            return Err(Failure::Input);
        }
        if self.worker.is_none() {
            self.worker = Some(Worker::start()?);
        }
        let worker = self.worker.as_ref().ok_or(Failure::Worker)?;
        match worker
            .send
            .as_ref()
            .ok_or(Failure::Worker)?
            .try_send(Request {
                system,
                evidence,
                pattern,
            }) {
            Ok(()) => {
                self.pending = Some(id);
                Ok(())
            }
            Err(TrySendError::Full(_)) => Err(Failure::Busy),
            Err(TrySendError::Disconnected(_)) => {
                self.worker = None;
                Err(Failure::Worker)
            }
        }
    }

    /// Return each answer once with its original id. Never wait for inference.
    pub(crate) fn poll(&mut self) -> Option<(u64, Answer)> {
        let id = self.pending?;
        let reply = self
            .worker
            .as_mut()?
            .replies
            .get_mut()
            .ok()
            .map(|rx| rx.try_recv());
        let answer = match reply {
            Some(Ok(answer)) => answer,
            Some(Err(TryRecvError::Empty)) => return None,
            Some(Err(TryRecvError::Disconnected)) | None => {
                self.worker = None;
                Err(Failure::Worker)
            }
        };
        self.pending = None;
        Some((id, answer))
    }
}

struct Worker {
    send: Option<SyncSender<Request>>,
    // The Bevy resource must be Sync. Only poll accesses the receiver, always via get_mut.
    replies: Mutex<Receiver<Answer>>,
    stop: Option<SyncSender<()>>,
    join: Option<JoinHandle<()>>,
}

impl Worker {
    fn start() -> Result<Self, Failure> {
        let (send, requests) = mpsc::sync_channel(1);
        let (answers, replies) = mpsc::sync_channel(1);
        let (stop, shutdown) = mpsc::sync_channel(1);
        let join = Builder::new()
            .name("local-narrator".into())
            .spawn(move || serve(&requests, &answers, &shutdown))
            .map_err(|_| Failure::Worker)?;
        Ok(Self {
            send: Some(send),
            replies: Mutex::new(replies),
            stop: Some(stop),
            join: Some(join),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.take();
        self.send.take();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn serve(requests: &Receiver<Request>, answers: &SyncSender<Answer>, stop: &Receiver<()>) {
    let mut server = None;
    loop {
        let request = match requests.recv_timeout(Duration::from_secs(60)) {
            Ok(request) => request,
            Err(RecvTimeoutError::Timeout) => {
                server = None;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let outcome = story(&mut server, &request, stop);
        if outcome.is_err() {
            // Release GPU memory before reporting a timeout. Later events can retry once provisioning finishes.
            server = None;
        }
        if answers.try_send(outcome).is_err() {
            return;
        }
    }
}

fn story(server: &mut Option<Server>, request: &Request, stop: &Receiver<()>) -> Answer {
    if server.is_none() {
        let startup = Deadline::after(stop, Duration::from_secs(120));
        *server = Some(Server::start(&startup)?);
    }
    let answer = Deadline::after(stop, Duration::from_secs(45));
    server.as_mut().ok_or(Failure::Worker)?.generate(
        &request.system,
        &request.evidence,
        request.pattern,
        &answer,
    )
}

#[cfg(test)]
mod tests {
    use super::{Deadline, Failure, Narrator, Worker};
    use std::sync::mpsc;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    #[test]
    fn idle_and_invalid_submissions_do_not_spawn_a_worker() {
        fn shareable<T: Send + Sync>() {}
        shareable::<Narrator>();
        let mut narrator = Narrator::default();
        assert!(narrator.poll().is_none());
        assert_eq!(
            narrator.submit(
                1,
                " ".into(),
                "text".into(),
                super::super::protocol::FIXTURE
            ),
            Err(Failure::Input)
        );
        assert_eq!(
            narrator.submit(
                2,
                "text".into(),
                "x".repeat(8192),
                super::super::protocol::FIXTURE
            ),
            Err(Failure::Input)
        );
        assert!(narrator.worker.is_none());
    }

    #[test]
    fn only_polling_releases_the_request_slot_and_each_answer_keeps_its_id() {
        let (send, jobs) = mpsc::sync_channel(1);
        let (answers, replies) = mpsc::sync_channel(1);
        let (stop, _shutdown) = mpsc::sync_channel(1);
        let worker = Worker {
            send: Some(send),
            replies: Mutex::new(replies),
            stop: Some(stop),
            join: None,
        };
        let mut narrator = Narrator {
            worker: Some(worker),
            pending: None,
        };
        let submit = |narrator: &mut Narrator, id| {
            narrator.submit(
                id,
                "write".into(),
                "fact".into(),
                super::super::protocol::FIXTURE,
            )
        };
        assert_eq!(submit(&mut narrator, 42), Ok(()));
        assert_eq!(jobs.try_recv().expect("one job").evidence, "fact");
        assert!(narrator.poll().is_none());
        answers
            .send(Err(Failure::Unavailable))
            .expect("live client");
        assert_eq!(submit(&mut narrator, 43), Err(Failure::Busy));
        assert_eq!(narrator.poll(), Some((42, Err(Failure::Unavailable))));
        assert!(narrator.poll().is_none());
        assert_eq!(submit(&mut narrator, 43), Ok(()));
        answers.send(Ok("{}".into())).expect("live client");
        assert_eq!(narrator.poll(), Some((43, Ok("{}".into()))));
        assert!(narrator.poll().is_none());
    }

    #[test]
    fn shutdown_cancels_all_further_io_and_does_not_renew_an_expired_deadline() {
        let (send, stop) = mpsc::sync_channel(1);
        let mut deadline = Deadline {
            stop: &stop,
            until: Instant::now(),
        };
        assert_eq!(deadline.slice(), Err(Failure::Timeout));
        deadline.until += Duration::from_secs(120);
        drop(send);
        assert_eq!(deadline.slice(), Err(Failure::Worker));
        assert_eq!(deadline.slice(), Err(Failure::Worker));
    }
}
