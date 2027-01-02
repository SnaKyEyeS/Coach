//! The installer against a server that the test runs on this computer, with archives the test
//! builds. No real server, agent or folder of anybody's is touched.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/programs.rs"]
mod programs;

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use coach_chat::{
    AgentEntry, AgentFolders, Found, Install, InstallError, InstallErrorKind, InstallEvent,
    Installer,
};
use flate2::Compression;
use flate2::write::GzEncoder;
use programs::write_program;
use sha2::{Digest, Sha256};
use tar::EntryType;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

const PLATFORM: &str = "test-any";
const VERSION: &str = "1.2.0";
const PROGRAM: &str = "#!/bin/sh\necho 1.2.0\n";

// The server.

enum Reply {
    /// All of it, with its length.
    Whole(Vec<u8>),
    Redirect(String),
    Status(u16),
    /// All of it, without saying how much that is.
    Unmeasured(Vec<u8>),
    /// A byte every 20 ms, for ever as far as a test waits.
    Trickling(Vec<u8>),
    /// Says it has all of it, sends half and closes.
    CutShort(Vec<u8>),
    /// In pieces, closing before the last one.
    ChunksCut(Vec<u8>),
    /// Half, then nothing until the gate opens, then the rest.
    Halting(Vec<u8>, Arc<AtomicBool>),
}

struct Server {
    address: String,
    /// The head of every request, in lower case.
    asked: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn new(reply: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (reply, log) = (Arc::new(reply), asked.clone());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (reply, log) = (reply.clone(), log.clone());
                thread::spawn(move || serve(stream.unwrap(), &*reply, &log));
            }
        });
        Self { address, asked }
    }

    fn serving(bytes: Vec<u8>) -> Self {
        Self::new(move |_| Reply::Whole(bytes.clone()))
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

fn serve(mut stream: TcpStream, reply: &dyn Fn(&str) -> Reply, log: &Mutex<Vec<String>>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut head = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        head.push_str(&line.to_lowercase());
    }
    let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
    log.lock().unwrap().push(head);
    let ok = |length: usize| {
        format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n")
    };
    // The client may have gone: that is its affair.
    let _ = (|| -> std::io::Result<()> {
        match reply(&path) {
            Reply::Whole(bytes) => {
                stream.write_all(ok(bytes.len()).as_bytes())?;
                stream.write_all(&bytes)?;
            }
            Reply::Redirect(to) => {
                let head = format!(
                    "HTTP/1.1 302 Found\r\nConnection: close\r\nLocation: {to}\r\nSet-Cookie: who=you\r\n\
                     Content-Length: 0\r\n\r\n"
                );
                stream.write_all(head.as_bytes())?;
            }
            Reply::Status(status) => {
                let head = format!(
                    "HTTP/1.1 {status} No\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                );
                stream.write_all(head.as_bytes())?;
            }
            Reply::Unmeasured(bytes) => {
                stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")?;
                stream.write_all(&bytes)?;
            }
            Reply::Trickling(bytes) => {
                stream.write_all(ok(bytes.len()).as_bytes())?;
                for byte in bytes.iter().take(1000) {
                    stream.write_all(&[*byte])?;
                    stream.flush()?;
                    thread::sleep(Duration::from_millis(20));
                }
            }
            Reply::CutShort(bytes) => {
                stream.write_all(ok(bytes.len()).as_bytes())?;
                stream.write_all(&bytes[..bytes.len() / 2])?;
            }
            Reply::ChunksCut(bytes) => {
                stream.write_all(
                    b"HTTP/1.1 200 OK\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n",
                )?;
                write!(stream, "{:x}\r\n", bytes.len())?;
                stream.write_all(&bytes)?;
                stream.write_all(b"\r\n")?;
            }
            Reply::Halting(bytes, gate) => {
                stream.write_all(ok(bytes.len()).as_bytes())?;
                let half = bytes.len() / 2;
                stream.write_all(&bytes[..half])?;
                stream.flush()?;
                let until = Instant::now() + Duration::from_secs(60);
                while !gate.load(Ordering::SeqCst) && Instant::now() < until {
                    thread::sleep(Duration::from_millis(10));
                }
                stream.write_all(&bytes[half..])?;
            }
        }
        Ok(())
    })();
}

// The archives.

/// An entry of an archive, as hostile as wished: the names are written as they are given.
enum Item<'a> {
    File(&'a str, &'a str),
    /// A file without the bit that lets it run.
    Plain(&'a str, &'a str),
    Directory(&'a str),
    Link(&'a str, &'a str),
    Hard(&'a str, &'a str),
    Device(&'a str),
    /// A file whose header says it holds this much.
    Claims(&'a str, u64),
}

fn tar_gz(items: &[Item<'_>]) -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for item in items {
        let (name, kind, mode, body, link, claimed) = match *item {
            Item::File(name, body) => (name, EntryType::Regular, 0o755, body, "", None),
            Item::Plain(name, body) => (name, EntryType::Regular, 0o644, body, "", None),
            Item::Directory(name) => (name, EntryType::Directory, 0o755, "", "", None),
            Item::Link(name, to) => (name, EntryType::Symlink, 0o777, "", to, None),
            Item::Hard(name, to) => (name, EntryType::Link, 0o755, "", to, None),
            Item::Device(name) => (name, EntryType::Char, 0o644, "", "", None),
            Item::Claims(name, size) => (name, EntryType::Regular, 0o755, "x", "", Some(size)),
        };
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_mode(mode);
        header.set_size(claimed.unwrap_or(body.len() as u64));
        let old = header.as_old_mut();
        old.name[..name.len()].copy_from_slice(name.as_bytes());
        old.linkname[..link.len()].copy_from_slice(link.as_bytes());
        header.set_cksum();
        builder.append(&header, body.as_bytes()).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

fn zip_of(items: &[Item<'_>]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = |mode| SimpleFileOptions::default().unix_permissions(mode);
    for item in items {
        match *item {
            Item::File(name, body) | Item::Plain(name, body) => {
                let mode = match item {
                    Item::File(..) => 0o755,
                    _ => 0o644,
                };
                writer.start_file(name, options(mode)).unwrap();
                writer.write_all(body.as_bytes()).unwrap();
            }
            Item::Directory(name) => writer.add_directory(name, options(0o755)).unwrap(),
            Item::Link(name, to) => writer.add_symlink(name, to, options(0o777)).unwrap(),
            _ => panic!("a zip has no such entry"),
        }
    }
    writer.finish().unwrap().into_inner()
}

/// The release the good tests install: the program, another file and links that stay inside.
fn release() -> Vec<u8> {
    tar_gz(&[
        Item::File("agent", PROGRAM),
        Item::Directory("lib/"),
        Item::Plain("lib/data", "data"),
        Item::Link("lib/agent", "../agent"),
        Item::Hard("again", "agent"),
    ])
}

// The installer and what it is asked to install.

struct Place {
    _temporary: TempDir,
    root: PathBuf,
    installer: Installer,
}

fn place() -> Place {
    let temporary = TempDir::new().unwrap();
    let root = temporary.path().canonicalize().unwrap();
    let installer = Installer::new(root.join("coach"))
        .searching(vec![root.join("bin")])
        .on_platform(PLATFORM)
        .with_room(1 << 30)
        .with_limits(Duration::from_secs(20), Duration::from_secs(20))
        .trusting_this_computer();
    Place {
        _temporary: temporary,
        root,
        installer,
    }
}

impl Place {
    fn home(&self) -> PathBuf {
        self.root.join("coach/agents/agent")
    }

    /// What is in the agent's folder, but for the lock and the folders it works with.
    fn left(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.home())
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                    .filter(|name| !["lock", "settings", "work"].contains(&name.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// An installed version, or what looks like one.
    fn put(&self, folder: &str, program: &str) {
        let folder = self.home().join(folder);
        fs::create_dir_all(&folder).unwrap();
        write_program(&folder.join("agent"), program);
    }
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut all, byte| {
            write!(all, "{byte:02x}").unwrap();
            all
        })
}

/// An entry whose release is `bytes` at `address`.
fn entry_at(address: &str, bytes: &[u8]) -> AgentEntry {
    entry_with(
        address,
        Some(&hex(bytes)),
        bytes.len() as u64 + 100,
        1 << 20,
    )
}

fn entry_with(address: &str, hash: Option<&str>, download: u64, unpacked: u64) -> AgentEntry {
    let hash = hash.map_or(String::new(), |hash| format!(r#", "sha256": "{hash}""#));
    AgentEntry::from_json(&format!(
        r#"{{"id": "agent", "name": "Agent", "version": "{VERSION}",
            "distribution": {{"binary": {{"{PLATFORM}":
                {{"archive": "{address}", "cmd": "./agent"{hash}}}}}}},
            "x-coach": {{"programs": ["agent"], "data_note": "note",
                "install_link": "https://example.invalid/agent",
                "sizes": {{"{PLATFORM}": {{"download": {download}, "measured_unpacked": {unpacked}}}}}}}}}"#
    ))
    .unwrap()
}

fn entry(server: &Server, bytes: &[u8]) -> AgentEntry {
    entry_at(&format!("{}/agent.tar.gz", server.address), bytes)
}

/// The next event, with a limit on the wait.
fn next(install: &mut Install) -> InstallEvent {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        match install.events.try_recv() {
            Ok(event) => return event,
            Err(_) if Instant::now() < until => thread::sleep(Duration::from_millis(5)),
            Err(error) => panic!("no event: {error}"),
        }
    }
}

fn all(mut install: Install) -> Vec<InstallEvent> {
    let mut events = Vec::new();
    loop {
        events.push(next(&mut install));
        if let Some(InstallEvent::Done { .. } | InstallEvent::Failed(_) | InstallEvent::Cancelled) =
            events.last()
        {
            return events;
        }
    }
}

fn failure(events: &[InstallEvent]) -> &InstallError {
    match events.last() {
        Some(InstallEvent::Failed(error)) => error,
        other => panic!("no failure: {other:?}"),
    }
}

/// Installs, expects this failure, and that nothing of it stays.
#[track_caller]
fn fails(place: &Place, entry: &AgentEntry, kind: InstallErrorKind) -> InstallError {
    let events = all(place.installer.install(entry));
    let error = failure(&events).clone();
    assert_eq!(error.kind, kind, "{}", error.message);
    assert_eq!(error.link, "https://example.invalid/agent");
    assert_eq!(place.left(), Vec::<String>::new());
    error
}

fn done(place: &Place, entry: &AgentEntry) -> Vec<InstallEvent> {
    let events = all(place.installer.install(entry));
    assert_eq!(
        events.last(),
        Some(&InstallEvent::Done {
            program: place.home().join(VERSION).join("agent"),
            version: VERSION.to_owned(),
        })
    );
    events
}

// The good path.

#[test]
fn a_release_is_downloaded_checked_unpacked_and_found() {
    let bytes = release();
    let server = Server::serving(bytes.clone());
    let place = place();
    let entry = entry(&server, &bytes);
    assert_eq!(place.installer.find(&entry), Found::Missing);
    let events = done(&place, &entry);

    let length = bytes.len() as u64;
    assert_eq!(
        events[0],
        InstallEvent::Downloading {
            done: 0,
            total: length
        }
    );
    assert_eq!(
        events[events.len() - 3],
        InstallEvent::Downloading {
            done: length,
            total: length
        }
    );
    assert_eq!(events[events.len() - 2], InstallEvent::Checking);
    assert_eq!(place.left(), [VERSION]);
    let installed = place.home().join(VERSION);
    assert_eq!(
        fs::read(installed.join("lib/agent")).unwrap(),
        PROGRAM.as_bytes()
    );
    assert_eq!(
        fs::read(installed.join("again")).unwrap(),
        PROGRAM.as_bytes()
    );
    let mode = |name: &str| {
        fs::metadata(installed.join(name))
            .unwrap()
            .permissions()
            .mode()
    };
    assert_eq!(mode("agent") & 0o111, 0o111);
    assert_eq!(mode("lib/data") & 0o111, 0);
    assert_eq!(
        place.installer.find(&entry),
        Found::Installed {
            program: installed.join("agent"),
            version: VERSION.to_owned()
        }
    );

    // Nothing that says who asks.
    let asked = server.asked();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("user-agent: coach/"), "{}", asked[0]);
    for header in ["cookie", "authorization", "referer", "from:"] {
        assert!(!asked[0].contains(header), "{}", asked[0]);
    }

    // What is there and runs is not fetched again.
    assert_eq!(done(&place, &entry).len(), 1);
    assert_eq!(server.asked().len(), 1);
}

#[test]
fn a_zip_is_unpacked_like_a_tar() {
    let bytes = zip_of(&[
        Item::File("agent", PROGRAM),
        Item::Directory("lib"),
        Item::Plain("lib/data", "data"),
        Item::Link("lib/agent", "../agent"),
    ]);
    let server = Server::serving(bytes.clone());
    let place = place();
    let entry = entry_at(&format!("{}/agent.zip", server.address), &bytes);
    done(&place, &entry);
    let installed = place.home().join(VERSION);
    assert_eq!(
        fs::read(installed.join("lib/agent")).unwrap(),
        PROGRAM.as_bytes()
    );
    let mode = |name: &str| {
        fs::metadata(installed.join(name))
            .unwrap()
            .permissions()
            .mode()
    };
    assert_eq!(mode("agent") & 0o111, 0o111);
    assert_eq!(mode("lib/data") & 0o111, 0);
}

#[test]
fn a_redirect_is_followed_and_nothing_is_taken_along() {
    let bytes = release();
    let served = bytes.clone();
    let server = Server::new(move |path| match path {
        "/agent.tar.gz" => Reply::Redirect("/there".to_owned()),
        _ => Reply::Whole(served.clone()),
    });
    let place = place();
    done(&place, &entry(&server, &bytes));
    let asked = server.asked();
    assert_eq!(asked.len(), 2);
    assert!(asked[1].starts_with("get /there "), "{}", asked[1]);
    assert!(!asked[1].contains("cookie"), "{}", asked[1]);
}

// What does not come through, or is not the file.

#[test]
fn another_file_than_the_known_one_is_not_installed() {
    let server = Server::serving(release());
    let place = place();
    let address = format!("{}/agent.tar.gz", server.address);
    let wrong = entry_with(&address, Some(&hex(b"another")), 1 << 20, 1 << 20);
    let error = fails(&place, &wrong, InstallErrorKind::Damaged);
    assert!(error.message.contains("not the file"), "{}", error.message);
}

#[test]
fn a_file_that_was_cut_is_not_installed() {
    let bytes = release();
    let server = Server::serving(bytes[..bytes.len() - 20].to_vec());
    let place = place();
    fails(&place, &entry(&server, &bytes), InstallErrorKind::Damaged);
}

#[test]
fn a_file_far_larger_than_known_is_not_taken() {
    let bytes = release();
    let server = Server::serving(bytes.clone());
    let place = place();
    let address = format!("{}/agent.tar.gz", server.address);
    let small = entry_with(&address, Some(&hex(&bytes)), 10, 1 << 20);
    fails(&place, &small, InstallErrorKind::Damaged);

    // Nor where the server says no length.
    let served = bytes.clone();
    let server = Server::new(move |_| Reply::Unmeasured(served.clone()));
    let address = format!("{}/agent.tar.gz", server.address);
    let small = entry_with(&address, Some(&hex(&bytes)), 10, 1 << 20);
    fails(&place, &small, InstallErrorKind::Damaged);
}

#[test]
fn a_server_that_closes_in_the_middle() {
    let bytes = release();
    for chunks in [false, true] {
        let served = bytes.clone();
        let server = Server::new(move |_| match chunks {
            false => Reply::CutShort(served.clone()),
            true => Reply::ChunksCut(served.clone()),
        });
        let place = place();
        fails(&place, &entry(&server, &bytes), InstallErrorKind::Download);
    }
}

#[test]
fn a_server_that_says_no() {
    let server = Server::new(|_| Reply::Status(404));
    let place = place();
    fails(&place, &entry(&server, b"x"), InstallErrorKind::Download);
}

#[test]
fn redirects_have_an_end() {
    let server = Server::new(|_| Reply::Redirect("/again".to_owned()));
    let place = place();
    fails(&place, &entry(&server, b"x"), InstallErrorKind::Download);
    assert_eq!(server.asked().len(), 6);
}

#[test]
fn a_server_that_falls_silent() {
    let bytes = release();
    let served = bytes.clone();
    let server =
        Server::new(move |_| Reply::Halting(served.clone(), Arc::new(AtomicBool::new(false))));
    let mut place = place();
    place.installer = place
        .installer
        .with_limits(Duration::from_millis(300), Duration::from_secs(20));
    fails(&place, &entry(&server, &bytes), InstallErrorKind::Stalled);
}

#[test]
fn a_download_that_only_trickles_is_given_up() {
    let bytes = release();
    let served = bytes.clone();
    let server = Server::new(move |_| Reply::Trickling(served.clone()));
    let mut place = place();
    place.installer = place
        .installer
        .with_limits(Duration::from_secs(1), Duration::from_secs(20));
    let began = Instant::now();
    let error = fails(&place, &entry(&server, &bytes), InstallErrorKind::Stalled);
    assert!(error.message.starts_with("The download stopped;"));
    assert!(began.elapsed() < Duration::from_secs(10));
}

// Only https.

#[test]
fn a_redirect_to_an_unencrypted_server_is_refused() {
    let server = Server::new(|_| Reply::Redirect("http://example.invalid/agent".to_owned()));
    let place = place();
    fails(&place, &entry(&server, b"x"), InstallErrorKind::Insecure);
}

#[test]
fn an_unencrypted_address_is_not_asked() {
    let server = Server::serving(release());
    let place = place();
    let strict = Installer::new(place.root.join("coach"))
        .searching(Vec::new())
        .on_platform(PLATFORM)
        .with_room(1 << 30);
    let events = all(strict.install(&entry(&server, &release())));
    assert_eq!(failure(&events).kind, InstallErrorKind::Insecure);
    assert_eq!(server.asked().len(), 0);
}

// The disk, the rider and the other installation.

#[test]
fn a_disk_without_room_is_seen_before_anything_is_asked() {
    let server = Server::serving(release());
    let mut place = place();
    place.installer = place.installer.with_room(900_000_000);
    let address = format!("{}/agent.tar.gz", server.address);
    let large = entry_with(&address, Some(&hex(b"x")), 244_000_000, 491_000_000);
    let error = fails(&place, &large, InstallErrorKind::NoSpace);
    assert!(
        error.message.ends_with("needs 919 MB."),
        "{}",
        error.message
    );
    assert_eq!(server.asked().len(), 0);
}

#[test]
fn an_installation_that_is_given_up_leaves_nothing() {
    let bytes = release();
    let served = bytes.clone();
    let gate = Arc::new(AtomicBool::new(false));
    let held = gate.clone();
    let server = Server::new(move |_| Reply::Halting(served.clone(), held.clone()));
    let place = place();
    let mut install = place.installer.install(&entry(&server, &bytes));
    while !matches!(next(&mut install), InstallEvent::Downloading { done, .. } if done > 0) {}
    assert_eq!(place.left(), [format!("{VERSION}.part")]);
    let cancelled = Instant::now();
    install.cancel.cancel();
    assert_eq!(all(install).last(), Some(&InstallEvent::Cancelled));
    // Without waiting for the server.
    assert!(cancelled.elapsed() < Duration::from_secs(10));
    assert_eq!(place.left(), Vec::<String>::new());
    gate.store(true, Ordering::SeqCst);
}

#[test]
fn a_program_that_takes_long_can_be_given_up() {
    let bytes = tar_gz(&[Item::File("agent", "#!/bin/sh\nsleep 100\n")]);
    let server = Server::serving(bytes.clone());
    let place = place();
    let mut install = place.installer.install(&entry(&server, &bytes));
    while next(&mut install) != InstallEvent::Checking {}
    let unpacked = place.home().join(format!("{VERSION}.unpacking"));
    let until = Instant::now() + Duration::from_secs(60);
    while !unpacked.join("agent").is_file() {
        assert!(Instant::now() < until, "it was not unpacked");
        thread::sleep(Duration::from_millis(5));
    }
    thread::sleep(Duration::from_millis(100));
    let cancelled = Instant::now();
    install.cancel.cancel();
    assert_eq!(all(install).last(), Some(&InstallEvent::Cancelled));
    // Without waiting for the program's time limit.
    assert!(cancelled.elapsed() < Duration::from_secs(10));
    assert_eq!(place.left(), Vec::<String>::new());
}

#[test]
fn a_second_installation_of_the_same_agent_is_refused() {
    let bytes = release();
    let served = bytes.clone();
    let gate = Arc::new(AtomicBool::new(false));
    let held = gate.clone();
    let server = Server::new(move |_| Reply::Halting(served.clone(), held.clone()));
    let place = place();
    let entry = entry(&server, &bytes);
    let mut first = place.installer.install(&entry);
    while !matches!(next(&mut first), InstallEvent::Downloading { done, .. } if done > 0) {}

    let events = all(place.installer.clone().install(&entry));
    assert_eq!(failure(&events).kind, InstallErrorKind::Busy);
    // Nor does tidying take what the first is writing.
    place.installer.tidy();
    assert_eq!(place.left(), [format!("{VERSION}.part")]);

    gate.store(true, Ordering::SeqCst);
    assert!(matches!(all(first).last(), Some(InstallEvent::Done { .. })));
    assert_eq!(server.asked().len(), 1);
}

// A host that is killed.

const KILLED: &str = "COACH_TEST_KILLED_HOST";

/// The host of the test below, in a process of its own: it installs until it is killed. In
/// an ordinary run of the tests it does nothing.
#[test]
fn a_host_that_installs_until_it_is_killed() {
    let Ok(given) = std::env::var(KILLED) else {
        return;
    };
    let mut given = given.split('\n');
    let mut next = || given.next().unwrap();
    let (root, address, hash) = (PathBuf::from(next()), next(), next());
    let installer = Installer::new(root.join("coach"))
        .searching(Vec::new())
        .on_platform(PLATFORM)
        .with_room(1 << 30)
        .trusting_this_computer();
    let install = installer.install(&entry_with(address, Some(hash), 100 << 20, 100 << 20));
    thread::sleep(Duration::from_secs(60));
    drop(install);
}

#[test]
fn a_host_killed_in_the_middle_leaves_nothing_that_is_taken_for_an_install() {
    let large = "x".repeat(64 << 20);
    // The program says which process it is and then says nothing.
    let temporary = TempDir::new().unwrap();
    let pid = temporary.path().join("pid");
    let hanging = format!("#!/bin/sh\necho $$ > {}\nexec sleep 100\n", pid.display());
    let small = tar_gz(&[Item::File("agent", &hanging)]);
    let big = tar_gz(&[Item::File("large", &large), Item::File("agent", &hanging)]);
    for stage in ["downloading", "unpacking", "trying the program"] {
        let _ = fs::remove_file(&pid);
        let bytes = if stage == "unpacking" { &big } else { &small };
        let served = bytes.clone();
        let server = Server::new(move |_| match stage {
            "downloading" => Reply::Halting(served.clone(), Arc::new(AtomicBool::new(false))),
            _ => Reply::Whole(served.clone()),
        });
        let place = place();
        let address = format!("{}/agent.tar.gz", server.address);
        let given = format!("{}\n{address}\n{}", place.root.display(), hex(bytes));
        let mut host = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_host_that_installs_until_it_is_killed"])
            .env(KILLED, given)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let home = place.home();
        let reached = || match stage {
            "downloading" => {
                fs::metadata(home.join(format!("{VERSION}.part"))).is_ok_and(|part| part.len() > 0)
            }
            "unpacking" => home.join(format!("{VERSION}.unpacking/large")).is_file(),
            _ => fs::read_to_string(&pid).is_ok_and(|pid| pid.ends_with('\n')),
        };
        let until = Instant::now() + Duration::from_secs(60);
        while !reached() {
            assert!(Instant::now() < until, "{stage} was not reached");
            thread::sleep(Duration::from_millis(1));
        }
        host.kill().unwrap();
        host.wait().unwrap();
        // A program that was being tried outlives its host; a real one ends by itself.
        if let Ok(pid) = fs::read_to_string(&pid) {
            let _ = std::process::Command::new("kill").arg(pid.trim()).status();
        }

        let entry = entry_with(&address, Some(&hex(bytes)), 100 << 20, 100 << 20);
        assert_eq!(place.installer.find(&entry), Found::Missing, "{stage}");
        assert!(!place.left().is_empty(), "{stage} left nothing to tidy");
        place.installer.tidy();
        assert_eq!(place.left(), Vec::<String>::new(), "{stage}");
        assert_eq!(place.installer.find(&entry), Found::Missing, "{stage}");
    }
}

// Hostile archives.

/// Each must be refused with nothing left, and nothing made beside the agent's folder.
fn refused(bytes: Vec<u8>, name: &str) {
    let server = Server::serving(bytes.clone());
    let place = place();
    let entry = entry_at(&format!("{}/{name}", server.address), &bytes);
    fails(&place, &entry, InstallErrorKind::Unsafe);
    let beside: Vec<_> = fs::read_dir(&place.root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(beside, ["coach"]);
    assert_eq!(
        fs::read_dir(place.root.join("coach/agents"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn a_tar_that_reaches_outside_is_refused() {
    let agent = || Item::File("agent", PROGRAM);
    let outside = TempDir::new().unwrap();
    let victim = outside.path().join("victim");
    fs::write(&victim, "mine").unwrap();
    let victim = victim.to_str().unwrap().to_owned();
    let cases: Vec<(&str, Vec<Item<'_>>)> = vec![
        ("..", vec![Item::File("../../escaped", "x")]),
        ("deep ..", vec![Item::File("lib/../../../../escaped", "x")]),
        ("absolute", vec![Item::File(&victim, "x")]),
        ("link to absolute", vec![Item::Link("out", &victim)]),
        ("link with ..", vec![Item::Link("out", "../../..")]),
        (
            "link through a link",
            vec![Item::Link("here", "."), Item::Link("up", "here/..")],
        ),
        ("link to nothing", vec![Item::Link("out", "nowhere")]),
        (
            "file under a link",
            vec![
                Item::Directory("lib"),
                Item::Link("also", "lib"),
                Item::File("also/file", "x"),
            ],
        ),
        (
            "link under a link",
            vec![Item::Link("here", "."), Item::Link("here/more", "agent")],
        ),
        ("hard link to absolute", vec![Item::Hard("out", &victim)]),
        ("hard link with ..", vec![Item::Hard("out", "../lock")]),
        (
            "hard link to a link",
            vec![Item::Link("here", "agent"), Item::Hard("out", "here")],
        ),
        (
            "a file twice",
            vec![Item::File("twice", "a"), Item::File("twice", "b")],
        ),
        (
            "a file and a directory",
            vec![Item::File("both", "a"), Item::Directory("both")],
        ),
        ("under a file", vec![Item::File("agent/under", "a")]),
        ("a device", vec![Item::Device("device")]),
        ("a huge claim", vec![Item::Claims("large", 1 << 40)]),
    ];
    for (what, mut items) in cases {
        println!("{what}");
        items.insert(0, agent());
        refused(tar_gz(&items), "agent.tar.gz");
    }
    assert_eq!(fs::read_to_string(victim).unwrap(), "mine");
}

/// Such a link would hold where it is unpacked, and lead nowhere once that is renamed.
#[test]
fn a_link_that_names_the_folder_it_is_unpacked_in_is_refused() {
    let absolute = |place: &Place| {
        let folder = place.home().join(format!("{VERSION}.unpacking"));
        folder.join("agent").to_str().unwrap().to_owned()
    };
    let by_name = |_: &Place| format!("../{VERSION}.unpacking/agent");
    let through = |_: &Place| format!("here/../{VERSION}.unpacking/agent");
    let targets: [&dyn Fn(&Place) -> String; 3] = [&absolute, &by_name, &through];
    for target in targets {
        let place = place();
        let target = target(&place);
        let bytes = tar_gz(&[
            Item::File("agent", PROGRAM),
            Item::Link("here", "."),
            Item::Link("out", &target),
        ]);
        let server = Server::serving(bytes.clone());
        fails(&place, &entry(&server, &bytes), InstallErrorKind::Unsafe);
    }
}

#[test]
fn an_archive_that_holds_more_than_known_is_refused() {
    let large = "x".repeat(3 << 20);
    let items = [Item::File("agent", PROGRAM), Item::Plain("large", &large)];
    refused(tar_gz(&items), "agent.tar.gz");
    refused(zip_of(&items), "agent.zip");
}

#[test]
fn what_is_no_archive_is_refused() {
    refused(b"not an archive at all".to_vec(), "agent.tar.gz");
    refused(b"not an archive at all".to_vec(), "agent.zip");
}

#[test]
fn a_zip_that_reaches_outside_is_refused() {
    let agent = || Item::File("agent", PROGRAM);
    refused(
        zip_of(&[agent(), Item::File("../../escaped", "x")]),
        "agent.zip",
    );
    refused(zip_of(&[agent(), Item::File("/escaped", "x")]), "agent.zip");
    refused(zip_of(&[agent(), Item::Link("out", "/etc")]), "agent.zip");
    refused(zip_of(&[agent(), Item::Link("out", "../..")]), "agent.zip");

    // The writer refuses a name twice, so the second name is changed afterwards.
    let mut twice = zip_of(&[
        agent(),
        Item::File("twice_a", "a"),
        Item::File("twice_b", "b"),
    ]);
    while let Some(at) = twice.windows(7).position(|window| window == b"twice_b") {
        twice[at + 6] = b'a';
    }
    refused(twice, "agent.zip");
}

// A program that does not run.

#[test]
fn what_does_not_run_is_removed() {
    for items in [
        [Item::File("agent", "#!/bin/sh\nexit 1\n")],
        [Item::File("agent", "#!/no/such/loader\n")],
        [Item::Plain("agent", PROGRAM)],
        [Item::File("another", PROGRAM)],
        [Item::File("agent", "#!/bin/sh\nsleep 100\n")],
    ] {
        let bytes = tar_gz(&items);
        let server = Server::serving(bytes.clone());
        let mut place = place();
        place.installer = place
            .installer
            .with_limits(Duration::from_secs(20), Duration::from_secs(2));
        let error = fails(
            &place,
            &entry(&server, &bytes),
            InstallErrorKind::DoesNotRun,
        );
        assert_eq!(error.message, "Agent does not run on this computer.");
    }
}

/// An entry whose program leads to a second one by `--cli`, as Claude's adapter does to Claude
/// Code.
fn entry_of_two(server: &Server, bytes: &[u8]) -> AgentEntry {
    let address = format!("{}/agent.tar.gz", server.address);
    AgentEntry::from_json(&format!(
        r#"{{"id": "agent", "name": "Agent", "version": "{VERSION}",
            "distribution": {{"binary": {{"{PLATFORM}":
                {{"archive": "{address}", "cmd": "./agent", "sha256": "{}"}}}}}},
            "x-coach": {{"programs": ["agent"], "data_note": "note",
                "install_link": "https://example.invalid/agent",
                "sign_in": {{"leading": ["--cli"]}},
                "sizes": {{"{PLATFORM}": {{"download": {}, "measured_unpacked": 1048576}}}}}}}}"#,
        hex(bytes),
        bytes.len() + 100,
    ))
    .unwrap()
}

#[test]
fn both_programs_are_to_run_for_it_to_be_installed() {
    let bytes = tar_gz(&[Item::File(
        "agent",
        "#!/bin/sh\n[ \"$1\" = --cli ] && exit 1\necho 1.2.0\n",
    )]);
    let server = Server::serving(bytes.clone());
    let place = place();
    let entry = entry_of_two(&server, &bytes);
    fails(&place, &entry, InstallErrorKind::DoesNotRun);
    assert_eq!(place.installer.find(&entry), Found::Missing);
}

#[test]
fn a_copy_whose_second_program_fails_is_broken_and_installed_anew() {
    let bytes = tar_gz(&[Item::File("agent", PROGRAM)]);
    let server = Server::serving(bytes.clone());
    let place = place();
    let entry = entry_of_two(&server, &bytes);
    // The first answers its version, the second is gone; an empty file says none.
    for copy in ["#!/bin/sh\n[ \"$1\" = --cli ] && exit 1\necho 1.2.0\n", ""] {
        place.put(VERSION, copy);
        let found = place.installer.find(&entry);
        assert!(matches!(found, Found::Broken { .. }), "{copy:?}: {found:?}");
        done(&place, &entry);
        let found = place.installer.find(&entry);
        assert!(matches!(found, Found::Installed { .. }), "{found:?}");
    }
}

// What was there before.

#[test]
fn what_a_stopped_host_left_is_removed_at_the_next_start() {
    let place = place();
    let leave = || {
        place.put("1.2.0.unpacking", PROGRAM);
        fs::write(place.home().join("1.2.0.part"), "half").unwrap();
        fs::write(place.home().join("1.1.0.part"), "half").unwrap();
    };
    leave();
    // Neither is taken for an installation.
    let bytes = release();
    let server = Server::serving(bytes.clone());
    let entry = entry(&server, &bytes);
    assert_eq!(place.installer.find(&entry), Found::Missing);
    place.installer.tidy();
    assert_eq!(place.left(), Vec::<String>::new());

    // And an installation starts from nothing.
    leave();
    done(&place, &entry);
    assert_eq!(place.left(), [VERSION]);
}

#[test]
fn an_older_version_stays_until_the_new_one_stands() {
    let place = place();
    place.put("1.9.0", PROGRAM);
    place.put("1.10.0", PROGRAM);
    // Another's folder beside the versions.
    fs::create_dir_all(place.home().join("workspace")).unwrap();
    let broken = tar_gz(&[Item::File("agent", "#!/bin/sh\nexit 1\n")]);
    let server = Server::serving(broken.clone());
    let entry_broken = entry(&server, &broken);
    assert_eq!(
        place.installer.find(&entry_broken),
        Found::Installed {
            program: place.home().join("1.10.0/agent"),
            version: "1.10.0".to_owned()
        }
    );
    let events = all(place.installer.install(&entry_broken));
    assert_eq!(failure(&events).kind, InstallErrorKind::DoesNotRun);
    assert_eq!(place.left(), ["1.10.0", "1.9.0", "workspace"]);

    let bytes = release();
    let server = Server::serving(bytes.clone());
    done(&place, &entry(&server, &bytes));
    assert_eq!(place.left(), [VERSION, "workspace"]);
}

#[test]
fn the_pinned_version_goes_before_a_newer_one() {
    let place = place();
    place.put(VERSION, PROGRAM);
    place.put("9.0.0", PROGRAM);
    let entry = entry_at("https://example.invalid/agent.tar.gz", b"x");
    assert!(matches!(
        place.installer.find(&entry),
        Found::Installed { version, .. } if version == VERSION
    ));
}

#[test]
fn an_installed_version_that_no_longer_runs_is_installed_anew() {
    let place = place();
    place.put(VERSION, "#!/bin/sh\nexit 1\n");
    let bytes = release();
    let server = Server::serving(bytes.clone());
    done(&place, &entry(&server, &bytes));
    assert_eq!(server.asked().len(), 1);
}

#[test]
fn the_app_s_own_copy_goes_before_a_program_of_the_rider_s() {
    let place = place();
    let own = place.root.join("bin/agent");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    write_program(&own, "#!/bin/sh\necho '7.0.1 (Agent)'\n");
    let entry = entry_at("https://example.invalid/agent.tar.gz", b"x");
    let riders = Found::OnPath {
        program: own.clone(),
        version: Some("7.0.1".to_owned()),
    };
    // Found where the app's own is not installed.
    assert_eq!(place.installer.find(&entry), riders);
    // One that does not run is passed over.
    write_program(&own, "#!/bin/sh\nexit 1\n");
    assert_eq!(place.installer.find(&entry), Found::Missing);
    write_program(&own, "#!/bin/sh\necho '7.0.1 (Agent)'\n");
    place.put(VERSION, PROGRAM);
    let found = place.installer.find(&entry);
    assert!(matches!(found, Found::Installed { .. }), "{found:?}");
    // One of its own that does not run is said to be broken, and no other takes its place.
    place.put(VERSION, "#!/bin/sh\nexit 1\n");
    let found = place.installer.find(&entry);
    assert!(matches!(found, Found::Broken { .. }), "{found:?}");
}

#[test]
fn without_a_hash_there_is_only_the_link() {
    let server = Server::serving(release());
    let place = place();
    let address = format!("{}/agent.tar.gz", server.address);
    for hash in [None, Some("2822464c")] {
        let entry = entry_with(&address, hash, 1000, 1000);
        assert!(!place.installer.offers(&entry));
        fails(&place, &entry, InstallErrorKind::NotOffered);
    }
    assert_eq!(server.asked().len(), 0);
    let whole = entry_at(&address, b"x");
    assert!(place.installer.offers(&whole));
    assert!(!place.installer.clone().on_platform("other").offers(&whole));
}

/// Whether the built-in Claude is installed on this platform, rather than only linked to.
#[track_caller]
fn offered(platform: &str) -> bool {
    let agents = coach_chat::builtin_agents().unwrap();
    place().installer.on_platform(platform).offers(&agents[0])
}

#[test]
fn claude_is_installed_on_linux_x86_64() {
    assert!(offered("linux-x86_64"));
}

#[test]
fn claude_is_installed_on_linux_aarch64() {
    assert!(offered("linux-aarch64"));
}

#[test]
fn claude_is_installed_on_darwin_aarch64() {
    assert!(offered("darwin-aarch64"));
}

#[test]
fn claude_is_installed_on_darwin_x86_64() {
    assert!(offered("darwin-x86_64"));
}

#[test]
fn claude_is_only_linked_to_on_a_platform_it_has_no_release_for() {
    assert!(!offered("windows-x86_64"));
}

/// The size a zip says an entry has, in its own header and in the directory at its end.
#[test]
fn a_zip_that_claims_a_huge_size_is_refused() {
    let mut bytes = zip_of(&[Item::File("agent", PROGRAM), Item::File("large", "x")]);
    let claim = 0xF000_0000_u32.to_le_bytes();
    for (signature, offset) in [(b"PK\x03\x04", 22), (b"PK\x01\x02", 24)] {
        let at = bytes
            .windows(4)
            .rposition(|window| window == signature)
            .unwrap();
        bytes[at + offset..at + offset + 4].copy_from_slice(&claim);
    }
    refused(bytes, "agent.zip");
}

#[test]
fn a_program_of_the_rider_s_that_does_not_run_does_not_hide_the_app_s_copy() {
    let place = place();
    let entry = entry_at("http://127.0.0.1:1/agent.tar.gz", b"");
    fs::create_dir_all(place.root.join("bin")).unwrap();
    write_program(&place.root.join("bin/agent"), "#!/bin/sh\nexit 1\n");
    assert_eq!(place.installer.find(&entry), Found::Missing);
    place.put(VERSION, PROGRAM);
    assert_eq!(
        place.installer.find(&entry),
        Found::Installed {
            program: place.home().join(VERSION).join("agent"),
            version: VERSION.to_owned()
        }
    );
}

/// A program that says which group it is and never ends.
fn hangs(at: &Path, says: &Path) {
    write_program(
        at,
        &format!("#!/bin/sh\necho $$ > '{}'\nsleep 600\n", says.display()),
    );
}

#[test]
fn stopping_the_installer_ends_a_program_that_is_being_asked() {
    let place = place();
    let entry = entry_at("http://127.0.0.1:1/agent.tar.gz", b"");
    fs::create_dir_all(place.root.join("bin")).unwrap();
    let says = place.root.join("pid");
    hangs(&place.root.join("bin/agent"), &says);
    let installer = place.installer.clone();
    let asked = entry.clone();
    let looking = thread::spawn(move || installer.find(&asked));
    let until = Instant::now() + Duration::from_secs(30);
    while !fs::read_to_string(&says).is_ok_and(|text| text.ends_with('\n')) {
        assert!(Instant::now() < until, "it never began");
        thread::sleep(Duration::from_millis(10));
    }
    let group: i32 = fs::read_to_string(&says).unwrap().trim().parse().unwrap();
    let group = rustix::process::Pid::from_raw(group).unwrap();
    let began = Instant::now();
    place.installer.stop();
    // Ended by the time `stop` returns, as the host may end right after: the program that was
    // asked leads the group and is collected by then.
    assert!(rustix::process::test_kill_process(group).is_err());
    // What it had started was killed with it, and is the system's to collect, in its own time.
    while rustix::process::test_kill_process_group(group).is_ok() {
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "the group is still there"
        );
        thread::yield_now();
    }
    assert!(began.elapsed() < Duration::from_secs(5));
    assert_eq!(looking.join().unwrap(), Found::Missing);
    // Nothing is begun any more.
    fs::remove_file(&says).unwrap();
    assert_eq!(place.installer.find(&entry), Found::Missing);
    assert!(!says.exists());
}

/// The agent's settings and sign-in stay whatever is installed, fails or is tidied; and a
/// program is asked its version in the folders it is run in.
#[test]
fn the_agent_s_folders_are_the_app_s_and_no_installation_touches_them() {
    use std::os::unix::fs::PermissionsExt as _;
    let place = place();
    let said = place.root.join("said");
    let program = format!(
        "#!/bin/sh\necho \"$FOLDER_OF_AGENT|$PWD\" >> '{}'\necho {VERSION}\n",
        said.display()
    );
    let entry = |server: &Server, bytes: &[u8]| {
        AgentEntry::from_json(&format!(
            r#"{{"id": "agent", "name": "Agent", "version": "{VERSION}",
                "distribution": {{"binary": {{"{PLATFORM}": {{
                    "archive": "{}/agent.tar.gz", "cmd": "./agent", "sha256": "{}"}}}}}},
                "x-coach": {{"programs": ["agent"], "data_note": "note",
                    "install_link": "https://example.invalid/agent",
                    "settings_variable": "FOLDER_OF_AGENT",
                    "sizes": {{"{PLATFORM}": {{"download": {}, "measured_unpacked": 1048576}}}}}}}}"#,
            server.address,
            hex(bytes),
            bytes.len() + 100,
        ))
        .unwrap()
    };
    let folders = AgentFolders::of(&place.root.join("coach"), "agent");
    assert_eq!(folders.settings, place.home().join("settings"));
    folders.prepare().unwrap();
    let kept = folders.settings.join("sign-in");
    fs::write(&kept, "his").unwrap();
    // Opened to others by whoever: closed again.
    fs::set_permissions(&folders.settings, fs::Permissions::from_mode(0o755)).unwrap();

    // One that an earlier version left, and one that the rider has himself.
    place.put("1.9.0", PROGRAM);
    let broken = tar_gz(&[Item::File("agent", "#!/bin/sh\nexit 1\n")]);
    let server = Server::serving(broken.clone());
    let events = all(place.installer.install(&entry(&server, &broken)));
    assert_eq!(failure(&events).kind, InstallErrorKind::DoesNotRun);
    place.installer.tidy();
    let bytes = tar_gz(&[Item::File("agent", &program)]);
    let server = Server::serving(bytes.clone());
    done(&place, &entry(&server, &bytes));
    place.installer.tidy();
    fs::create_dir_all(place.root.join("bin")).unwrap();
    write_program(&place.root.join("bin/agent"), &program);
    let found = place.installer.find(&entry(&server, &bytes));
    assert!(matches!(found, Found::Installed { .. }), "{found:?}");
    fs::remove_dir_all(place.home().join(VERSION)).unwrap();
    let found = place.installer.find(&entry(&server, &bytes));
    assert!(matches!(found, Found::OnPath { .. }), "{found:?}");

    assert_eq!(fs::read_to_string(&kept).unwrap(), "his");
    let mode = fs::metadata(&folders.settings)
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
    let expected = format!("{}|{}", folders.settings.display(), folders.work.display());
    let said = fs::read_to_string(&said).unwrap();
    assert_eq!(said.lines().collect::<Vec<_>>(), [&expected; 3]);
    assert_eq!(fs::read_dir(&folders.work).unwrap().count(), 0);
}
