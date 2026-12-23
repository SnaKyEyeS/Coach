//! The chat backend seam: the panel knows only this.

pub mod claude;

use tokio::sync::mpsc;

use crate::approval::Approval;

#[derive(Debug)]
#[allow(dead_code)] // read through Debug by the driver
pub enum ChatEvent {
    /// Session handshake; `tools` is everything the model can call.
    Started { session_id: String, model: String, tools: Vec<String>, mcp: Vec<String>, api_key_source: String },
    TextDelta(String),
    ToolStarted { id: String, name: String, input: serde_json::Value },
    ToolFinished { id: String, is_error: bool, output: String },
    PermissionRequest(Approval),
    /// Subscription quota as reported by the backend.
    RateLimit { status: String, window: String, utilization: Option<f64>, resets_at: Option<i64> },
    /// The backend is retrying an API error.
    Retry { error: String, attempt: u64 },
    Done(Usage),
    Cancelled,
    Failed(ChatError),
}

#[derive(Debug, Default)]
#[allow(dead_code)]
pub struct Usage {
    pub duration_ms: u64,
    pub api_ms: u64,
    pub ttft_ms: Option<u64>,
    pub input_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    pub context_window: Option<u64>,
    /// List-price estimate, not a charge on a subscription.
    pub cost_usd: f64,
    pub denials: usize,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ChatError {
    NotInstalled(String),
    NotLoggedIn(String),
    UsageLimit(String),
    /// The child could use something other than our tools: refused.
    Isolation(String),
    Api { status: Option<u64>, message: String },
    Process(String),
}

pub trait ChatBackend {
    /// Starts a turn. The receiver yields events and ends after `Done`,
    /// `Cancelled` or `Failed`.
    fn send(&mut self, user_text: String) -> impl Future<Output = mpsc::Receiver<ChatEvent>> + Send;

    /// A handle that cancels the running turn.
    fn canceller(&self) -> std::sync::Arc<tokio::sync::Notify>;
}
