//! The connection to an agent: its lines, one queue for all it says, and the opening of a
//! session. See the rules in [`acp`](super).

use std::future::ready;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, CancelNotification, DeleteSessionRequest, HttpHeader, Implementation,
    InitializeRequest, LoadSessionRequest, McpServer, McpServerHttp, NewSessionRequest,
    PromptRequest, PromptResponse, QuotaPool, QuotaStatusRequest, RequestPermissionRequest,
    ResumeSessionRequest, SessionNotification, SessionUpdate, SystemPrompt, SystemPromptMode,
};
use agent_client_protocol::{
    Agent, Client, Dispatch, ErrorCode, Lines, TransportFrame, is_incoming_transport_closed,
    on_receive_dispatch, v1,
};
use coach_mcp::Endpoint;
use futures::channel::mpsc as lines;
use futures::{SinkExt as _, Stream, StreamExt as _};
use serde::Deserialize as _;
use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use super::choice::{self, Choice, Offered};
use super::failure;
use super::permission::Responder;
use super::profile::{AgentError, Profile};
use super::updates::garbled;
use crate::backend::{Failure, FailureKind, Offers};
use crate::program;

/// How many messages of an agent may wait to be taken, and how many for it to be written,
/// before no more of it is read.
const MOST_WAITING: usize = 64;
/// How long as many may wait for it to be written. It asks and does not read the answers: it
/// will not come to an end by itself.
const UNREAD_LIMIT: Duration = Duration::from_secs(10);
/// The longest line that is read. The app's tools answer with far less.
const LONGEST_LINE: usize = 4 << 20;

/// What an agent says, in the order in which it says it.
pub(super) enum Heard {
    /// It is asked to take a session up. If it dies of it, the session may be why.
    Resuming,
    /// It is ready to be talked to, or will not be.
    Ready(Result<Opened, Trouble>),
    /// Something of a session.
    Update(Box<SessionNotification>),
    /// Something was said of this call that cannot be read, in this session if that can be.
    Garbled {
        session: Option<String>,
        call: String,
    },
    /// It asks leave for a call.
    Permission(Box<RequestPermissionRequest>, Responder),
    /// The end of the turn.
    Answer(Result<PromptResponse, Trouble>),
    /// The allowance that was asked for; nothing if it could not be told.
    Quota(Vec<QuotaPool>),
    /// A notification that is not of a session: the vendor's own, or the account's.
    Notice(String, serde_json::Value),
    /// Something else of the protocol. It lives.
    Other,
    /// It does not read what it is told, and goes on asking.
    Deaf,
}

/// Why an agent did not do what it was asked.
pub(super) enum Trouble {
    /// It is gone.
    Closed,
    /// It says for the first time that it has no session of that name. Claude's agent says so
    /// too when its Claude Code ended before it had said anything, whatever it ended of.
    Lost,
    /// It says it cannot.
    Failed(Failure),
}

impl Trouble {
    pub(super) fn of(profile: &Profile, error: &agent_client_protocol::Error) -> Self {
        if is_incoming_transport_closed(error) {
            Self::Closed
        } else {
            Self::Failed(failure::answered(profile, &agent_error(error)))
        }
    }
}

fn agent_error(error: &agent_client_protocol::Error) -> AgentError {
    AgentError {
        code: error.code.value(),
        message: error.message.clone(),
        data: error.data.clone(),
    }
}

/// What an agent is started for.
#[derive(Debug, Clone)]
pub(super) enum Purpose {
    /// To have a session deleted that the rider has deleted.
    Delete(String),
    /// To see whether it runs.
    Look,
    /// To talk, in this session if there is one, with the rider's model and effort. The session
    /// is given up at the first word that it is not there only if the agent is `asked_again`.
    Talk {
        session: Option<String>,
        choice: Choice,
        asked_again: bool,
    },
}

/// An agent that is ready.
pub(super) struct Opened {
    /// What it says of its version.
    pub(super) version: String,
    /// The session, if it was started to talk.
    pub(super) talk: Option<Talk>,
}

/// A session of an agent.
#[derive(Clone)]
pub(super) struct Talk {
    agent: v1::ConnectionTo<Agent>,
    /// Without a hold on it: the queue has to end when the connection does.
    queue: mpsc::WeakUnboundedSender<Heard>,
    gate: Arc<Gate>,
    profile: Arc<Profile>,
    /// The agent's name of it.
    pub(super) session: String,
    /// Whether it is an earlier one, taken up.
    pub(super) is_resumed: bool,
    /// Whether the agent has been told who the coach is. If not, the first message says it.
    pub(super) is_briefed: bool,
    /// Whether the agent tells the account's allowance.
    pub(super) has_quota: bool,
    /// What it offers to be chosen.
    pub(super) offers: Arc<Offers>,
}

impl Talk {
    /// Begins a turn. Its end comes through the queue, behind all that was said in it.
    pub(super) fn prompt(&self, text: String) {
        let Some(sender) = self.queue.upgrade() else {
            return;
        };
        let queue = Queue {
            sender,
            gate: Arc::clone(&self.gate),
        };
        let profile = Arc::clone(&self.profile);
        let request = PromptRequest::new(self.session.clone(), vec![text.into()]);
        // The callback holds the connection's reading until it has returned, and is chosen
        // before the request is written: nothing can come between.
        let sent = self
            .agent
            .prepare_request(request)
            .on_receiving_result(async move |answer| {
                let answer = answer.map_err(|error| Trouble::of(&profile, &error));
                queue.put(Heard::Answer(answer));
                Ok(())
            });
        // If the connection is gone, the end of the queue tells.
        drop(sent);
    }

    /// Asks for the account's allowance. The answer comes through the queue.
    pub(super) fn ask_quota(&self) {
        let Some(sender) = self.queue.upgrade() else {
            return;
        };
        let queue = Queue {
            sender,
            gate: Arc::clone(&self.gate),
        };
        let sent = self
            .agent
            .prepare_request(QuotaStatusRequest::new())
            .on_receiving_result(async move |answer| {
                let pools = answer.map_or_else(|_| Vec::new(), |answer| answer.pools);
                queue.put(Heard::Quota(pools));
                Ok(())
            });
        drop(sent);
    }

    /// Asks for the end of the turn.
    pub(super) fn cancel(&self) {
        let _ = self
            .agent
            .send_notification(CancelNotification::new(self.session.clone()));
    }
}

/// What waits between an agent and the driver.
#[derive(Debug, Default)]
struct Waiting {
    /// Heard and not taken.
    heard: usize,
    /// Said to it and not written.
    unwritten: usize,
    /// How much has been written in all.
    written: u64,
}

/// Holds the reading of an agent's output while too much waits, either way.
#[derive(Default)]
struct Gate(watch::Sender<Waiting>);

impl Gate {
    async fn until(&self, holds: impl FnMut(&Waiting) -> bool) {
        let _ = self.0.subscribe().wait_for(holds).await;
    }

    async fn open(&self) {
        self.until(|now| now.heard < MOST_WAITING && now.unwritten < MOST_WAITING)
            .await;
    }

    /// Until too much waits to be written and nothing of it has been for too long.
    async fn unread(&self) {
        loop {
            let mut before = 0;
            self.until(|now| {
                before = now.written;
                now.unwritten >= MOST_WAITING
            })
            .await;
            let goes_on = self.until(|now| now.written != before);
            if timeout(UNREAD_LIMIT, goes_on).await.is_err() {
                return;
            }
        }
    }

    fn put(&self) {
        self.0.send_modify(|now| now.heard += 1);
    }

    fn take(&self) {
        self.0.send_modify(|now| now.heard -= 1);
    }

    fn say(&self) {
        self.0.send_modify(|now| now.unwritten += 1);
    }

    fn written(&self) {
        self.0.send_modify(|now| {
            now.unwritten -= 1;
            now.written += 1;
        });
    }
}

/// Where what is heard goes in. Putting never waits: the gate keeps it short.
#[derive(Clone)]
struct Queue {
    sender: mpsc::UnboundedSender<Heard>,
    gate: Arc<Gate>,
}

impl Queue {
    fn put(&self, heard: Heard) {
        self.gate.put();
        // Nobody listens any more: the child is being ended.
        let _ = self.sender.send(heard);
    }
}

/// Where it comes out.
pub(super) struct Hearing {
    receiver: mpsc::UnboundedReceiver<Heard>,
    gate: Arc<Gate>,
}

impl Hearing {
    /// The next thing the agent says; none if it is gone.
    pub(super) async fn next(&mut self) -> Option<Heard> {
        let heard = self.receiver.recv().await;
        self.gate.take_of(heard)
    }

    /// The next thing that is there already.
    pub(super) fn waiting(&mut self) -> Option<Option<Heard>> {
        match self.receiver.try_recv() {
            Ok(heard) => Some(self.gate.take_of(Some(heard))),
            Err(mpsc::error::TryRecvError::Disconnected) => Some(None),
            Err(mpsc::error::TryRecvError::Empty) => None,
        }
    }
}

impl Gate {
    fn take_of(&self, heard: Option<Heard>) -> Option<Heard> {
        if heard.is_some() {
            self.take();
        }
        heard
    }
}

/// One line without its end; none at the end of the output. Of one that is too long nothing
/// is kept but that it was there.
async fn line(output: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    let mut is_some = false;
    let mut is_too_long = false;
    loop {
        let part = output.fill_buf().await?;
        if part.is_empty() {
            return Ok(is_some.then_some(line));
        }
        is_some = true;
        let end = part.iter().position(|byte| *byte == b'\n');
        let more = &part[..end.unwrap_or(part.len())];
        is_too_long |= line.len() + more.len() > LONGEST_LINE;
        if is_too_long {
            line = Vec::new();
        } else {
            line.extend_from_slice(more);
        }
        let read = end.map_or(part.len(), |end| end + 1);
        output.consume(read);
        if end.is_some() {
            return Ok(Some(line));
        }
    }
}

/// The messages in an agent's output. Lines that are none are passed over here: the crate
/// would answer each with an error, and they are no sign of life.
fn messages(output: ChildStdout, gate: Arc<Gate>) -> impl Stream<Item = io::Result<String>> + Send {
    futures::stream::unfold(BufReader::new(output), move |mut output| {
        let gate = Arc::clone(&gate);
        async move {
            loop {
                gate.open().await;
                let line = line(&mut output).await.ok()??;
                let line = String::from_utf8_lossy(&line).into_owned();
                if matches!(TransportFrame::parse_json(&line), TransportFrame::Single(_)) {
                    return Some((Ok(line), output));
                }
                if !line.trim().is_empty() {
                    tracing::debug!(bytes = line.len(), "a line of the agent's is no message");
                }
            }
        }
    })
}

/// Writes to the agent until it is told to close its input or nothing more can come.
async fn write(
    mut input: ChildStdin,
    mut messages: lines::UnboundedReceiver<String>,
    gate: &Gate,
    close: CancellationToken,
) {
    let writing = async {
        while let Some(mut message) = messages.next().await {
            message.push('\n');
            input.write_all(message.as_bytes()).await?;
            input.flush().await?;
            gate.written();
        }
        Ok::<_, io::Error>(())
    };
    let _ = close.run_until_cancelled(writing).await;
    drop(input);
    // If the agent does not read any more, the end of its output tells. Until then what it
    // still says is heard, so nothing fails on this side.
    while messages.next().await.is_some() {
        gate.written();
    }
}

/// Takes what the agent sends and puts it into the queue. It runs inside the connection's
/// loop: it must return at once.
///
/// What it says of a tool call is looked at as it came, too: the types take what they cannot read
/// for nothing said.
fn hear(
    queue: &Queue,
    profile: &Profile,
    message: v1::Dispatch,
) -> Result<(), agent_client_protocol::Error> {
    // Put before what it was found in.
    let doubt = |said: &Value, call: &Value, is_read: bool| {
        if let Some(call) = garbled(profile, call, is_read) {
            tracing::debug!("something said of a tool call cannot be read");
            let session = said["sessionId"].as_str().map(str::to_owned);
            queue.put(Heard::Garbled { session, call });
        }
    };
    match message {
        Dispatch::Response(answer, waiting) => return waiting.route_with_result(answer),
        Dispatch::Notification(note) => {
            let (method, said) = note.into_parts();
            if method != "session/update" {
                // The vendor's own, or the account's: the profile says what they mean.
                queue.put(Heard::Notice(method, said));
                return Ok(());
            }
            let update = SessionNotification::deserialize(&said).ok();
            let is_of_call = update.as_ref().is_none_or(|update| {
                let update = &update.update;
                matches!(
                    update,
                    SessionUpdate::ToolCall(_) | SessionUpdate::ToolCallUpdate(_)
                )
            });
            if is_of_call {
                doubt(&said, &said["update"], update.is_some());
            }
            queue.put(update.map_or(Heard::Other, |update| Heard::Update(Box::new(update))));
        }
        Dispatch::Request(request, responder) => {
            let (method, asked) = request.into_parts();
            if method != "session/request_permission" {
                tracing::debug!(method, "a request that is not known here");
                responder.respond_with_error(ErrorCode::METHOD_NOT_FOUND.into())?;
                queue.put(Heard::Other);
                return Ok(());
            }
            let request = RequestPermissionRequest::deserialize(&asked).ok();
            doubt(&asked, &asked["toolCall"], request.is_some());
            let Some(request) = request else {
                responder.respond_with_error(ErrorCode::INVALID_PARAMS.into())?;
                queue.put(Heard::Other);
                return Ok(());
            };
            queue.put(Heard::Permission(Box::new(request), responder.cast()));
        }
    }
    Ok(())
}

/// What is needed to open a session.
pub(super) struct Opening {
    pub(super) profile: Arc<Profile>,
    pub(super) purpose: Purpose,
    /// The empty directory of the app's that the agent works in.
    pub(super) workspace: PathBuf,
    /// The app's tools.
    pub(super) server: Endpoint,
}

/// Runs the connection over a child's pipes until its output ends. The task that runs this
/// owns the pipes.
pub(super) fn connect(
    (input, output): (ChildStdin, ChildStdout),
    opening: Opening,
    close: CancellationToken,
) -> (Hearing, impl Future<Output = ()> + Send + 'static) {
    let gate = Arc::new(Gate::default());
    let (sender, receiver) = mpsc::unbounded_channel();
    let hearing = Hearing {
        receiver,
        gate: Arc::clone(&gate),
    };
    let (to_agent, to_write) = lines::unbounded();
    let said = Arc::clone(&gate);
    let transport = Lines::new(
        to_agent
            .sink_map_err(io::Error::other)
            .with(move |line: String| {
                said.say();
                ready(Ok::<_, io::Error>(line))
            }),
        Box::pin(messages(output, Arc::clone(&gate))),
    );
    let queue = Queue {
        sender,
        gate: Arc::clone(&gate),
    };
    let hearer = queue.clone();
    let deaf = queue.clone();
    let reader = Arc::clone(&opening.profile);
    let talking = async move {
        let ended = Client
            .v1()
            .name("coach")
            .on_receive_dispatch(
                async move |message: v1::Dispatch, _agent| hear(&hearer, &reader, message),
                on_receive_dispatch!(),
            )
            .connect_with(transport, async move |agent| {
                let opened = open(&agent, opening, &queue).await;
                queue.put(Heard::Ready(opened));
                drop(queue);
                agent.incoming_closed().await;
                Ok(())
            })
            .await;
        if let Err(error) = ended {
            tracing::debug!(
                code = error.code.value(),
                "the connection to the agent broke"
            );
        }
    };
    let running = async move {
        let both = async { tokio::join!(talking, write(input, to_write, &gate, close)) };
        tokio::select! {
            _ = both => {}
            () = gate.unread() => deaf.put(Heard::Deaf),
        }
    };
    (hearing, running)
}

/// The first words with an agent: what it can do, and the session.
async fn open(
    agent: &v1::ConnectionTo<Agent>,
    opening: Opening,
    queue: &Queue,
) -> Result<Opened, Trouble> {
    let profile = &opening.profile;
    // What the client offers stays empty: no files, no terminal, nothing to fill in.
    let hello = InitializeRequest::new(ProtocolVersion::V1)
        .client_info(Implementation::new("coach", env!("CARGO_PKG_VERSION")));
    let hello = agent.send_request(hello).block_task().await;
    let hello = hello.map_err(|error| match Trouble::of(profile, &error) {
        // Whatever it says to this, the two do not speak the same protocol.
        Trouble::Failed(_) => Trouble::Failed(failure::of(profile, FailureKind::Outdated)),
        gone => gone,
    })?;
    let version = hello.agent_info.map_or_else(
        || profile.name.clone(),
        |agent| format!("{} {}", agent.name, agent.version),
    );
    let can = hello.agent_capabilities;
    let (session, choice, asked_again) = match opening.purpose.clone() {
        Purpose::Talk {
            session,
            choice,
            asked_again,
        } => (session, choice, asked_again),
        Purpose::Delete(session) => {
            if can.session_capabilities.delete.is_some() {
                let request = DeleteSessionRequest::new(session);
                // Best effort: one that is not there is as good as deleted.
                if let Err(error) = agent.send_request(request).block_task().await {
                    tracing::debug!(code = error.code.value(), "a session was not deleted");
                }
            }
            return Ok(Opened {
                version,
                talk: None,
            });
        }
        Purpose::Look => {
            return Ok(Opened {
                version,
                talk: None,
            });
        }
    };
    if !can.mcp_capabilities.http {
        let failure = failure::of(profile, FailureKind::NoTools);
        return Err(Trouble::Failed(failure));
    }
    let setup = Setup::new(&opening, &can);
    let is_briefed = setup.system_prompt.is_some();
    let resumed = match session {
        Some(session) => {
            queue.put(Heard::Resuming);
            let options = setup.resume(agent, &can, &session, asked_again).await?;
            options.map(|offered| (session, offered))
        }
        None => None,
    };
    let is_resumed = resumed.is_some();
    let (session, offered) = match resumed {
        Some(resumed) => resumed,
        None => setup
            .begin(agent)
            .await
            .map_err(|error| Trouble::of(profile, &error))?,
    };
    let offers = choice::apply(agent, profile, &session, offered, &choice).await?;
    let talk = Talk {
        agent: agent.clone(),
        queue: queue.sender.downgrade(),
        gate: Arc::clone(&queue.gate),
        profile: Arc::clone(profile),
        session,
        is_resumed,
        is_briefed,
        has_quota: can.quota.is_some(),
        offers: Arc::new(offers),
    };
    Ok(Opened {
        version,
        talk: Some(talk),
    })
}

/// What a session is given, whether it is new or taken up.
struct Setup<'a> {
    opening: &'a Opening,
    servers: Vec<McpServer>,
    system_prompt: Option<SystemPrompt>,
}

impl<'a> Setup<'a> {
    fn new(opening: &'a Opening, can: &AgentCapabilities) -> Self {
        let secret = format!("Bearer {}", opening.server.secret);
        let server = McpServerHttp::new(coach_mcp::SERVER_NAME, opening.server.url.clone())
            .headers(vec![HttpHeader::new("Authorization", secret)]);
        let system_prompt = can.session_capabilities.system_prompt.as_ref().map(|can| {
            let can_override = can
                .mode
                .as_ref()
                .is_some_and(|mode| mode.override_.is_some());
            let mode = if can_override {
                SystemPromptMode::Override
            } else {
                SystemPromptMode::Append
            };
            SystemPrompt::new(vec![program::instructions().into()]).mode(mode)
        });
        Self {
            opening,
            servers: vec![McpServer::Http(server)],
            system_prompt,
        }
    }

    /// A new session and what can be chosen in it.
    async fn begin(
        &self,
        agent: &v1::ConnectionTo<Agent>,
    ) -> Result<(String, Offered), agent_client_protocol::Error> {
        let request = NewSessionRequest::new(self.opening.workspace.clone())
            .mcp_servers(self.servers.clone())
            .system_prompt(self.system_prompt.clone())
            .meta(self.opening.profile.session_meta.clone());
        let session = agent.send_request(request).block_task().await?;
        let offered = Offered {
            is_new: true,
            options: session.config_options.unwrap_or_default(),
            modes: session.modes,
        };
        Ok((session.session_id.0.to_string(), offered))
    }

    /// Takes an earlier session up, and says what can be chosen in it. None if it could not:
    /// one that is not there any more is given up, once the agent has been asked again, and
    /// nothing else gives it up. What may pass is told as what it is.
    async fn resume(
        &self,
        agent: &v1::ConnectionTo<Agent>,
        can: &AgentCapabilities,
        session: &str,
        asked_again: bool,
    ) -> Result<Option<Offered>, Trouble> {
        let profile = &self.opening.profile;
        let workspace = self.opening.workspace.clone();
        let answer = if can.session_capabilities.resume.is_some() {
            let request = ResumeSessionRequest::new(session.to_owned(), workspace)
                .mcp_servers(self.servers.clone())
                .system_prompt(self.system_prompt.clone())
                .meta(profile.session_meta.clone());
            let answer = agent.send_request(request).block_task().await;
            answer.map(|answer| (answer.config_options, answer.modes))
        } else if can.load_session {
            // It says all of the conversation again, before its answer: nobody is in a turn
            // then, so that is not heard.
            let request = LoadSessionRequest::new(session.to_owned(), workspace)
                .mcp_servers(self.servers.clone())
                .system_prompt(self.system_prompt.clone())
                .meta(profile.session_meta.clone());
            let answer = agent.send_request(request).block_task().await;
            answer.map(|answer| (answer.config_options, answer.modes))
        } else {
            return Ok(None);
        };
        let error = match answer {
            Ok((options, modes)) => {
                let options = options.unwrap_or_default();
                return Ok(Some(Offered {
                    is_new: false,
                    options,
                    modes,
                }));
            }
            Err(error) => error,
        };
        let error_of_agent = agent_error(&error);
        match Trouble::of(profile, &error) {
            Trouble::Failed(_) if !asked_again && failure::may_have_ended(&error_of_agent) => {
                Err(Trouble::Lost)
            }
            Trouble::Failed(_) if failure::is_lost(&error_of_agent) => Ok(None),
            trouble => Err(trouble),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn lines_are_read_whole_and_one_without_end_is_not_kept() {
        let long = "x".repeat(LONGEST_LINE + 1);
        let output = format!("one\n\n{long}\ntwo\nthr");
        let mut output = BufReader::with_capacity(1000, output.as_bytes());
        let mut read = Vec::new();
        while let Ok(Some(line)) = line(&mut output).await {
            read.push(String::from_utf8_lossy(&line).into_owned());
        }
        assert_eq!(read, ["one", "", "", "two", "thr"]);
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_more_is_read_while_too_much_waits() {
        let gate = Gate::default();
        let is_open = async || {
            let open = tokio::time::timeout(Duration::from_secs(1), gate.open());
            open.await.is_ok()
        };
        for _ in 1..MOST_WAITING {
            gate.put();
        }
        assert!(is_open().await);
        gate.put();
        assert!(!is_open().await);
        gate.put();
        gate.take();
        assert!(!is_open().await);
        // Freed while somebody waits, and while nobody does.
        let (opened, ()) = tokio::join!(is_open(), async { gate.take() });
        assert!(opened);
        gate.put();
        gate.take();
        assert!(is_open().await);
        // What is not written holds it as well.
        for _ in 0..MOST_WAITING {
            gate.say();
        }
        assert!(!is_open().await);
        gate.written();
        assert!(is_open().await);
    }

    #[tokio::test(start_paused = true)]
    async fn answers_that_nobody_reads_are_not_waited_for_without_end() {
        let gate = Gate::default();
        let unread = async |limit| timeout(limit, gate.unread()).await.is_ok();
        for _ in 1..MOST_WAITING {
            gate.say();
        }
        assert!(!unread(UNREAD_LIMIT * 2).await);
        gate.say();
        // One that reads, however slowly, is not ended.
        let slowly = async {
            for _ in 0..10 {
                tokio::time::sleep(UNREAD_LIMIT / 2).await;
                gate.written();
                gate.say();
            }
        };
        let limit = UNREAD_LIMIT * 11 / 2;
        let (is_unread, ()) = tokio::join!(unread(limit), slowly);
        assert!(!is_unread);
        assert!(unread(UNREAD_LIMIT + Duration::from_secs(1)).await);
    }
}
