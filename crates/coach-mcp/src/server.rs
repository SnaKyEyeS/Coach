//! The server as MCP sees it: lists, calls, resources and prompts.

use std::sync::Arc;

use coach_app_core::App;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams,
    GetPromptResponse, Implementation, ListPromptsResult, ListResourcesResult, ListToolsResult,
    PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult,
    Resource, ResourceContents, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData, ServerHandler, ServiceExt as _};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::sync::CancellationToken;

use crate::brief::ResourceError;
use crate::toolbox::Toolbox;
use crate::{SERVER_NAME, ServeOptions, brief};

#[derive(Clone)]
pub(crate) struct CoachServer {
    toolbox: Toolbox,
}

impl CoachServer {
    pub(crate) fn new(app: App, options: ServeOptions, stopped: CancellationToken) -> Self {
        Self {
            toolbox: Toolbox::new(app, options, stopped),
        }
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
        let list = self
            .toolbox
            .list()
            .into_iter()
            .map(|tool| {
                let annotations = ToolAnnotations::new()
                    .read_only(!tool.writes)
                    .open_world(false);
                Tool::new(tool.name, tool.description, Arc::new(tool.schema))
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
        let outcome = self
            .toolbox
            .call(&request.name, arguments, context.ct)
            .await;
        let content = vec![ContentBlock::text(outcome.text)];
        let result = if outcome.is_error {
            CallToolResult::error(content)
        } else {
            CallToolResult::success(content)
        };
        Ok(result.into())
    }

    async fn list_resources(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let resources = self.toolbox.resources().into_iter();
        let resources = resources
            .map(|one| Resource::new(one.uri, one.name).with_mime_type(one.mime))
            .collect();
        Ok(ListResourcesResult::with_all_items(resources))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let (text, mime) = self
            .toolbox
            .read_resource(&request.uri)
            .await
            .map_err(|error| match error {
                ResourceError::NotFound => {
                    ErrorData::resource_not_found("there is no such resource", None)
                }
                ResourceError::Failed(why) => ErrorData::internal_error(why, None),
            })?;
        let contents = ResourceContents::text(text, request.uri).with_mime_type(mime);
        Ok(ReadResourceResult::new(vec![contents]).into())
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
