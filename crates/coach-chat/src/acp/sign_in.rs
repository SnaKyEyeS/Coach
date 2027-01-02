//! Signing in from inside the app: `auth login` of the agent's program, which opens the
//! rider's browser itself and hears from it that it is done. No address is passed on and no
//! code is asked of him; whether it worked is asked of `auth status` afterwards.

use std::ffi::OsStr;
use std::process::Stdio;

use tokio::io::{AsyncRead, AsyncReadExt as _};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;

use super::cli::{Cli, Group, cannot_start};
use crate::backend::{Failure, FailureKind, SignIn, SignInStep, Status};

/// What the program says when no browser opens. Not seen of `auth login` itself, which may
/// say nothing of a browser that did not open.
const NO_BROWSER: [&str; 2] = ["failed to open browser", "couldn't open your browser"];
/// The sentences of a sign-in that did not work, after which it can be tried again.
pub(crate) const FAILED: [&str; 3] = [
    "Your browser could not be opened.",
    "Signing in took too long.",
    "Signing in did not work.",
];
/// No more of what is printed is kept.
const KEPT: usize = 8 * 1024;

pub(crate) fn start(cli: Cli) -> SignIn {
    let (steps, told) = mpsc::channel(1);
    let cancel = CancellationToken::new();
    let cancelled = cancel.clone();
    tokio::spawn(async move {
        let last = tokio::select! {
            biased;
            // The child goes with the future that holds it.
            () = cancelled.cancelled() => SignInStep::Cancelled,
            status = run(&cli) => SignInStep::Ended(status),
        };
        let _ = steps.send(last).await;
    });
    SignIn {
        steps: told,
        cancel,
    }
}

/// Whether a variable of the rider's is one by which Claude Code or its service is set up.
fn speaks_to_claude(key: &OsStr) -> bool {
    let key = key.to_string_lossy().to_ascii_uppercase();
    key.starts_with("CLAUDE") || key.starts_with("ANTHROPIC")
}

/// Runs it to its end and says how things stand then.
async fn run(cli: &Cli) -> Status {
    let mut login = match cli.command() {
        Ok(login) => login,
        Err(failure) => return Status::Unavailable(failure),
    };
    // The program opens the browser itself, for which it has what the rider's own terminal
    // would give it, but for what speaks to Claude Code: his settings of it could have another
    // program or another service signed in to. What is set for it here stays.
    let riders = std::env::vars_os().filter(|(key, _)| {
        let mut set = cli.environment.iter();
        !speaks_to_claude(key) && !set.any(|(name, _)| name.as_str() == key)
    });
    login
        .envs(riders)
        .args(["auth", "login", "--claudeai"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match login.spawn() {
        Ok(child) => child,
        Err(error) => return Status::Unavailable(cannot_start(&error)),
    };
    // A program that only starts the one that signs in (an agent's `--cli`) would leave it
    // behind if the sign-in is given up.
    let mut group = (!cli.leading.is_empty()).then(|| Group::of(&child));
    // Held open until it has ended: nothing is written to it.
    let (Some(_input), Some(output), Some(errors)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return not_done("The sign-in cannot be spoken to.");
    };
    let (blind, mut is_blind) = mpsc::channel(2);
    let end = Instant::now() + cli.sign_in_limit;
    let reading = async {
        tokio::join!(look(output, blind.clone()), look(errors, blind));
        std::future::pending::<()>().await;
    };
    let exit = tokio::select! {
        exit = child.wait() => exit.ok(),
        () = reading => None,
        Some(()) = is_blind.recv() => return not_done(FAILED[0]),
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

/// Reads what is printed until it ends, and tells of a browser that did not open.
async fn look(mut printed: impl AsyncRead + Unpin, blind: mpsc::Sender<()>) {
    let mut kept = Vec::new();
    let mut chunk = [0; 1024];
    loop {
        match printed.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(read) => kept.extend_from_slice(&chunk[..read]),
        }
        let lower = String::from_utf8_lossy(&kept).to_lowercase();
        if NO_BROWSER.iter().any(|said| lower.contains(said)) {
            let _ = blind.try_send(());
        }
        kept.drain(..kept.len().saturating_sub(KEPT));
    }
}
