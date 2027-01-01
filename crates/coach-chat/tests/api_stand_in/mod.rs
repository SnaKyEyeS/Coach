//! A stand-in for a model's API: a server on this computer that answers with what a test
//! tells it to, and keeps what it was asked. Nothing here reaches any other machine.

// Each test binary uses its own part of this.
#![allow(dead_code)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

/// What was asked.
#[derive(Debug, Clone)]
pub struct Asked {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

impl Asked {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(one, _)| one.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The messages of the request.
    pub fn messages(&self) -> Vec<Value> {
        self.body["messages"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    /// The words of the latest message that the rider's side wrote, and how many requests
    /// with results of tools have followed it.
    pub fn last_said(&self) -> (String, usize) {
        let mut results = 0;
        for message in self.messages().iter().rev() {
            if message["role"] != "user" {
                continue;
            }
            let content = &message["content"];
            if let Some(text) = content[0]["text"].as_str() {
                return (text.to_owned(), results);
            }
            results += 1;
        }
        (String::new(), results)
    }

    /// The text of the latest result of a tool.
    pub fn last_result(&self) -> String {
        let messages = self.messages();
        let content = messages.last().map(|message| message["content"].clone());
        let content = content.unwrap_or_default();
        content[0]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }
}

/// A part of an answer.
#[derive(Debug, Clone)]
pub enum Step {
    /// An event of the stream, with its data.
    Event(Value),
    /// Bytes as they are.
    Raw(String),
    Wait(Duration),
    /// Says nothing more and keeps the connection open until the other end closes it.
    Hang,
    /// Says this again and again, until the other end closes the connection.
    Again(Value, Duration),
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub steps: Vec<Step>,
}

impl Reply {
    pub fn stream(steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            status: 200,
            headers: vec![("content-type".into(), "text/event-stream".into())],
            steps: steps.into_iter().collect(),
        }
    }

    /// An error as the API writes it.
    pub fn error(status: u16, kind: &str, message: &str) -> Self {
        let body = json!({"type": "error", "error": {"type": kind, "message": message}});
        Self::body(status, body)
    }

    pub fn body(status: u16, body: Value) -> Self {
        Self {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            steps: vec![Step::Raw(body.to_string())],
        }
    }

    pub fn with(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

pub fn start_message() -> Step {
    Step::Event(json!({"type": "message_start", "message": {
        "id": "msg_1", "type": "message", "role": "assistant", "content": [],
        "usage": {"input_tokens": 100, "cache_read_input_tokens": 20,
                  "cache_creation_input_tokens": 3, "output_tokens": 1}}}))
}

fn block(index: usize, block: Value, deltas: Vec<Value>) -> Vec<Step> {
    let mut steps = vec![Step::Event(
        json!({"type": "content_block_start", "index": index, "content_block": block}),
    )];
    steps.extend(deltas.into_iter().map(|delta| {
        Step::Event(json!({"type": "content_block_delta", "index": index, "delta": delta}))
    }));
    steps.push(Step::Event(
        json!({"type": "content_block_stop", "index": index}),
    ));
    steps
}

pub fn text_block(index: usize, parts: &[&str]) -> Vec<Step> {
    let deltas = parts
        .iter()
        .map(|part| json!({"type": "text_delta", "text": part}))
        .collect();
    block(index, json!({"type": "text", "text": ""}), deltas)
}

pub fn thinking_block(index: usize, thought: &str, signature: &str) -> Vec<Step> {
    block(
        index,
        json!({"type": "thinking", "thinking": "", "signature": ""}),
        vec![
            json!({"type": "thinking_delta", "thinking": thought}),
            json!({"type": "signature_delta", "signature": signature}),
        ],
    )
}

/// A call of a tool, its arguments as they come: in two pieces.
pub fn tool_block(index: usize, id: &str, name: &str, arguments: &str) -> Vec<Step> {
    let half = arguments.len() / 2;
    let half = (half..=arguments.len())
        .find(|&at| arguments.is_char_boundary(at))
        .unwrap_or(0);
    let deltas = [&arguments[..half], &arguments[half..]]
        .iter()
        .map(|part| json!({"type": "input_json_delta", "partial_json": part}))
        .collect();
    let start = json!({"type": "tool_use", "id": id, "name": name, "input": {}});
    block(index, start, deltas)
}

pub fn stop(reason: &str) -> Vec<Step> {
    stop_after(reason, 10)
}

pub fn stop_after(reason: &str, output_tokens: u64) -> Vec<Step> {
    vec![
        Step::Event(json!({"type": "message_delta",
            "delta": {"stop_reason": reason}, "usage": {"output_tokens": output_tokens}})),
        Step::Event(json!({"type": "message_stop"})),
    ]
}

pub fn answer(parts: Vec<Vec<Step>>, reason: &str) -> Reply {
    let mut steps = vec![start_message()];
    steps.extend(parts.into_iter().flatten());
    steps.extend(stop(reason));
    Reply::stream(steps)
}

/// An answer of words only.
pub fn said(text: &str) -> Reply {
    answer(vec![text_block(0, &[text])], "end_turn")
}

/// An answer that calls one tool.
pub fn calls(id: &str, name: &str, arguments: &str) -> Reply {
    answer(vec![tool_block(0, id, name, arguments)], "tool_use")
}

type Script = dyn Fn(&Asked, usize) -> Reply + Send + Sync;

#[derive(Clone)]
pub struct StandIn {
    pub address: String,
    asked: Arc<Mutex<Vec<Asked>>>,
    closed: Arc<AtomicUsize>,
}

impl StandIn {
    /// Answers each request with what `script` makes of it and of its number.
    pub fn new(script: impl Fn(&Asked, usize) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!("http://{}", listener.local_addr().expect("a port"));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&asked);
        let closed = Arc::new(AtomicUsize::new(0));
        let ended = Arc::clone(&closed);
        let script: Arc<Script> = Arc::new(script);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let (kept, script) = (Arc::clone(&kept), Arc::clone(&script));
                let ended = Arc::clone(&ended);
                thread::spawn(move || serve(stream, &kept, &*script, &ended));
            }
        });
        Self {
            address,
            asked,
            closed,
        }
    }

    /// How many connections that it held open, silent or talking, the other end has closed.
    pub fn closed(&self) -> usize {
        self.closed.load(Ordering::SeqCst)
    }

    /// One reply after the other; the last for ever.
    pub fn in_turn(replies: Vec<Reply>) -> Self {
        Self::new(move |_, number| replies[number.min(replies.len() - 1)].clone())
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().expect("no panic").clone()
    }
}

fn serve(stream: TcpStream, asked: &Mutex<Vec<Asked>>, script: &Script, closed: &AtomicUsize) {
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let mut first = line.split_whitespace();
    let method = first.next().unwrap_or_default().to_owned();
    let path = first.next().unwrap_or_default().to_owned();
    let mut headers = Vec::new();
    let mut length = 0;
    loop {
        line.clear();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let Some((name, value)) = line.trim_end().split_once(':') else {
            break;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().unwrap_or(0);
        }
        headers.push((name.to_owned(), value.trim().to_owned()));
    }
    let mut body = vec![0; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let one = Asked {
        method,
        path,
        headers,
        body: serde_json::from_slice(&body).unwrap_or_default(),
    };
    let number = {
        let mut asked = asked.lock().expect("no panic");
        asked.push(one.clone());
        asked.len() - 1
    };
    let reply = script(&one, number);
    let mut head = format!("HTTP/1.1 {} X\r\nConnection: close\r\n", reply.status);
    for (name, value) in &reply.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    if out.write_all(head.as_bytes()).is_err() {
        return;
    }
    let event = |value: &Value| {
        let name = value["type"].as_str().unwrap_or("message");
        format!("event: {name}\ndata: {value}\n\n")
    };
    for step in reply.steps {
        let sent = match step {
            Step::Event(value) => out.write_all(event(&value).as_bytes()),
            Step::Raw(text) => out.write_all(text.as_bytes()),
            Step::Wait(time) => {
                thread::sleep(time);
                Ok(())
            }
            Step::Hang => {
                // Nothing more comes from the other end: this returns when it has closed.
                let _ = out.set_read_timeout(Some(Duration::from_secs(120)));
                if matches!(reader.read(&mut [0; 1]), Ok(0)) {
                    closed.fetch_add(1, Ordering::SeqCst);
                }
                return;
            }
            Step::Again(value, pause) => {
                while out.write_all(event(&value).as_bytes()).is_ok() {
                    thread::sleep(pause);
                }
                closed.fetch_add(1, Ordering::SeqCst);
                return;
            }
        };
        if sent.and_then(|()| out.flush()).is_err() {
            return;
        }
    }
}
