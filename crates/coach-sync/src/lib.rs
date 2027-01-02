//! What comes into Coach and what goes out.

pub use hash::content_mark;
pub mod fit;
pub mod format;
mod hash;
mod http;
pub mod intervals_icu;
pub mod net;
pub mod platform;
pub mod queue;
pub mod ride;
pub mod route;
pub mod secret;
pub mod strava;
pub mod tiles;
mod xml;
