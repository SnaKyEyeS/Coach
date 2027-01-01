//! Attempts to break the installer, from somebody who did not write it. As in `install.rs`,
//! the only server is one the test runs on this computer and every folder is a temporary one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use coach_chat::{AgentEntry, Found, Install, InstallErrorKind, InstallEvent, Installer};
use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tar::EntryType;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

const VERSION: &str = "1.2.0";
const PROGRAM: &str = "#!/bin/sh\necho 1.2.0\n";

// The server: whatever the test writes to the connection.

type Answer = dyn Fn(&str, &mut TcpStream) -> std::io::Result<()> + Send + Sync;

struct Server {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn new(
        answer: impl Fn(&str, &mut TcpStream) -> std::io::Result<()> + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (answer, log): (Arc<Answer>, _) = (Arc::new(answer), asked.clone());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (answer, log) = (answer.clone(), log.clone());
                thread::spawn(move || {
                    let mut stream = stream.unwrap();
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut head = String::new();
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        head.push_str(&line);
                    }
                    let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                    log.lock().unwrap().push(head);
                    let _ = answer(&path, &mut stream);
                });
            }
        });
        Self { address, asked }
    }

    fn serving(bytes: Vec<u8>) -> Self {
        Self::new(move |_, stream| whole(stream, &bytes))
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

fn whole(stream: &mut TcpStream, bytes: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        bytes.len()
    )?;
    stream.write_all(bytes)
}

fn head(stream: &mut TcpStream, status: &str, more: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nConnection: close\r\n{more}Content-Length: 0\r\n\r\n"
    )
}

// Archives.

enum Item<'a> {
    File(&'a str, &'a str),
    Link(&'a str, &'a str),
    Directory(&'a str),
    /// Any kind, with any mode.
    Raw(&'a str, EntryType, u32, &'a str),
}

fn tar_of(items: &[Item<'_>]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for item in items {
        let (name, kind, mode, body, link) = match *item {
            Item::File(name, body) => (name, EntryType::Regular, 0o755, body, ""),
            Item::Link(name, to) => (name, EntryType::Symlink, 0o777, "", to),
            Item::Directory(name) => (name, EntryType::Directory, 0o755, "", ""),
            Item::Raw(name, kind, mode, body) => (name, kind, mode, body, ""),
        };
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_mode(mode);
        header.set_size(body.len() as u64);
        let old = header.as_old_mut();
        old.name[..name.len()].copy_from_slice(name.as_bytes());
        old.linkname[..link.len()].copy_from_slice(link.as_bytes());
        header.set_cksum();
        builder.append(&header, body.as_bytes()).unwrap();
    }
    builder.into_inner().unwrap()
}

fn gz(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn tar_gz(items: &[Item<'_>]) -> Vec<u8> {
    gz(&tar_of(items))
}

/// A tar whose second entry's name is given by a pax record, so that it may hold anything.
fn pax_named(name: &[u8]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    let add = |builder: &mut tar::Builder<Vec<u8>>, name: &str| {
        let mut header = tar::Header::new_ustar();
        header.set_mode(0o755);
        header.set_size(PROGRAM.len() as u64);
        builder
            .append_data(&mut header, name, PROGRAM.as_bytes())
            .unwrap();
    };
    add(&mut builder, "agent");
    builder.append_pax_extensions([("path", name)]).unwrap();
    add(&mut builder, "placeholder");
    gz(&builder.into_inner().unwrap())
}

fn zip_of(items: &[(&str, u32, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, mode, body) in items {
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(*mode);
        writer.start_file(*name, options).unwrap();
        writer.write_all(body).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn zip_link(name: &str, to: &str) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().unix_permissions(0o755);
    writer.start_file("agent", options).unwrap();
    writer.write_all(PROGRAM.as_bytes()).unwrap();
    writer.add_symlink(name, to, options).unwrap();
    writer.finish().unwrap().into_inner()
}

// What is installed.

struct Place {
    _temporary: TempDir,
    root: PathBuf,
    installer: Installer,
}

fn installer_in(root: &Path) -> Installer {
    Installer::new(root.join("coach"))
        .searching(vec![root.join("bin")])
        .on_platform("test-any")
        .with_room(1 << 30)
        .with_limits(Duration::from_secs(20), Duration::from_secs(20))
        .trusting_this_computer()
}

fn place() -> Place {
    let temporary = TempDir::new().unwrap();
    let root = temporary.path().canonicalize().unwrap();
    let installer = installer_in(&root);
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

    fn left(&self) -> Vec<String> {
        let mut names = names(&self.home());
        names.retain(|name| !["lock", "settings", "work"].contains(&name.as_str()));
        names
    }

    fn put(&self, folder: &str, program: &str) {
        let folder = self.home().join(folder);
        fs::create_dir_all(&folder).unwrap();
        write_program(&folder.join("agent"), program);
    }

    /// Nothing was made anywhere but in the agent's folder.
    fn nothing_beside(&self) {
        for (folder, only) in [
            ("", "coach"),
            ("coach", "agents"),
            ("coach/agents", "agent"),
        ] {
            let found = names(&self.root.join(folder));
            assert!(
                found.is_empty() || found == [only],
                "beside {only}: {found:?}"
            );
        }
    }
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn write_program(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut all, byte| {
            write!(all, "{byte:02x}").unwrap();
            all
        })
}

fn entry_full(address: &str, hash: &str, cmd: &str, download: u64, unpacked: u64) -> AgentEntry {
    AgentEntry::from_json(&format!(
        r#"{{"id": "agent", "name": "Agent", "version": "{VERSION}",
            "distribution": {{"binary": {{"test-any":
                {{"archive": "{address}", "cmd": "{cmd}", "sha256": "{hash}"}}}}}},
            "x-coach": {{"programs": ["agent"], "data_note": "note",
                "install_link": "https://example.invalid/agent",
                "sizes": {{"test-any": {{"download": {download}, "measured_unpacked": {unpacked}}}}}}}}}"#
    ))
    .unwrap()
}

fn entry_named(server: &Server, file: &str, bytes: &[u8]) -> AgentEntry {
    entry_full(
        &format!("{}/{file}", server.address),
        &hex(bytes),
        "./agent",
        bytes.len() as u64 + 100,
        1 << 20,
    )
}

fn entry(server: &Server, bytes: &[u8]) -> AgentEntry {
    entry_named(server, "agent.tar.gz", bytes)
}

/// The next event; none if the installation's thread went without a last one.
fn next(install: &mut Install) -> Option<InstallEvent> {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        match install.events.try_recv() {
            Ok(event) => return Some(event),
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => return None,
            Err(_) => assert!(Instant::now() < until, "no event in a minute"),
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn last(mut install: Install) -> InstallEvent {
    loop {
        match next(&mut install).expect("the installation ended without saying how") {
            InstallEvent::Downloading { .. } | InstallEvent::Checking => {}
            end => return end,
        }
    }
}

fn install(place: &Place, entry: &AgentEntry) -> InstallEvent {
    last(place.installer.install(entry))
}

#[track_caller]
fn failed(event: InstallEvent) -> (InstallErrorKind, String) {
    match event {
        InstallEvent::Failed(error) => {
            readable(&error.message);
            (error.kind, error.message)
        }
        other => panic!("no failure: {other:?}"),
    }
}

/// A sentence for a rider: no path, address or text of a system error.
#[track_caller]
fn readable(message: &str) {
    for raw in ["/", "?", "://", "os error", "Error", "errno", "{", "\n"] {
        assert!(!message.contains(raw), "{raw:?} in {message:?}");
    }
    assert!(message.ends_with('.'), "{message:?}");
}

/// Serves `bytes` as `file`, expects this kind of failure and nothing left.
#[track_caller]
fn refused(file: &str, bytes: Vec<u8>, kind: InstallErrorKind, what: &str) {
    let server = Server::serving(bytes.clone());
    let place = place();
    let entry = entry_named(&server, file, &bytes);
    let (found, message) = failed(install(&place, &entry));
    assert_eq!(found, kind, "{what}: {message}");
    assert_eq!(place.left(), Vec::<String>::new(), "{what}");
    place.nothing_beside();
    assert_eq!(place.installer.find(&entry), Found::Missing, "{what}");
}

fn installed(file: &str, bytes: Vec<u8>) -> Place {
    let server = Server::serving(bytes.clone());
    let place = place();
    let entry = entry_named(&server, file, &bytes);
    let end = install(&place, &entry);
    assert!(matches!(end, InstallEvent::Done { .. }), "{end:?}");
    place.nothing_beside();
    place
}

// 1. Archives.

#[test]
fn names_that_no_file_can_have_are_refused_or_fail_cleanly() {
    let long = "n".repeat(300);
    let deep = "d/".repeat(3000) + "file";
    for name in [long.as_bytes(), deep.as_bytes()] {
        refused(
            "agent.tar.gz",
            pax_named(name),
            InstallErrorKind::Unsafe,
            "a long name",
        );
    }
}

#[test]
fn an_archive_with_an_impossible_name_is_blamed_on_the_archive() {
    refused(
        "agent.tar.gz",
        pax_named(b"a\0b"),
        InstallErrorKind::Unsafe,
        "NUL in a tar",
    );
    refused(
        "agent.zip",
        zip_of(&[("agent", 0o755, PROGRAM.as_bytes()), ("a\0b", 0o644, b"x")]),
        InstallErrorKind::Unsafe,
        "NUL in a zip",
    );
    refused(
        "agent.zip",
        zip_link("empty", ""),
        InstallErrorKind::Unsafe,
        "a link to an empty name",
    );
}

#[test]
fn backslashes_and_drive_letters_stay_names() {
    let bytes = zip_of(&[
        ("agent", 0o755, PROGRAM.as_bytes()),
        ("..\\..\\escaped", 0o644, b"x"),
        ("C:\\escaped", 0o644, b"x"),
    ]);
    let place = installed("agent.zip", bytes);
    assert_eq!(names(&place.home().join(VERSION)).len(), 3);
}

/// Two names that differ only by case, or only by how an accent is written, are two files where
/// the file system tells them apart. Where it holds them for one name, the archive is refused:
/// the second would be written over the first, and the first may be the program.
#[test]
fn names_that_differ_by_case_or_form_are_two_files_or_refused() {
    let cases = tar_gz(&[
        Item::File("agent", PROGRAM),
        Item::File("Agent", "#!/bin/sh\nexit 1\n"),
    ]);
    if told_apart("agent", "Agent") {
        installed("agent.tar.gz", cases);
    } else {
        let what = "two names of one file, by case";
        refused("agent.tar.gz", cases, InstallErrorKind::Unsafe, what);
    }
    let forms = zip_of(&[
        ("agent", 0o755, PROGRAM.as_bytes()),
        ("\u{e9}", 0o644, b"composed"),
        ("e\u{301}", 0o644, b"decomposed"),
    ]);
    if told_apart("\u{e9}", "e\u{301}") {
        let place = installed("agent.zip", forms);
        assert_eq!(names(&place.home().join(VERSION)).len(), 3);
    } else {
        let what = "two names of one file, by form";
        refused("agent.zip", forms, InstallErrorKind::Unsafe, what);
    }
}

/// Whether the file system under the temporary folders holds these two names as two files.
fn told_apart(one: &str, other: &str) -> bool {
    let probe = TempDir::new().unwrap();
    fs::write(probe.path().join(one), b"").unwrap();
    !probe.path().join(other).exists()
}

#[test]
fn a_link_then_a_file_under_it_writes_nothing_outside() {
    let outside = TempDir::new().unwrap();
    let to = outside.path().to_str().unwrap();
    for (link, what) in [(to, "absolute"), ("../../..", "up"), (".", "itself")] {
        let bytes = tar_gz(&[
            Item::File("agent", PROGRAM),
            Item::Link("x", link),
            Item::File("x/file", "x"),
        ]);
        refused("agent.tar.gz", bytes, InstallErrorKind::Unsafe, what);
    }
    assert!(names(outside.path()).is_empty());
}

#[test]
fn links_that_loop_are_refused() {
    let bytes = tar_gz(&[
        Item::File("agent", PROGRAM),
        Item::Link("a", "b"),
        Item::Link("b", "a"),
    ]);
    refused("agent.tar.gz", bytes, InstallErrorKind::Unsafe, "a loop");
}

#[test]
fn no_mode_of_an_archive_reaches_the_disk() {
    let tar = tar_gz(&[
        Item::Raw("agent", EntryType::Regular, 0o7777, PROGRAM),
        Item::Raw("open", EntryType::Regular, 0o666, "x"),
        Item::Raw("lib/", EntryType::Directory, 0o7777, ""),
    ]);
    let zip = zip_of(&[("agent", 0o7777, PROGRAM.as_bytes()), ("open", 0o666, b"x")]);
    for (file, bytes) in [("agent.tar.gz", tar), ("agent.zip", zip)] {
        let place = installed(file, bytes);
        for name in names(&place.home().join(VERSION)) {
            let path = place.home().join(VERSION).join(&name);
            let mode = fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(mode & 0o7002, 0, "{file} {name}: {mode:o}");
        }
    }
}

#[test]
fn special_entries_are_refused() {
    for kind in [
        EntryType::Char,
        EntryType::Block,
        EntryType::Fifo,
        EntryType::GNUSparse,
        EntryType::Continuous,
        EntryType::new(b's'),
    ] {
        let bytes = tar_gz(&[
            Item::File("agent", PROGRAM),
            Item::Raw("special", kind, 0o644, ""),
        ]);
        refused(
            "agent.tar.gz",
            bytes,
            InstallErrorKind::Unsafe,
            &format!("{kind:?}"),
        );
    }
}

/// A small download with a very large tar behind it, in bytes that belong to no file.
#[test]
fn a_bomb_stops_at_the_limit() {
    let zeros = vec![0u8; 40 << 20];
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_mode(0o755);
    header.set_size(zeros.len() as u64);
    builder
        .append_data(&mut header, "agent", zeros.as_slice())
        .unwrap();
    let bytes = gz(&builder.into_inner().unwrap());
    refused("agent.tar.gz", bytes, InstallErrorKind::Unsafe, "a file");

    // The same in a record that describes the next entry, which is read into memory.
    let mut builder = tar::Builder::new(Vec::new());
    builder
        .append_pax_extensions([("comment", zeros.as_slice())])
        .unwrap();
    let bytes = gz(&builder.into_inner().unwrap());
    refused("agent.tar.gz", bytes, InstallErrorKind::Unsafe, "a record");
}

#[test]
fn a_zip_that_claims_less_than_it_holds_is_stopped() {
    let large = vec![b'x'; 3 << 20];
    let mut bytes = zip_of(&[
        ("agent", 0o755, PROGRAM.as_bytes()),
        ("large", 0o644, &large),
    ]);
    for (signature, offset) in [(b"PK\x03\x04", 22), (b"PK\x01\x02", 24)] {
        let at = bytes
            .windows(4)
            .rposition(|window| window == signature)
            .unwrap();
        bytes[at + offset..at + offset + 4].copy_from_slice(&1u32.to_le_bytes());
    }
    refused(
        "agent.zip",
        bytes,
        InstallErrorKind::Unsafe,
        "a small claim",
    );
}

#[test]
fn a_tar_cut_or_with_a_wrong_checksum_is_refused() {
    let large = "x".repeat(4000);
    let tar = tar_of(&[Item::File("agent", PROGRAM), Item::File("large", &large)]);
    // In the middle of the second entry's bytes, and of its header; the gzip around is whole.
    for cut in [1024 + 512 + 1000, 1024 + 200] {
        refused(
            "agent.tar.gz",
            gz(&tar[..cut]),
            InstallErrorKind::Unsafe,
            &format!("cut at {cut}"),
        );
    }
    let mut wrong = tar.clone();
    wrong[1024] ^= 1;
    refused("agent.tar.gz", gz(&wrong), InstallErrorKind::Unsafe, "sum");
    // What follows the end of the tar is never read, so only a cut before it is seen.
    let mut cut_gzip = gz(&tar);
    cut_gzip.truncate(cut_gzip.len() / 2);
    refused("agent.tar.gz", cut_gzip, InstallErrorKind::Unsafe, "gzip");
}

#[test]
fn a_zip_goes_by_its_directory_and_not_by_the_local_header() {
    let mut bytes = zip_of(&[
        ("agent", 0o755, PROGRAM.as_bytes()),
        ("abcdefgh", 0o644, b"x"),
    ]);
    // The first place the name stands is the local header.
    let at = bytes
        .windows(8)
        .position(|window| window == b"abcdefgh")
        .unwrap();
    bytes[at..at + 8].copy_from_slice(b"../../ab");
    let place = installed("agent.zip", bytes);
    assert_eq!(names(&place.home().join(VERSION)), ["abcdefgh", "agent"]);
}

#[test]
fn an_empty_archive_is_refused() {
    let no_program = InstallErrorKind::DoesNotRun;
    refused("agent.tar.gz", tar_gz(&[]), no_program, "empty tar");
    refused("agent.zip", zip_of(&[]), no_program, "empty zip");
    refused(
        "agent.tar.gz",
        Vec::new(),
        InstallErrorKind::Unsafe,
        "nothing",
    );
    refused("agent.zip", Vec::new(), InstallErrorKind::Unsafe, "nothing");
}

#[test]
fn a_program_that_is_not_a_file_inside_is_not_run() {
    for cmd in ["../agent", "/bin/sh", "a/../../agent", ".", ""] {
        let place = place();
        let entry = entry_full(
            "https://example.invalid/agent.tar.gz",
            &hex(b"x"),
            cmd,
            100,
            100,
        );
        assert!(!place.installer.offers(&entry), "{cmd:?}");
        assert_eq!(place.installer.find(&entry), Found::Missing, "{cmd:?}");
    }
    let directory = tar_gz(&[Item::Directory("agent")]);
    refused(
        "agent.tar.gz",
        directory,
        InstallErrorKind::DoesNotRun,
        "a directory",
    );
    let shell = tar_gz(&[Item::Link("agent", "/bin/sh")]);
    refused("agent.tar.gz", shell, InstallErrorKind::Unsafe, "a shell");
}

/// Bytes of good archives changed by chance: every one ends with a last event, none reaches
/// outside, and one that fails leaves nothing.
#[test]
fn damaged_archives_always_end_cleanly() {
    let tar = tar_of(&[
        Item::File("agent", PROGRAM),
        Item::Directory("lib/"),
        Item::Link("lib/agent", "../agent"),
    ]);
    let zip = zip_link("lib/agent", "../agent");
    let served = Arc::new(Mutex::new(Vec::new()));
    let from = served.clone();
    let server = Server::new(move |_, stream| {
        let bytes: Vec<u8> = from.lock().unwrap().clone();
        whole(stream, &bytes)
    });
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = move |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for round in 0..600 {
        let zipped = round % 2 == 0;
        let mut bytes = if zipped { zip.clone() } else { tar.clone() };
        for _ in 0..=random(4) {
            // A tar's headers, mostly: its content is of no interest.
            let at = if zipped {
                random(bytes.len())
            } else {
                512 * [0, 2, 3][random(3)] + random(512)
            };
            bytes[at] = match random(3) {
                0 => bytes[at] ^ (1 << random(8)),
                1 => 0xFF,
                _ => [0, b'.', b'/', b'2', b'5'][random(5)],
            };
        }
        if !zipped {
            for at in [0, 1024, 1536] {
                let header = &mut bytes[at..at + 512];
                header[148..156].fill(b' ');
                let sum: u32 = header.iter().map(|&b| u32::from(b)).sum();
                header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            }
            bytes = gz(&bytes);
        }
        (*served.lock().unwrap()).clone_from(&bytes);
        let place = place();
        let file = if zipped { "a.zip" } else { "a.tar.gz" };
        let end = install(&place, &entry_named(&server, file, &bytes));
        place.nothing_beside();
        match end {
            InstallEvent::Done { .. } => assert_eq!(place.left(), [VERSION], "round {round}"),
            InstallEvent::Failed(error) => {
                readable(&error.message);
                assert_eq!(place.left(), Vec::<String>::new(), "round {round}");
            }
            other => panic!("round {round}: {other:?}"),
        }
    }
}

// 2. The download.

#[test]
fn a_hash_wrong_in_its_first_or_last_figure_is_refused() {
    let bytes = tar_gz(&[Item::File("agent", PROGRAM)]);
    let server = Server::serving(bytes.clone());
    for at in [0, 63] {
        let mut hash = hex(&bytes).into_bytes();
        hash[at] = if hash[at] == b'0' { b'1' } else { b'0' };
        let place = place();
        let entry = entry_full(
            &format!("{}/agent.tar.gz", server.address),
            &String::from_utf8(hash).unwrap(),
            "./agent",
            1000,
            1000,
        );
        assert_eq!(failed(install(&place, &entry)).0, InstallErrorKind::Damaged);
        assert!(place.left().is_empty());
    }
}

#[test]
fn a_body_longer_than_it_says_is_read_to_what_it_says() {
    let bytes = tar_gz(&[Item::File("agent", PROGRAM)]);
    let served = bytes.clone();
    let server = Server::new(move |_, stream| {
        whole(stream, &served)?;
        stream.write_all(b"and more")
    });
    let place = place();
    let end = install(&place, &entry(&server, &bytes));
    assert!(matches!(end, InstallEvent::Done { .. }), "{end:?}");
}

#[test]
fn a_status_or_a_page_in_place_of_the_file_is_refused() {
    for status in [
        "206 Partial Content",
        "304 Not Modified",
        "404 No",
        "429 Slow",
        "500 No",
    ] {
        let server = Server::new(move |_, stream| head(stream, status, "Retry-After: 100000\r\n"));
        let place = place();
        let (kind, _) = failed(install(&place, &entry(&server, b"x")));
        assert_eq!(kind, InstallErrorKind::Download, "{status}");
        assert!(place.left().is_empty());
        assert_eq!(server.asked().len(), 1);
    }
    let server = Server::serving(b"<html>Sign in to this network</html>".to_vec());
    let place = place();
    let (kind, _) = failed(install(&place, &entry(&server, &[0; 100])));
    assert_eq!(kind, InstallErrorKind::Damaged);
    assert!(place.left().is_empty());
}

#[test]
fn a_redirect_elsewhere_takes_nothing_along_and_the_headers_say_nothing() {
    let bytes = tar_gz(&[Item::File("agent", PROGRAM)]);
    let there = Server::serving(bytes.clone());
    let to = format!("{}/file?token=secret", there.address);
    let here = Server::new(move |_, stream| {
        head(
            stream,
            "302 Found",
            &format!("Location: {to}\r\nSet-Cookie: who=you\r\nWWW-Authenticate: Basic\r\n"),
        )
    });
    let place = place();
    let end = install(&place, &entry(&here, &bytes));
    assert!(matches!(end, InstallEvent::Done { .. }), "{end:?}");
    for asked in [here.asked(), there.asked()] {
        let mut sent: Vec<String> = asked[0]
            .lines()
            .skip(1)
            .map(|line| line.split(':').next().unwrap().to_lowercase())
            .collect();
        sent.sort();
        assert_eq!(sent, ["accept", "host", "user-agent"], "{}", asked[0]);
        assert!(
            asked[0].to_lowercase().contains("user-agent: coach/"),
            "{}",
            asked[0]
        );
    }
}

#[test]
fn redirects_to_what_is_not_https_are_refused() {
    for location in [
        "file:///etc/passwd",
        "ftp://example.invalid/a",
        "http://localhost/a",
        "http://[::1]/a",
        "https://name@example.invalid/a",
        "file:/etc/passwd",
        "data:text/plain,x",
    ] {
        let server = Server::new(move |_, stream| {
            head(stream, "302 Found", &format!("Location: {location}\r\n"))
        });
        let place = place();
        let (kind, _) = failed(install(&place, &entry(&server, b"x")));
        assert!(
            matches!(
                kind,
                InstallErrorKind::Insecure | InstallErrorKind::Download
            ),
            "{location}: {kind:?}"
        );
        assert!(place.left().is_empty());
    }
}

#[test]
fn a_server_that_never_ends_can_be_given_up_at_once() {
    // Headers that never end, one byte at a time; and a body that trickles for ever.
    for body in [false, true] {
        let server = Server::new(move |_, stream| {
            let first: &[u8] = if body {
                b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n"
            } else {
                b"HTTP/1.1 200 OK\r\nX-Slow: "
            };
            stream.write_all(first)?;
            loop {
                stream.write_all(b"a")?;
                thread::sleep(Duration::from_millis(100));
            }
        });
        let place = place();
        let mut install = place.installer.install(&entry(&server, &[0; 100]));
        if body {
            while !matches!(next(&mut install), Some(InstallEvent::Downloading { done, .. }) if done > 0)
            {
            }
        } else {
            thread::sleep(Duration::from_millis(300));
        }
        let cancelled = Instant::now();
        install.cancel.cancel();
        assert_eq!(last(install), InstallEvent::Cancelled);
        assert!(cancelled.elapsed() < Duration::from_secs(2));
        assert!(place.left().is_empty());
        assert_eq!(place.installer.find(&entry(&server, b"x")), Found::Missing);
    }
}

// 3. The disk.

#[test]
fn room_to_the_byte() {
    let bytes = tar_gz(&[Item::File("agent", PROGRAM)]);
    let server = Server::serving(bytes.clone());
    let entry = entry_full(
        &format!("{}/agent.tar.gz", server.address),
        &hex(&bytes),
        "./agent",
        1000,
        3000,
    );
    let mut place = place();
    place.installer = place.installer.with_room(4999);
    let (kind, message) = failed(install(&place, &entry));
    assert_eq!(kind, InstallErrorKind::NoSpace);
    assert!(message.ends_with("needs 1 MB."), "{message}");
    place.installer = place.installer.with_room(5000);
    assert!(matches!(install(&place, &entry), InstallEvent::Done { .. }));
}

#[test]
fn a_file_where_the_version_goes_is_replaced() {
    let bytes = tar_gz(&[Item::File("agent", PROGRAM)]);
    let server = Server::serving(bytes.clone());
    let place = place();
    fs::create_dir_all(place.home()).unwrap();
    fs::write(place.home().join(VERSION), "not a folder").unwrap();
    let end = install(&place, &entry(&server, &bytes));
    assert!(matches!(end, InstallEvent::Done { .. }), "{end:?}");
}

#[test]
fn a_folder_with_other_content_where_the_version_goes_is_replaced() {
    let bytes = tar_gz(&[Item::File("agent", PROGRAM)]);
    let server = Server::serving(bytes.clone());
    let place = place();
    fs::create_dir_all(place.home().join(VERSION).join("other")).unwrap();
    assert_eq!(
        place.installer.find(&entry(&server, &bytes)),
        Found::Missing
    );
    let end = install(&place, &entry(&server, &bytes));
    assert!(matches!(end, InstallEvent::Done { .. }), "{end:?}");
    assert_eq!(names(&place.home().join(VERSION)), ["agent"]);
}

#[test]
fn a_folder_that_cannot_be_written_fails_in_words() {
    let bytes = tar_gz(&[Item::File("agent", PROGRAM)]);
    let server = Server::serving(bytes.clone());
    let place = place();
    place.put("1.0.0", PROGRAM);
    fs::write(place.home().join("lock"), "").unwrap();
    let mode = |mode| fs::set_permissions(place.home(), fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let end = install(&place, &entry(&server, &bytes));
    mode(0o755);
    assert_eq!(failed(end).0, InstallErrorKind::Disk);
    assert_eq!(place.left(), ["1.0.0"]);

    // Nor where the coach's folder is a file.
    let place = self::place();
    fs::write(place.root.join("coach"), "x").unwrap();
    assert_eq!(
        failed(install(&place, &entry(&server, &bytes))).0,
        InstallErrorKind::Disk
    );
}

#[test]
fn two_at_once_end_with_one_whole_installation() {
    let bytes = tar_gz(&[Item::File("agent", PROGRAM)]);
    let server = Server::serving(bytes.clone());
    for round in 0..60 {
        let place = place();
        let entry = entry(&server, &bytes);
        let together = Arc::new(Barrier::new(2));
        let both: Vec<_> = (0..2)
            .map(|_| {
                let (installer, entry) = (installer_in(&place.root), entry.clone());
                let together = together.clone();
                thread::spawn(move || {
                    together.wait();
                    last(installer.install(&entry))
                })
            })
            .collect();
        let ends: Vec<_> = both.into_iter().map(|run| run.join().unwrap()).collect();
        let done = ends
            .iter()
            .filter(|end| matches!(end, InstallEvent::Done { .. }))
            .count();
        assert!(done >= 1, "round {round}: {ends:?}");
        for end in ends {
            if !matches!(end, InstallEvent::Done { .. }) {
                assert_eq!(failed(end).0, InstallErrorKind::Busy, "round {round}");
            }
        }
        assert_eq!(place.left(), [VERSION], "round {round}");
    }
}

#[test]
fn an_old_version_stays_whatever_goes_wrong() {
    let good = tar_gz(&[Item::File("agent", PROGRAM)]);
    let bad = tar_gz(&[Item::File("agent", PROGRAM), Item::Link("out", "/etc")]);
    let cut = good[..good.len() - 8].to_vec();
    for (served, known) in [(bad.clone(), bad), (cut, good.clone())] {
        let server = Server::serving(served);
        let place = place();
        place.put("1.0.0", PROGRAM);
        failed(install(&place, &entry(&server, &known)));
        assert_eq!(place.left(), ["1.0.0"]);
    }
}

/// Run under a disk of its own that is too small: set `COACH_SMALL_DISK` to its mount.
#[test]
#[ignore = "needs a small disk of its own"]
fn a_disk_that_really_fills_leaves_nothing() {
    let disk = PathBuf::from(std::env::var_os("COACH_SMALL_DISK").expect("COACH_SMALL_DISK"));
    let large = "x".repeat(3 << 20);
    let bytes = tar_gz(&[Item::File("agent", PROGRAM), Item::File("large", &large)]);
    let server = Server::serving(bytes.clone());
    let installer = installer_in(&disk);
    let entry = entry_full(
        &format!("{}/agent.tar.gz", server.address),
        &hex(&bytes),
        "./agent",
        bytes.len() as u64,
        8 << 20,
    );
    let (kind, _) = failed(last(installer.install(&entry)));
    assert_eq!(kind, InstallErrorKind::NoSpace);
    assert_eq!(names(&disk.join("coach/agents/agent")), ["lock"]);
}

// 4. The version run.

fn run_of(script: &str, limit: Duration) -> (Place, InstallEvent) {
    let bytes = tar_gz(&[Item::File("agent", script)]);
    let server = Server::serving(bytes.clone());
    let mut place = place();
    place.installer = place.installer.with_limits(Duration::from_secs(20), limit);
    let end = install(&place, &entry(&server, &bytes));
    (place, end)
}

fn alive(pid_file: &Path) -> bool {
    let pid = fs::read_to_string(pid_file).unwrap();
    // `ps` and not `/proc`, which a Mac does not have. It says nothing of one that is gone.
    let said = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", pid.trim()])
        .output()
        .unwrap();
    let state = String::from_utf8(said.stdout).unwrap();
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

#[test]
fn a_program_that_never_ends_is_killed_with_its_children() {
    let temporary = TempDir::new().unwrap();
    let pid = temporary.path().join("pid");
    let script = format!(
        "#!/bin/sh\nsleep 100 &\necho $! > {}\nwait\n",
        pid.display()
    );
    let (place, end) = run_of(&script, Duration::from_secs(2));
    assert_eq!(failed(end).0, InstallErrorKind::DoesNotRun);
    assert!(place.left().is_empty());
    let until = Instant::now() + Duration::from_secs(5);
    while alive(&pid) {
        assert!(Instant::now() < until, "the child's child lives");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
#[cfg(target_os = "linux")]
fn a_program_that_ends_leaves_nothing_running() {
    let temporary = TempDir::new().unwrap();
    let pid = temporary.path().join("pid");
    let script = format!(
        "#!/bin/sh\nsleep 30 >/dev/null &\necho $! > {}\necho 1.2.0\n",
        pid.display()
    );
    let (_place, end) = run_of(&script, Duration::from_secs(10));
    assert!(matches!(end, InstallEvent::Done { .. }), "{end:?}");
    thread::sleep(Duration::from_millis(500));
    let lives = alive(&pid);
    if lives {
        let pid = fs::read_to_string(&pid).unwrap();
        let _ = std::process::Command::new("kill").arg(pid.trim()).status();
    }
    assert!(!lives, "the child's child lives");
}

#[test]
fn a_program_that_says_much_and_ends_well_runs() {
    let script = "#!/bin/sh\necho 1.2.0\nhead -c 3000000 /dev/zero || exit 1\n";
    let (_place, end) = run_of(script, Duration::from_secs(10));
    assert!(matches!(end, InstallEvent::Done { .. }), "{end:?}");
}

#[test]
fn the_program_gets_the_cleared_environment() {
    let temporary = TempDir::new().unwrap();
    let seen = temporary.path().join("env");
    let script = format!("#!/bin/sh\nexport -p > {}\necho 1.2.0\n", seen.display());
    let (_place, end) = run_of(&script, Duration::from_secs(10));
    assert!(matches!(end, InstallEvent::Done { .. }), "{end:?}");
    let allowed = [
        "HOME",
        "PATH",
        "USER",
        "LOGNAME",
        "LANG",
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_HOME",
        // The shell's own.
        "PWD",
        "SHLVL",
        "OLDPWD",
        "_",
    ];
    for line in fs::read_to_string(seen).unwrap().lines() {
        let Some(rest) = line
            .strip_prefix("export ")
            .or_else(|| line.strip_prefix("declare -x "))
        else {
            continue;
        };
        let name = rest.split('=').next().unwrap();
        assert!(allowed.contains(&name), "{name} was passed on");
    }
}

// 5. Finding.

#[test]
fn a_file_that_cannot_run_does_not_hide_the_installed_copy() {
    let place = place();
    place.put(VERSION, PROGRAM);
    let own = place.root.join("bin/agent");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "notes, not a program").unwrap();
    let entry = entry_full(
        "https://example.invalid/agent.tar.gz",
        &hex(b"x"),
        "./agent",
        100,
        100,
    );
    let found = place.installer.find(&entry);
    assert!(matches!(found, Found::Installed { .. }), "{found:?}");
}

#[test]
fn an_installation_given_up_while_unpacking_leaves_nothing() {
    let large = "x".repeat(64 << 20);
    let bytes = tar_gz(&[Item::File("large", &large), Item::File("agent", PROGRAM)]);
    let server = Server::serving(bytes.clone());
    let place = place();
    let entry = entry_full(
        &format!("{}/agent.tar.gz", server.address),
        &hex(&bytes),
        "./agent",
        bytes.len() as u64,
        80 << 20,
    );
    let mut install = place.installer.install(&entry);
    while next(&mut install) != Some(InstallEvent::Checking) {}
    let file = place.home().join(format!("{VERSION}.unpacking/large"));
    let until = Instant::now() + Duration::from_secs(60);
    while !file.is_file() {
        assert!(Instant::now() < until, "it was not unpacked");
        thread::yield_now();
    }
    install.cancel.cancel();
    assert_eq!(last(install), InstallEvent::Cancelled);
    assert!(place.left().is_empty());
    assert_eq!(place.installer.find(&entry), Found::Missing);
}
