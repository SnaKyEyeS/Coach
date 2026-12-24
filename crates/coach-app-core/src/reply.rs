//! The answer to a command, for callers of every kind.

use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use tokio::sync::{oneshot, watch};

use crate::error::{AppError, Result};
use crate::wire::Versioned;

/// What will come of a command. The command is carried out whether or not
/// anybody looks: this may be dropped.
///
/// - A caller that draws frames keeps it and asks [`poll_now`](Self::poll_now).
/// - A task awaits it.
/// - A plain thread calls [`wait`](Self::wait).
///
/// The states of the app already show the effect when the answer is there.
#[derive(Debug)]
#[must_use = "an error is only told here"]
pub struct Reply<T> {
    answer: oneshot::Receiver<Result<T>>,
}

impl<T> Reply<T> {
    pub(crate) fn new() -> (oneshot::Sender<Result<T>>, Self) {
        let (sender, answer) = oneshot::channel();
        (sender, Self { answer })
    }

    /// The answer if it is there, without waiting. Once it was given out there is
    /// only [`AppError::Closed`] left.
    pub fn poll_now(&mut self) -> Option<Result<T>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(oneshot::error::TryRecvError::Empty) => None,
            Err(oneshot::error::TryRecvError::Closed) => Some(Err(AppError::Closed)),
        }
    }

    /// Waits for the answer. Not from inside an async task: await it there.
    ///
    /// # Errors
    /// [`AppError`].
    pub fn wait(self) -> Result<T> {
        block_on(self, None).unwrap_or(Err(AppError::Closed))
    }

    /// Says that nobody will look at the answer.
    pub fn forget(self) {}
}

impl<T> Future for Reply<T> {
    type Output = Result<T>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.answer)
            .poll(context)
            .map(|answer| answer.unwrap_or(Err(AppError::Closed)))
    }
}

/// One area of the app's state: the latest snapshot, and news of the next.
/// Clones look on their own. Looking never waits for whoever writes.
#[derive(Debug, Clone)]
pub struct Watch<T> {
    receiver: watch::Receiver<Versioned<T>>,
}

impl<T> Watch<T> {
    pub(crate) fn new(receiver: watch::Receiver<Versioned<T>>) -> Self {
        Self { receiver }
    }

    /// The state now.
    #[must_use]
    pub fn latest(&self) -> Arc<T> {
        Arc::clone(&self.receiver.borrow().state)
    }

    /// The number of the present change; see [`Snapshot`](crate::wire::Snapshot).
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.receiver.borrow().revision
    }

    /// The state, if it has changed since the last look through this handle with
    /// this or the next two methods: once a frame.
    pub fn news(&mut self) -> Option<Arc<T>> {
        self.receiver
            .has_changed()
            .unwrap_or(false)
            .then(|| Arc::clone(&self.receiver.borrow_and_update().state))
    }

    /// Waits for the next state, in a task. `None` once the app is closed.
    pub async fn changed(&mut self) -> Option<Arc<T>> {
        self.receiver.changed().await.ok()?;
        Some(Arc::clone(&self.receiver.borrow_and_update().state))
    }

    /// Waits for a state like this, which may be the present one; in a task.
    /// `None` once the app is closed.
    pub async fn until(&mut self, is_wanted: impl Fn(&T) -> bool) -> Option<Arc<T>> {
        let state = self
            .receiver
            .wait_for(|shown| is_wanted(&shown.state))
            .await
            .ok()?;
        Some(Arc::clone(&state.state))
    }

    /// Waits for the next state on a plain thread, for so long at most.
    pub fn wait(&mut self, limit: Duration) -> Option<Arc<T>> {
        block_on(self.changed(), Some(limit)).flatten()
    }
}

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Runs a future that needs no runtime on this thread; `None` if the time is up.
fn block_on<F: Future>(future: F, limit: Option<Duration>) -> Option<F::Output> {
    let end = limit.map(|limit| Instant::now() + limit);
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return Some(output);
        }
        match end {
            None => thread::park(),
            Some(end) => {
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return None;
                }
                thread::park_timeout(left);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_loop_and_a_thread_get_their_answer() {
        let (sender, mut reply) = Reply::new();
        assert!(reply.poll_now().is_none());
        let _ = sender.send(Ok(3));
        assert!(matches!(reply.poll_now(), Some(Ok(3))));

        let (sender, reply) = Reply::new();
        let answer = thread::spawn(move || reply.wait());
        let _ = sender.send(Ok(4));
        assert!(matches!(answer.join(), Ok(Ok(4))));

        let (sender, reply) = Reply::<u8>::new();
        drop(sender);
        assert!(matches!(reply.wait(), Err(AppError::Closed)));
    }

    #[test]
    fn news_is_told_once_to_each_who_looks() {
        let version = |revision| Versioned {
            revision,
            state: Arc::new(revision),
        };
        let (sender, receiver) = watch::channel(version(1));
        let mut one = Watch::new(receiver);
        let mut other = one.clone();
        assert_eq!(one.news(), None);
        sender.send_replace(version(2));
        assert_eq!(one.news().as_deref(), Some(&2));
        assert_eq!(one.news(), None);
        assert_eq!(*one.latest(), 2);
        assert_eq!(other.wait(Duration::ZERO).as_deref(), Some(&2));
        assert_eq!(other.wait(Duration::from_millis(5)), None);
    }
}
