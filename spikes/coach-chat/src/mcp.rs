//! MCP server over the store, Streamable HTTP on 127.0.0.1, inside the app process.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::schemars::{self, JsonSchema};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use crate::approval::Gate;
use crate::store::{Change, Store, TODAY, Workout};

pub const READ_TOOLS: [&str; 2] = ["get_profile", "list_sessions"];
pub const WRITE_TOOLS: [&str; 2] = ["move_session", "create_workout"];
pub const PROMPT_TOOL: &str = "approve";

/// Who holds the approval: our write tools, or Claude Code's permission prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalMode {
    /// Write tools block in the server until the rider answers.
    Gate,
    /// `--permission-prompt-tool`: Claude Code asks our `approve` tool first.
    PromptTool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MoveArgs {
    /// Session id from list_sessions.
    pub session_id: u32,
    /// New date, YYYY-MM-DD.
    pub new_date: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateArgs {
    /// Date, YYYY-MM-DD.
    pub date: String,
    pub workout: Workout,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PromptArgs {
    pub tool_name: String,
    pub input: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    #[allow(dead_code)]
    pub tool_use_id: Option<String>,
}

#[derive(Clone)]
struct Coach {
    store: Store,
    gate: Gate,
    mode: ApprovalMode,
    tool_router: ToolRouter<Self>,
}

fn ok(text: String) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(text)])
}

fn fail(text: String) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(text)])
}

impl Coach {
    async fn write(&self, tool: &str, change: Change, cancelled: CancellationToken) -> CallToolResult {
        let summary = match self.store.describe(&change) {
            Ok(s) => s,
            Err(e) => return fail(format!("invalid: {e}")),
        };
        if self.mode == ApprovalMode::Gate {
            // A cancelled turn must never apply its pending change.
            let accepted = tokio::select! {
                biased;
                () = cancelled.cancelled() => return fail("cancelled".into()),
                a = self.gate.ask(tool, summary) => a,
            };
            if !accepted {
                return ok("DECLINED by the rider in the app. Nothing was changed. Do not retry.".into());
            }
        }
        match self.store.apply(change) {
            Ok(done) => ok(format!("APPLIED: {done}")),
            Err(e) => fail(format!("invalid: {e}")),
        }
    }
}

#[tool_router]
impl Coach {
    #[tool(description = "The rider's profile (FTP, weight) and today's date.", annotations(read_only_hint = true))]
    fn get_profile(&self) -> CallToolResult {
        let p = self.store.lock().profile.clone();
        ok(serde_json::json!({ "today": TODAY, "profile": p }).to_string())
    }

    #[tool(description = "All planned sessions with ids and dates, and today's date.", annotations(read_only_hint = true))]
    fn list_sessions(&self) -> CallToolResult {
        let s = self.store.lock().sessions.clone();
        ok(serde_json::json!({ "today": TODAY, "sessions": s }).to_string())
    }

    #[tool(description = "Move a planned session to another date. The rider must accept it in the app; the result says whether it was applied.")]
    async fn move_session(
        &self,
        Parameters(a): Parameters<MoveArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> CallToolResult {
        self.write("move_session", Change::Move { id: a.session_id, to: a.new_date }, ctx.ct).await
    }

    #[tool(description = "Create a structured workout on a date. The rider must accept it in the app; the result says whether it was applied.")]
    async fn create_workout(
        &self,
        Parameters(a): Parameters<CreateArgs>,
        ctx: RequestContext<RoleServer>,
    ) -> CallToolResult {
        self.write("create_workout", Change::Create { date: a.date, workout: a.workout }, ctx.ct).await
    }

    #[tool(description = "Permission prompt handler for the host. Not for the model.")]
    async fn approve(&self, Parameters(a): Parameters<PromptArgs>, ctx: RequestContext<RoleServer>) -> CallToolResult {
        let tool = a.tool_name.rsplit("__").next().unwrap_or_default().to_string();
        let input = serde_json::Value::Object(a.input.clone());
        let change = match tool.as_str() {
            "move_session" => serde_json::from_value::<MoveArgs>(input.clone())
                .map(|m| Change::Move { id: m.session_id, to: m.new_date }),
            "create_workout" => serde_json::from_value::<CreateArgs>(input.clone())
                .map(|c| Change::Create { date: c.date, workout: c.workout }),
            _ => return ok(deny("tool not allowed")),
        };
        let summary = match change.map_err(|e| e.to_string()).and_then(|c| self.store.describe(&c)) {
            Ok(s) => s,
            Err(e) => return ok(deny(&format!("invalid: {e}"))),
        };
        let accepted = tokio::select! {
            biased;
            () = ctx.ct.cancelled() => false,
            a = self.gate.ask(&tool, summary) => a,
        };
        ok(if accepted {
            serde_json::json!({ "behavior": "allow", "updatedInput": input }).to_string()
        } else {
            deny("The rider declined this change in the app. Nothing was changed. Do not retry.")
        })
    }
}

fn deny(message: &str) -> String {
    serde_json::json!({ "behavior": "deny", "message": message }).to_string()
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Coach {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
}

/// A running server. Dropping it stops it.
pub struct McpServer {
    pub addr: SocketAddr,
    pub secret: String,
    stop: CancellationToken,
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

pub async fn serve(store: Store, gate: Gate, mode: ApprovalMode) -> std::io::Result<McpServer> {
    let stop = CancellationToken::new();
    let secret = uuid::Uuid::new_v4().simple().to_string();
    let service: StreamableHttpService<Coach, LocalSessionManager> = StreamableHttpService::new(
        move || {
            let mut tool_router = Coach::tool_router();
            if mode != ApprovalMode::PromptTool {
                tool_router.remove_route(PROMPT_TOOL);
            }
            Ok::<_, std::io::Error>(Coach { store: store.clone(), gate: gate.clone(), mode, tool_router })
        },
        Arc::default(),
        StreamableHttpServerConfig::default().with_cancellation_token(stop.child_token()),
    );
    let expected = format!("Bearer {secret}");
    let auth = middleware::from_fn(move |req: Request, next: Next| {
        let good = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) == Some(&expected);
        async move {
            if good { Ok(next.run(req).await) } else { Err(StatusCode::UNAUTHORIZED) }
        }
    });
    let router = axum::Router::new().nest_service("/mcp", service).layer(auth);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let ct = stop.clone();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move { ct.cancelled().await })
            .await;
    });
    Ok(McpServer { addr, secret, stop })
}
