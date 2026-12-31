//! The server as MCP sees it: lists, calls, resources and prompts.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use coach_app_core::App;
use futures::FutureExt as _;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams,
    GetPromptResponse, Implementation, ListPromptsResult, ListResourcesResult, ListToolsResult,
    PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse, ServerCapabilities,
    ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData, ServerHandler, ServiceExt as _};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::sync::CancellationToken;

use crate::tools::{self, Call};
use crate::{SERVER_NAME, ServeOptions, brief, redact};

/// Longest record of what a tool was given, in characters.
const ARGUMENTS_KEPT: usize = 300;

#[derive(Clone)]
pub(crate) struct CoachServer {
    app: App,
    options: Arc<ServeOptions>,
    /// Cancelled when the server is stopped.
    stopped: CancellationToken,
}

impl CoachServer {
    pub(crate) fn new(app: App, options: ServeOptions, stopped: CancellationToken) -> Self {
        Self {
            app,
            options: Arc::new(options),
            stopped,
        }
    }

    /// Runs one tool and records that it was called.
    async fn run(
        &self,
        name: &str,
        mut arguments: Value,
        cancelled: CancellationToken,
    ) -> CallToolResult {
        // What the coach writes is kept, and may be sent to the rider's other
        // services. Claude Code tells it the account's address: none goes in.
        redact::addresses(&mut arguments);
        let brief = short(&arguments.to_string(), ARGUMENTS_KEPT);
        let (result, outcome) = match tools::find(name) {
            Some(tool) => {
                let call = Call {
                    app: self.app.clone(),
                    options: Arc::clone(&self.options),
                    cancelled,
                    stopped: self.stopped.clone(),
                    arguments,
                };
                // One that dies is answered too: the coach would wait for it for good.
                match AssertUnwindSafe((tool.run)(call)).catch_unwind().await {
                    Ok(Ok(done)) => (
                        CallToolResult::success(vec![ContentBlock::text(done.result.to_string())]),
                        done.outcome,
                    ),
                    Ok(Err(error)) => failure(&error.0),
                    Err(_) => failure("the app has a defect in this tool: it gave no answer"),
                }
            }
            None => failure(&format!("there is no tool \"{}\"", short(name, 60))),
        };
        // The call stands even if it cannot be noted: the rider's data is not at
        // stake, and the app tells him of a failing disk in other places.
        let _ = self.app.record_coach_call(name, brief, outcome).await;
        result
    }
}

fn failure(message: &str) -> (CallToolResult, String) {
    (
        CallToolResult::error(vec![ContentBlock::text(message)]),
        short(&format!("error: {message}"), ARGUMENTS_KEPT),
    )
}

fn short(text: &str, longest: usize) -> String {
    match text.char_indices().nth(longest) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

impl ServerHandler for CoachServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .enable_prompts()
            .build();
        ServerConfig::new(capabilities)
            .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
            .with_instructions(brief())
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let list = tools::all()
            .iter()
            .map(|tool| {
                let schema = match (tool.schema)() {
                    Value::Object(schema) => schema,
                    _ => Default::default(),
                };
                let annotations = ToolAnnotations::new()
                    .read_only(!tool.writes)
                    .open_world(false);
                Tool::new(tool.name, tool.description, Arc::new(schema))
                    .with_title(tool.label)
                    .with_annotations(annotations)
            })
            .collect();
        Ok(ListToolsResult::with_all_items(list))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        Ok(self.run(&request.name, arguments, context.ct).await.into())
    }

    async fn list_resources(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult::with_all_items(brief::resources()))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let resource = brief::read_resource(&self.app, &request.uri).await?;
        Ok(resource.into())
    }

    async fn list_prompts(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        Ok(ListPromptsResult::with_all_items(brief::prompts()))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        let prompt = brief::prompt(&request.name, request.arguments.as_ref())?;
        Ok(prompt.into())
    }
}

/// Serves the same tools over a byte stream, for a test or for standard input
/// and output, until the other end closes it.
///
/// Returns at once; the server runs on the runtime this is called in.
pub fn serve_stream<S>(app: App, options: ServeOptions, stream: S)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let server = CoachServer::new(app, options, CancellationToken::new());
    tokio::spawn(async move {
        // Both ends of a failed connection are told by the other side.
        if let Ok(running) = server.serve(stream).await {
            let _ = running.waiting().await;
        }
    });
}
