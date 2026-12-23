//! intervals.icu's two workout formats: the `workout_doc` JSON it returns
//! ([`WorkoutDoc`], read only) and the text its workout builder accepts
//! ([`to_text`], write only; the server does not take a `workout_doc`).

mod doc;
mod text;

pub use doc::{DocError, WorkoutDoc};
pub use text::{TextError, to_text};
