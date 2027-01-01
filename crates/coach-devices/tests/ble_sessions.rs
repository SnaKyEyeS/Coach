//! Two connections to the system's Bluetooth service at once, as after a fault of the adapter:
//! the devices of before are still held through the old one while the new one is in use. From
//! `bluez-async` 0.9.2 on the old one closes with its last user. Which is when, and what the new
//! one has asked for is left alone.
//!
//! The service is a stand-in of this test's own. It keeps what a client has claimed (a discovery,
//! the notifications of a characteristic) by client, and drops a client's claims when that client
//! is gone, as BlueZ is known to: **that it does so was not tried with the real one.** In a
//! process of its own, for its address is told by a variable.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(target_os = "linux")]

use std::io::{Read as _, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use coach_devices::transport::{BleTransport, CharacteristicId, DeviceId, Transport};
use uuid::Uuid;

const ADDRESS: &str = "DBUS_SYSTEM_BUS_ADDRESS";
const TRAINER: &str = "00:00:5E:00:53:01";
const ADAPTER: &str = "/org/bluez/hci0";
const DEVICE: &str = "/org/bluez/hci0/dev_00_00_5E_00_53_01";
const SERVICE: &str = "/org/bluez/hci0/dev_00_00_5E_00_53_01/service0010";
const VALUE: &str = "/org/bluez/hci0/dev_00_00_5E_00_53_01/service0010/char0011";
const SERVICE_UUID: &str = "00001826-0000-1000-8000-00805f9b34fb";
const VALUE_UUID: &str = "00002ad2-0000-1000-8000-00805f9b34fb";

// ---- As much of D-Bus as it takes ------------------------------------------------

/// What is written of a message.
#[derive(Default)]
struct Out(Vec<u8>);

enum Prop {
    Text(&'static str),
    Yes(bool),
    Texts(&'static [&'static str]),
    Bytes(Vec<u8>),
}

impl Out {
    fn align(&mut self, to: usize) {
        self.0.resize(self.0.len().next_multiple_of(to), 0);
    }

    fn word(&mut self, word: usize) {
        self.align(4);
        self.0.extend(u32::try_from(word).unwrap().to_le_bytes());
    }

    fn text(&mut self, text: &str) {
        self.word(text.len());
        self.0.extend(text.bytes());
        self.0.push(0);
    }

    fn signature(&mut self, text: &str) {
        self.0.push(u8::try_from(text.len()).unwrap());
        self.0.extend(text.bytes());
        self.0.push(0);
    }

    /// An array whose items begin at a multiple of this.
    fn array(&mut self, align: usize, items: impl FnOnce(&mut Self)) {
        self.word(0);
        let length = self.0.len() - 4;
        self.align(align);
        let start = self.0.len();
        items(self);
        let bytes = u32::try_from(self.0.len() - start).unwrap();
        self.0[length..length + 4].copy_from_slice(&bytes.to_le_bytes());
    }

    fn variant(&mut self, value: &Prop) {
        match value {
            Prop::Text(text) => {
                self.signature("s");
                self.text(text);
            }
            Prop::Yes(yes) => {
                self.signature("b");
                self.word(usize::from(*yes));
            }
            Prop::Texts(texts) => {
                self.signature("as");
                self.array(4, |out| texts.iter().for_each(|text| out.text(text)));
            }
            Prop::Bytes(bytes) => {
                self.signature("ay");
                self.array(1, |out| out.0.extend(bytes));
            }
        }
    }

    fn props(&mut self, props: &[(&str, Prop)]) {
        self.array(8, |out| {
            for (name, value) in props {
                out.align(8);
                out.text(name);
                out.variant(value);
            }
        });
    }
}

fn word(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

struct Call {
    serial: usize,
    path: String,
    member: String,
    body: Vec<u8>,
}

/// The next call, or none once the client is gone.
fn call(stream: &mut UnixStream) -> Option<Call> {
    let mut head = [0; 16];
    stream.read_exact(&mut head).ok()?;
    let mut fields = vec![0; word(&head, 12).next_multiple_of(8)];
    stream.read_exact(&mut fields).ok()?;
    let mut body = vec![0; word(&head, 4)];
    stream.read_exact(&mut body).ok()?;
    let (mut path, mut member) = (String::new(), String::new());
    let mut at = 0;
    while at + 8 <= word(&head, 12) {
        let (code, kind) = (fields[at], fields[at + 2]);
        at += 4;
        match kind {
            b'g' => at += usize::from(fields[at]) + 2,
            b'u' => at += 4,
            _ => {
                let length = word(&fields, at);
                let text = String::from_utf8_lossy(&fields[at + 4..at + 4 + length]).into_owned();
                match code {
                    1 => path = text,
                    3 => member = text,
                    _ => {}
                }
                at += 4 + length + 1;
            }
        }
        at = at.next_multiple_of(8);
    }
    Some(Call {
        serial: word(&head, 8),
        path,
        member,
        body,
    })
}

/// A message: an answer to a call, or a signal of a characteristic's new value.
fn message(answers: Option<usize>, signature: &str, body: &[u8]) -> Vec<u8> {
    let mut out = Out(vec![b'l', if answers.is_some() { 2 } else { 4 }, 1, 1]);
    out.word(body.len());
    out.word(7);
    out.array(8, |out| {
        if let Some(serial) = answers {
            out.0.push(5);
            out.signature("u");
            out.word(serial);
        } else {
            for (code, kind, text) in [
                (1, "o", VALUE),
                (2, "s", "org.freedesktop.DBus.Properties"),
                (3, "s", "PropertiesChanged"),
            ] {
                out.align(8);
                out.0.push(code);
                out.signature(kind);
                out.text(text);
            }
        }
        out.align(8);
        out.0.push(7);
        out.signature("s");
        out.text("org.bluez");
        if !signature.is_empty() {
            out.align(8);
            out.0.push(8);
            out.signature("g");
            out.signature(signature);
        }
    });
    out.align(8);
    out.0.extend(body);
    out.0
}

// ---- The service -----------------------------------------------------------------

fn props_of(path: &str) -> (&'static str, Vec<(&'static str, Prop)>) {
    use Prop::{Text, Texts, Yes};
    match path {
        ADAPTER => (
            "org.bluez.Adapter1",
            vec![
                ("Address", Text("00:00:5E:00:53:00")),
                ("AddressType", Text("public")),
                ("Modalias", Text("usb:v1D6Bp0246d0537")),
                ("Name", Text("here")),
                ("Alias", Text("here")),
                ("Powered", Yes(true)),
                ("Discovering", Yes(false)),
            ],
        ),
        DEVICE => (
            "org.bluez.Device1",
            vec![
                ("Address", Text(TRAINER)),
                ("AddressType", Text("public")),
                ("Name", Text("Trainer")),
                ("Paired", Yes(false)),
                ("Connected", Yes(true)),
                ("ServicesResolved", Yes(true)),
                ("Trusted", Yes(false)),
                ("Blocked", Yes(false)),
                ("LegacyPairing", Yes(false)),
            ],
        ),
        SERVICE => (
            "org.bluez.GattService1",
            vec![("UUID", Text(SERVICE_UUID)), ("Primary", Yes(true))],
        ),
        VALUE => (
            "org.bluez.GattCharacteristic1",
            vec![
                ("UUID", Text(VALUE_UUID)),
                ("Flags", Texts(&["notify", "read"])),
            ],
        ),
        path => panic!("{path}"),
    }
}

#[derive(Default)]
struct Service {
    clients: Vec<Option<UnixStream>>,
    /// Who did what, in order.
    done: Vec<(usize, String)>,
    /// What each has claimed.
    claims: Vec<(usize, &'static str)>,
}

impl Service {
    fn claims(&mut self, client: usize, what: &'static str, is_claimed: bool) {
        self.claims.retain(|claim| *claim != (client, what));
        if is_claimed {
            self.claims.push((client, what));
        }
    }

    /// The trainer says something: whoever listens hears it, if anybody has claimed it.
    fn says(&mut self, value: u8) {
        if !self.claims.iter().any(|(_, what)| *what == "value") {
            return;
        }
        let mut body = Out::default();
        body.text("org.bluez.GattCharacteristic1");
        body.props(&[("Value", Prop::Bytes(vec![value]))]);
        body.array(4, |_| {});
        let signal = message(None, "sa{sv}as", &body.0);
        for client in self.clients.iter_mut().flatten() {
            client.write_all(&signal).unwrap();
        }
    }
}

fn answer(call: &Call) -> (&'static str, Out) {
    let mut out = Out::default();
    let signature = match call.member.as_str() {
        "Hello" => {
            out.text(":1.1");
            "s"
        }
        "GetManagedObjects" => {
            out.array(8, |out| {
                for path in [ADAPTER, DEVICE] {
                    let (interface, props) = props_of(path);
                    out.align(8);
                    out.text(path);
                    out.array(8, |out| {
                        out.text(interface);
                        out.props(&props);
                    });
                }
            });
            "a{oa{sa{sv}}}"
        }
        "GetAll" => {
            out.props(&props_of(&call.path).1);
            "a{sv}"
        }
        "Get" => {
            let body = String::from_utf8_lossy(&call.body);
            let props = props_of(&call.path).1;
            let asked = props.iter().find(|(name, _)| body.contains(name)).unwrap();
            out.variant(&asked.1);
            "v"
        }
        "Introspect" => {
            let child = match call.path.as_str() {
                DEVICE => r#"<node name="service0010"/>"#,
                SERVICE => r#"<node name="char0011"/>"#,
                _ => "",
            };
            out.text(&format!("<node>{child}</node>"));
            "s"
        }
        _ => "",
    };
    (signature, out)
}

fn talk(service: &Mutex<Service>, client: usize, mut stream: UnixStream) {
    loop {
        let mut line = Vec::new();
        while !line.ends_with(b"\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            line.push(byte[0]);
        }
        let line = String::from_utf8_lossy(&line);
        if line.contains("AUTH") {
            let hello = b"OK 0123456789abcdef0123456789abcdef\r\n";
            stream.write_all(hello).unwrap();
        } else if line.starts_with("NEGOTIATE") {
            stream.write_all(b"AGREE_UNIX_FD\r\n").unwrap();
        } else if line.starts_with("BEGIN") {
            break;
        }
    }
    while let Some(call) = call(&mut stream) {
        let mut service = service.lock().unwrap();
        match call.member.as_str() {
            "StartNotify" => service.claims(client, "value", true),
            "StopNotify" => service.claims(client, "value", false),
            "StartDiscovery" => service.claims(client, "discovery", true),
            "StopDiscovery" => service.claims(client, "discovery", false),
            _ => {}
        }
        let (signature, body) = answer(&call);
        service.done.push((client, call.member));
        let answer = message(Some(call.serial), signature, &body.0);
        if stream.write_all(&answer).is_err() {
            break;
        }
    }
    let mut service = service.lock().unwrap();
    service.done.push((client, "is gone".to_owned()));
    service.clients[client] = None;
    service.claims.retain(|(whose, _)| *whose != client);
}

fn serve(socket: &str) -> Arc<Mutex<Service>> {
    let listener = UnixListener::bind(socket).unwrap();
    let service = Arc::new(Mutex::new(Service::default()));
    let here = Arc::clone(&service);
    std::thread::spawn(move || {
        for (client, stream) in listener.incoming().enumerate() {
            let stream = stream.unwrap();
            let other = stream.try_clone().unwrap();
            here.lock().unwrap().clients.push(Some(other));
            let service = Arc::clone(&here);
            std::thread::spawn(move || talk(&service, client, stream));
        }
    });
    service
}

// ---- The test --------------------------------------------------------------------

#[test]
fn an_old_session_closes_with_its_last_user_and_takes_nothing_from_the_new_one() {
    let name = "an_old_session_closes_with_its_last_user_and_takes_nothing_from_the_new_one";
    let address = std::env::var(ADDRESS).unwrap_or_default();
    if let Some(socket) = address.strip_prefix("unix:path=")
        && socket.ends_with("of-two-sessions")
    {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        return runtime.block_on(two_sessions(&serve(socket)));
    }
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("of-two-sessions");
    let mut tried = Command::new("timeout")
        .arg("60")
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(ADDRESS, format!("unix:path={}", socket.display()))
        .spawn()
        .unwrap();
    assert!(tried.wait().unwrap().success());
}

async fn soon(what: &str, holds: impl Fn() -> bool) {
    let begun = Instant::now();
    while !holds() {
        assert!(begun.elapsed() < Duration::from_secs(10), "{what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn two_sessions(service: &Arc<Mutex<Service>>) {
    let is_gone = |client: usize| service.lock().unwrap().clients[client].is_none();
    let count = |client, what: &str| {
        let service = service.lock().unwrap();
        let done = service.done.iter();
        done.filter(|(who, did)| (*who, did.as_str()) == (client, what))
            .count()
    };
    let trainer = DeviceId(TRAINER.to_owned());
    let value = CharacteristicId {
        service: Uuid::parse_str(SERVICE_UUID).unwrap(),
        characteristic: Uuid::parse_str(VALUE_UUID).unwrap(),
    };

    let old = BleTransport::new().await.unwrap();
    let mut old_scan = old.scan().await.unwrap();
    assert_eq!(old_scan.recv().await.unwrap().id, trainer);
    let old_link = old.connect(&trainer).await.unwrap();
    let mut old_values = old_link.subscribe(value).await.unwrap();
    // The adapter is given up, and looked for again.
    drop(old);
    let new = BleTransport::new().await.unwrap();
    let mut new_scan = new.scan().await.unwrap();
    assert_eq!(new_scan.recv().await.unwrap().id, trainer);
    let new_link = new.connect(&trainer).await.unwrap();
    let mut new_values = new_link.subscribe(value).await.unwrap();

    // Both are used, and both are there.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!is_gone(0) && !is_gone(1));
    service.lock().unwrap().says(1);
    assert_eq!(old_values.recv().await, Some(vec![1]));
    assert_eq!(new_values.recv().await, Some(vec![1]));

    // The old search ends: it says so by itself, and the connection is still a device's.
    drop(old_scan);
    soon("the old search ends", || count(0, "StopDiscovery") == 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!is_gone(0));

    // The last user of the old one. On 0.9.1 it stayed for good, with what it had claimed.
    let begun = Instant::now();
    drop(old_link);
    soon("the old session is gone", || is_gone(0)).await;
    println!("the old session is gone after {:?}", begun.elapsed());
    assert!(!is_gone(1));
    assert_eq!(
        service.lock().unwrap().claims,
        [(1, "discovery"), (1, "value")]
    );
    // It has neither disconnected the trainer nor taken anything back for the new one.
    for client in [0, 1] {
        assert_eq!(count(client, "Disconnect"), 0);
        assert_eq!(count(client, "StopNotify"), 0);
    }
    assert_eq!(count(1, "StopDiscovery"), 0);
    service.lock().unwrap().says(2);
    assert_eq!(new_values.recv().await, Some(vec![2]));
    assert!(*new_link.link().borrow());
}
