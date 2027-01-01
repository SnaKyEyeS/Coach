//! Signing in from inside the app: `claude auth login` with its input and output
//! piped.
//!
//! Claude Code 2.1.357 opens a browser itself where it can, prints the address of
//! the sign-in page ("If the browser didn't open, visit:"), and also takes on its
//! input a code that such a page shows ("Paste code here if prompted > "). So
//! the address is passed on, a code is passed in, and whether it worked is asked
//! of `claude auth status` afterwards. What it prints is used for the address
//! alone. This was built against a stand-in: the real program has not been run.

use std::ffi::OsStr;
use std::process::Stdio;

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::ChildStdin;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_util::sync::CancellationToken;

use super::cli::{Cli, Group, cannot_start};
use crate::backend::{Failure, FailureKind, SignIn, SignInStep, Status};

/// What a browser needs to be opened from here.
const FOR_A_BROWSER: [&str; 7] = [
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_CURRENT_DESKTOP",
    "XDG_DATA_DIRS",
    "BROWSER",
];
/// What the program says when no browser opens. Not seen of `auth login` itself: it prints
/// the address in any case, and may say nothing of a browser that did not open.
const NO_BROWSER: [&str; 2] = ["failed to open browser", "couldn't open your browser"];
/// The sentences of a sign-in that did not work, after which it can be tried again.
pub(crate) const FAILED: [&str; 3] = [
    "Your browser could not be opened.",
    "Signing in took too long. Start it again.",
    "Signing in did not work. Start it again.",
];
/// No address is longer, and no more of what is printed is kept.
const KEPT: usize = 8 * 1024;
/// How long writing a code to it may take.
const PATIENCE: Duration = Duration::from_secs(2);

pub(crate) fn start(cli: Cli) -> SignIn {
    let (steps, told) = mpsc::channel(4);
    let (code, codes) = mpsc::channel(1);
    let cancel = CancellationToken::new();
    let cancelled = cancel.clone();
    tokio::spawn(async move {
        let last = tokio::select! {
            biased;
            // The child goes with the future that holds it.
            () = cancelled.cancelled() => SignInStep::Cancelled,
            status = run(&cli, codes, &steps) => SignInStep::Ended(status),
        };
        let _ = steps.send(last).await;
    });
    SignIn {
        steps: told,
        code,
        cancel,
    }
}

/// Whether a variable of the rider's is one by which Claude Code or its service is set up.
fn speaks_to_claude(key: &OsStr) -> bool {
    let key = key.to_string_lossy().to_ascii_uppercase();
    key.starts_with("CLAUDE") || key.starts_with("ANTHROPIC")
}

/// Runs it to its end and says how things stand then.
async fn run(
    cli: &Cli,
    mut codes: mpsc::Receiver<String>,
    steps: &mpsc::Sender<SignInStep>,
) -> Status {
    let mut login = match cli.command() {
        Ok(login) => login,
        Err(failure) => return Status::Unavailable(failure),
    };
    let passed = FOR_A_BROWSER
        .iter()
        .filter_map(|&key| Some((key, std::env::var_os(key)?)));
    if cli.signs_in_by_browser {
        // The program opens the browser itself, for which it has what the rider's own
        // terminal would give it, but for what speaks to Claude Code: his settings of it could
        // have another program or another service signed in to. What is set for it here stays.
        let riders = std::env::vars_os().filter(|(key, _)| {
            let mut set = cli.environment.iter();
            !speaks_to_claude(key) && !set.any(|(name, _)| name.as_str() == key)
        });
        login.envs(riders);
    } else {
        login.envs(passed);
    }
    login
        .args(["auth", "login", "--claudeai"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match login.spawn() {
        Ok(child) => child,
        Err(error) => return Status::Unavailable(cannot_start(&error)),
    };
    // A program that only starts the one that signs in (an agent's `--cli`) would leave it
    // behind if the sign-in is given up. Claude Code itself is left as it is: what it started
    // may be the rider's browser.
    let mut group = (!cli.leading.is_empty()).then(|| Group::of(&child));
    let (Some(input), Some(output), Some(errors)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return not_done("Claude Code cannot be spoken to.");
    };
    let (pages, mut found) = mpsc::channel(2);
    let (blind, mut is_blind) = mpsc::channel(2);
    let end = Instant::now() + cli.sign_in_limit;
    let talk = async {
        let mut input: ChildStdin = input;
        let mut is_told = false;
        let exit = child.wait();
        tokio::pin!(exit);
        loop {
            tokio::select! {
                status = &mut exit => return status.ok(),
                // By the browser, the rider is never shown the address, whose page gives a
                // code to be pasted.
                Some(url) = found.recv(), if !is_told && !cli.signs_in_by_browser => {
                    is_told = true;
                    let _ = steps.send(SignInStep::Page(url)).await;
                }
                Some(code) = codes.recv() => {
                    let line = format!("{}\n", code.trim());
                    // If it has ended, its exit tells.
                    let _ = timeout(PATIENCE, input.write_all(line.as_bytes())).await;
                    let _ = timeout(PATIENCE, input.flush()).await;
                }
            }
        }
    };
    let reading = async {
        tokio::join!(
            look(output, pages.clone(), blind.clone()),
            look(errors, pages, blind)
        );
        std::future::pending::<()>().await;
    };
    let exit = tokio::select! {
        exit = talk => exit,
        () = reading => None,
        Some(()) = is_blind.recv(), if cli.signs_in_by_browser => return not_done(FAILED[0]),
        () = sleep_until(end) => return not_done(FAILED[1]),
    };
    // It has ended by itself: what it opened stays.
    if exit.is_some()
        && let Some(group) = &mut group
    {
        group.forget();
    }
    match cli.status().await {
        Status::Unavailable(failure)
            if failure.kind == FailureKind::NotLoggedIn
                && !exit.is_some_and(|exit| exit.success()) =>
        {
            not_done(FAILED[2])
        }
        status => status,
    }
}

fn not_done(message: &str) -> Status {
    Status::Unavailable(Failure::new(FailureKind::NotLoggedIn, message))
}

/// Reads what is printed until it ends, passes on each address of a page in it, and tells of a
/// browser that did not open.
async fn look(
    mut printed: impl AsyncRead + Unpin,
    pages: mpsc::Sender<String>,
    blind: mpsc::Sender<()>,
) {
    let mut kept = Vec::new();
    let mut chunk = [0; 1024];
    loop {
        match printed.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(read) => kept.extend_from_slice(&chunk[..read]),
        }
        let text = String::from_utf8_lossy(&kept);
        let lower = text.to_lowercase();
        if NO_BROWSER.iter().any(|said| lower.contains(said)) {
            let _ = blind.try_send(());
        }
        if let Some(url) = address(&text) {
            let _ = pages.try_send(url);
            kept.clear();
        }
        kept.drain(..kept.len().saturating_sub(KEPT));
    }
}

/// The first `https` address that is complete: something follows it.
fn address(text: &str) -> Option<String> {
    let from = &text[text.find("https://")?..];
    let end = from.find(|c: char| c.is_whitespace() || c.is_control())?;
    Some(from[..end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_taken_when_it_is_whole() {
        assert_eq!(address("visit: https://a.example/x?y=1"), None);
        assert_eq!(
            address("visit: https://a.example/x?y=1\nPaste").as_deref(),
            Some("https://a.example/x?y=1")
        );
        assert_eq!(address("nothing here\n"), None);
    }
}
