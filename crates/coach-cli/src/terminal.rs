//! A live view in the terminal: keys without Enter, and a few lines redrawn in
//! place.
//!
//! Reading keys needs the terminal in raw mode, which must never be left behind.
//! It is undone when [`Live`] is dropped, a panic included, and by [`restore`]
//! before the process is ended by force.

use std::io::{self, IsTerminal, Write};

use crossterm::cursor::{Hide, MoveToColumn, MoveUp, Show};
use crossterm::event::{Event, EventStream, KeyEvent, KeyEventKind};
use crossterm::terminal::{Clear, ClearType, disable_raw_mode, enable_raw_mode, size};
use crossterm::{execute, queue};
use futures::StreamExt;

/// Used when the terminal does not know its width.
const DEFAULT_WIDTH: u16 = 80;

/// Puts the terminal back as it was. Harmless if nothing was changed.
pub(crate) fn restore() {
    if crossterm::terminal::is_raw_mode_enabled().unwrap_or(false) {
        // Nothing can be done if the terminal is gone.
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), Show);
    }
}

/// The terminal while a live view is shown.
pub(crate) struct Live {
    keys: EventStream,
    /// Lines drawn last time.
    drawn: u16,
}

impl Live {
    /// Takes the terminal over; `None` if there is no person at both ends.
    pub(crate) fn open() -> io::Result<Option<Self>> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Ok(None);
        }
        enable_raw_mode()?;
        // From here on, dropping it restores the terminal.
        let live = Self {
            keys: EventStream::new(),
            drawn: 0,
        };
        execute!(io::stdout(), Hide)?;
        Ok(Some(live))
    }

    /// The next key pressed. Never returns once the terminal is gone.
    pub(crate) async fn key(&mut self) -> KeyEvent {
        loop {
            match self.keys.next().await {
                Some(Ok(Event::Key(key))) if key.kind != KeyEventKind::Release => return key,
                Some(Ok(_)) => {}
                Some(Err(_)) | None => std::future::pending().await,
            }
        }
    }

    /// Width of the terminal, in characters.
    pub(crate) fn width() -> usize {
        let columns = size().map_or(0, |(columns, _)| columns);
        usize::from(if columns == 0 { DEFAULT_WIDTH } else { columns })
    }

    /// Replaces what was drawn before. A line longer than the terminal is cut:
    /// one that wrapped would spoil the next redraw.
    pub(crate) fn draw(&mut self, lines: &[String]) -> io::Result<()> {
        let width = Self::width();
        let mut out = io::stdout().lock();
        if self.drawn > 0 {
            queue!(out, MoveUp(self.drawn))?;
        }
        queue!(out, MoveToColumn(0), Clear(ClearType::FromCursorDown))?;
        for line in lines {
            let line: String = line.chars().take(width - 1).collect();
            write!(out, "{line}\r\n")?;
        }
        self.drawn = u16::try_from(lines.len()).unwrap_or(u16::MAX);
        out.flush()
    }

    /// Leaves what is on the screen and draws below it from now on.
    pub(crate) fn keep(&mut self) {
        self.drawn = 0;
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        restore();
    }
}
