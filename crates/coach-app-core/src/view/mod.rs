//! What a front end draws, as numbers: where bars, lines and needles go, in
//! fractions of the space there is, and values as text. Nothing here draws or
//! knows a colour. Every front end uses the same, so that all show the same.

pub mod adherence;
pub mod chart;
pub mod format;
pub mod strip;
pub mod zone_bar;
