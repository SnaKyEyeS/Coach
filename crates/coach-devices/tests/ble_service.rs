//! Where the connection to the system's Bluetooth service lives, and that making another one
//! holds up neither the thread of the devices nor what is connected already.
//!
//! The service is a socket of this test's own, which speaks as much of D-Bus as it takes to
//! be let in and to be asked for adapters: nothing of the computer's own is asked. In a process
//! of its own, for its address is told by a variable.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(target_os = "linux")]

use std::io::{Read as _, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use coach_devices::transport::BleTransport;
use tokio::sync::oneshot;

const ADDRESS: &str = "DBUS_SYSTEM_BUS_ADDRESS";
const LONG: Duration = Duration::from_secs(20);

/// The next line of the greeting.
fn line(stream: &mut UnixStream) -> String {
    let mut line = Vec::new();
    while !line.ends_with(b"\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        line.push(byte[0]);
    }
    String::from_utf8_lossy(&line).into_owned()
}

fn greet(stream: &mut UnixStream) {
    loop {
        let line = line(stream);
        if line.contains("AUTH") {
            let id = "0123456789abcdef0123456789abcdef";
            write!(stream, "OK {id}\r\n").unwrap();
        } else if line.starts_with("NEGOTIATE") {
            stream.write_all(b"AGREE_UNIX_FD\r\n").unwrap();
        } else if line.starts_with("BEGIN") {
            return;
        }
    }
}

fn number(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

/// The next message: its number, and all of it.
fn message(stream: &mut UnixStream) -> (usize, String) {
    let mut bytes = vec![0; 16];
    stream.read_exact(&mut bytes).unwrap();
    let rest = number(&bytes, 12).next_multiple_of(8) + number(&bytes, 4);
    let serial = number(&bytes, 8);
    let mut body = vec![0; rest];
    stream.read_exact(&mut body).unwrap();
    (serial, String::from_utf8_lossy(&body).into_owned())
}

/// Answers a message with one value of this type.
fn answer(stream: &mut UnixStream, to: usize, signature: &str, value: &[u8]) {
    let word = |number: usize| u32::try_from(number).unwrap().to_le_bytes();
    let mut fields = vec![5, 1, b'u', 0];
    fields.extend(word(to));
    fields.extend([8, 1, b'g', 0, u8::try_from(signature.len()).unwrap()]);
    fields.extend(signature.bytes());
    fields.push(0);
    // Little endian, an answer that wants none, the first version.
    let mut all = vec![b'l', 2, 1, 1];
    all.extend(word(value.len()));
    all.extend(word(to + 1000));
    all.extend(word(fields.len()));
    all.extend(&fields);
    all.resize(all.len().next_multiple_of(8), 0);
    all.extend(value);
    stream.write_all(&all).unwrap();
}

/// Lets one in: greets it and gives it a name.
fn let_in(listener: &UnixListener) -> UnixStream {
    let (mut stream, _) = listener.accept().unwrap();
    greet(&mut stream);
    let (serial, text) = message(&mut stream);
    assert!(text.contains("Hello"), "{text}");
    answer(&mut stream, serial, "s", b"\x04\0\0\0:1.1\0");
    stream
}

/// Lets a try in, up to where it has asked for the adapters, and says so. It asks first, by a
/// connection of its own, whether anybody answers.
fn let_try_in(listener: &UnixListener, tell: &Sender<()>) -> (UnixStream, usize) {
    drop(let_in(listener));
    let mut stream = let_in(listener);
    let serial = loop {
        let (serial, text) = message(&mut stream);
        if text.contains("GetManagedObjects") {
            break serial;
        }
    };
    tell.send(()).unwrap();
    (stream, serial)
}

/// Two tries are let in, the third is greeted and gets no name. Then the first is told that
/// there are no adapters, and the second is hung up on.
fn serve(listener: &UnixListener, tell: &Sender<()>, go_on: &Receiver<()>) {
    let (mut first, asked) = let_try_in(listener, tell);
    let (second, _) = let_try_in(listener, tell);
    let (mut third, _) = listener.accept().unwrap();
    greet(&mut third);
    assert!(message(&mut third).1.contains("Hello"));
    tell.send(()).unwrap();
    go_on.recv().unwrap();
    answer(&mut first, asked, "a{oa{sa{sv}}}", &[0; 8]);
    second.shutdown(std::net::Shutdown::Both).unwrap();
    // Until the process ends.
    std::thread::park();
    drop(third);
}

#[test]
fn the_service_is_connected_where_the_devices_are_and_another_try_holds_nothing_up() {
    let name = "the_service_is_connected_where_the_devices_are_and_another_try_holds_nothing_up";
    let address = std::env::var(ADDRESS).unwrap_or_default();
    if let Some(socket) = address.strip_prefix("unix:path=")
        && socket.ends_with("of-the-test")
    {
        return try_it(socket);
    }
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("of-the-test");
    let mut tried = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(ADDRESS, format!("unix:path={}", socket.display()))
        .spawn()
        .unwrap();
    let begun = Instant::now();
    loop {
        if let Some(ended) = tried.try_wait().unwrap() {
            assert!(ended.success(), "{ended}");
            return;
        }
        if begun.elapsed() > 2 * LONG {
            tried.kill().unwrap();
            tried.wait().unwrap();
            panic!("it does not end");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn try_it(socket: &str) {
    let listener = UnixListener::bind(socket).unwrap();
    let (tell, told) = channel();
    let (go_on, goes_on) = channel();
    std::thread::spawn(move || serve(&listener, &tell, &goes_on));

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let home = runtime.handle().clone();
    let (stays, ended) = oneshot::channel::<()>();
    std::thread::spawn(move || runtime.block_on(ended));
    let open = || {
        let (opened, is_opened) = channel();
        let task = home.spawn(async move {
            let error = BleTransport::new().await.err();
            let _ = opened.send(error.map(|error| error.to_string()));
        });
        told.recv_timeout(LONG).unwrap();
        (is_opened, task)
    };
    let (first, _) = open();
    // The one that asks, and the connection's own: here, and there is no other runtime.
    assert_eq!(home.metrics().num_alive_tasks(), 2);
    let (_, second) = open();
    // As after a fault of the adapter, while a trainer is told things over another.
    let _third = open();

    let is_awake = |when: &str| {
        std::thread::sleep(Duration::from_millis(200));
        let (awake, is_awake) = channel();
        home.spawn(async move { awake.send(()) });
        let is_awake = is_awake.recv_timeout(Duration::from_secs(2));
        assert!(is_awake.is_ok(), "the devices' thread stands still {when}");
    };
    is_awake("while a service is silent");
    go_on.send(()).unwrap();
    let answered = first.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(answered.unwrap().contains("no Bluetooth adapter"));
    // Letting go of a connection that has ended takes a lock of libdbus.
    second.abort();
    is_awake("when a connection is let go of meanwhile");
    drop(stays);
    // The silent one is still waited for, and has nothing to lose.
    std::process::exit(0);
}
