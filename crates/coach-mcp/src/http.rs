//! Streamable HTTP on the loopback interface, closed by a secret.

use std::fmt;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};

use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use coach_app_core::App;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::net::TcpListener;
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::ServeOptions;
use crate::server::CoachServer;

/// Where the server is and what opens it.
#[derive(Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// The address of the MCP service.
    pub url: String,
    /// The bearer secret of this run.
    pub secret: String,
}

impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The secret must not end up in a log.
        f.debug_struct("Endpoint")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// A server that runs until this is dropped or [stopped](Self::stop).
#[derive(Debug)]
pub struct Handle {
    address: SocketAddr,
    endpoint: Endpoint,
    stop: CancellationToken,
    /// Cancelled when the task that serves is gone, however it went.
    ended: CancellationToken,
    _guard: DropGuard,
}

impl Handle {
    /// The address it listens on, always on the loopback interface.
    #[must_use]
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Where to connect, and with what.
    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Waits until the server no longer serves: after [`stop`](Self::stop), or
    /// because of a defect in it.
    pub fn ended(&self) -> impl Future<Output = ()> + Send + 'static {
        self.ended.clone().cancelled_owned()
    }

    /// Stops the server. Calls that wait for the rider are told so.
    pub fn stop(&self) {
        self.stop.cancel();
    }
}

/// Starts the server on the runtime this is called in.
///
/// # Errors
/// If no port can be had on the loopback interface.
pub async fn serve(app: App, options: ServeOptions) -> io::Result<Handle> {
    let stop = CancellationToken::new();
    // 122 random bits from the system.
    let secret = uuid::Uuid::new_v4().simple().to_string();
    let server = CoachServer::new(app, options, stop.clone());
    let service: StreamableHttpService<CoachServer, LocalSessionManager> =
        StreamableHttpService::new(
            move || Ok(server.clone()),
            Default::default(),
            StreamableHttpServerConfig::default().with_cancellation_token(stop.child_token()),
        );
    let expected = format!("Bearer {secret}");
    let authorise = middleware::from_fn(move |request: Request, next: Next| {
        let is_known = request
            .headers()
            .get(header::AUTHORIZATION)
            .is_some_and(|given| same(given.as_bytes(), expected.as_bytes()));
        async move {
            if is_known {
                Ok(next.run(request).await)
            } else {
                Err(StatusCode::UNAUTHORIZED)
            }
        }
    });
    let router = axum::Router::new()
        .nest_service("/mcp", service)
        .layer(authorise);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let address = listener.local_addr()?;
    let stopped = stop.clone();
    let ended = CancellationToken::new();
    let serving = ended.clone().drop_guard();
    tokio::spawn(async move {
        let _serving = serving;
        let served =
            axum::serve(listener, router).with_graceful_shutdown(stopped.clone().cancelled_owned());
        // It ends when it is told to, or by a panic: `ended` tells of either.
        let _ = served.await;
    });
    Ok(Handle {
        address,
        endpoint: Endpoint {
            url: format!("http://{address}/mcp"),
            secret,
        },
        _guard: stop.clone().drop_guard(),
        stop,
        ended,
    })
}

/// Compares without saying by its time how much was right.
fn same(given: &[u8], expected: &[u8]) -> bool {
    given.len() == expected.len()
        && given
            .iter()
            .zip(expected)
            .fold(0, |difference, (a, b)| difference | (a ^ b))
            == 0
}
