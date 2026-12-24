//! An app on simulated devices with the demo data, and a client of its server
//! over an in-memory pipe.

// Each test binary uses its own part of this.
#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use coach_app_core::{App, Clock, DataDir, DeviceSource, Options};
use coach_mcp::ServeOptions;
use jiff::Zoned;
use jiff::civil::Date;
use rmcp::ServiceExt as _;
use rmcp::model::CallToolRequestParams;
use rmcp::service::{RoleClient, RunningService};
use serde_json::Value;
use tempfile::TempDir;
use tokio::time::Instant;

/// A day with a sweet-spot session in the demo plan.
pub const TODAY: Date = jiff::civil::date(2026, 12, 22);

fn clock() -> Clock {
    let zone = jiff::tz::TimeZone::fixed(jiff::tz::offset(1));
    let start: Zoned = TODAY.at(17, 30, 0, 0).to_zoned(zone).unwrap();
    let origin = Instant::now();
    Arc::new(move || {
        let passed = Instant::now().saturating_duration_since(origin);
        start.checked_add(passed).unwrap()
    })
}

/// An app without data.
pub fn open(root: &TempDir) -> App {
    let options = Options {
        clock: clock(),
        ..Options::new(
            DataDir::at(root.path().join("data")),
            DeviceSource::Simulated { seed: 3 },
        )
    };
    App::attach(options).unwrap()
}

pub struct Bench {
    pub app: App,
    pub client: RunningService<RoleClient, ()>,
    pub root: TempDir,
}

/// What a tool answered.
#[derive(Debug)]
pub struct Told {
    pub is_error: bool,
    pub text: String,
}

impl Told {
    pub fn json(&self) -> Value {
        assert!(!self.is_error, "{}", self.text);
        serde_json::from_str(&self.text).unwrap()
    }

    pub fn error(&self) -> &str {
        assert!(self.is_error, "{}", self.text);
        &self.text
    }
}

pub async fn client(app: &App, options: ServeOptions) -> RunningService<RoleClient, ()> {
    let (server, client) = tokio::io::duplex(1 << 20);
    coach_mcp::serve_stream(app.clone(), options, server);
    ().serve(client).await.unwrap()
}

impl Bench {
    /// With the demo data; `propose` gives up waiting after so long.
    pub async fn with_wait(answer_wait: Duration) -> Self {
        let root = tempfile::tempdir().unwrap();
        let app = open(&root);
        app.fill_with_demo().await.unwrap();
        let options = ServeOptions {
            answer_wait: Some(answer_wait),
        };
        Self {
            client: client(&app, options).await,
            app,
            root,
        }
    }

    pub async fn new() -> Self {
        Self::with_wait(Duration::from_secs(60)).await
    }

    pub async fn call(&self, tool: &str, arguments: Value) -> Told {
        call(&self.client, tool, arguments).await
    }

    pub async fn get(&self, tool: &str, arguments: Value) -> Value {
        self.call(tool, arguments).await.json()
    }
}

pub async fn call(client: &RunningService<RoleClient, ()>, tool: &str, arguments: Value) -> Told {
    let Value::Object(arguments) = arguments else {
        panic!("arguments are an object");
    };
    let request = CallToolRequestParams::new(tool.to_owned()).with_arguments(arguments);
    let result = client.call_tool(request).await.unwrap();
    let text = result
        .content
        .iter()
        .filter_map(|block| block.as_text())
        .map(|block| block.text.clone())
        .collect();
    Told {
        is_error: result.is_error == Some(true),
        text,
    }
}
