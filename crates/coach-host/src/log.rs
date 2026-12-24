//! What the host says on its standard error, which is a file when it is detached.

use std::fmt::Display;
use std::io::Write;

/// Writes a line with the time. Nobody may be there to read it.
pub(crate) fn log(line: impl Display) {
    let now = jiff::Zoned::now().strftime("%F %T");
    let _ = writeln!(std::io::stderr(), "{now} {line}");
}
