//! The app-side gate: a write waits here until the rider answers.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::{Mutex, mpsc, oneshot};

/// What the UI receives; answering `reply` (or dropping it) settles the request.
#[derive(Debug)]
pub struct Approval {
    pub id: u64,
    pub tool: String,
    pub summary: String,
    pub reply: oneshot::Sender<bool>,
}

#[derive(Clone)]
pub struct Gate {
    tx: mpsc::UnboundedSender<Approval>,
    next: Arc<AtomicU64>,
}

pub type Requests = Arc<Mutex<mpsc::UnboundedReceiver<Approval>>>;

impl Gate {
    pub fn new() -> (Gate, Requests) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Gate { tx, next: Arc::default() }, Arc::new(Mutex::new(rx)))
    }

    /// `false` if declined, or if nobody can answer any more.
    pub async fn ask(&self, tool: &str, summary: String) -> bool {
        let (reply, answer) = oneshot::channel();
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        if self.tx.send(Approval { id, tool: tool.into(), summary, reply }).is_err() {
            return false;
        }
        answer.await.unwrap_or(false)
    }
}
