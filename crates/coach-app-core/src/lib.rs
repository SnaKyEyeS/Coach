//! The application behind every interface: whatever a rider can do is a command
//! here, and whatever a screen shows is a state here. The window, the coach's
//! tools, the command line and the tests all drive this and nothing below it.
//!
//! ```text
//!   window · coach's tools · command line · tests
//!        │ commands                 ▲ states
//!        ▼                          │
//!   ┌─ App ─────────────────────────────────────┐
//!   │ queue of commands ─▶ store ─▶ states      │
//!   │ device hub ─▶ devices, preparation        │
//!   │ ride session ─▶ ride ─▶ index, proposals  │
//!   └───────────────────────────────────────────┘
//! ```
//!
//! # The boundary
//!
//! - **An [`App`] can be used from any thread**, async or not. No method waits for
//!   a disk, a device or another caller.
//! - **A command** gives a [`Reply`]: await it, wait for it, ask it once a frame, or
//!   drop it. When the answer is there, the states show the effect.
//! - **A state** is plain data behind an [`Arc`](std::sync::Arc), one for each area of
//!   the screen, seen through a [`Watch`]. A state that has been taken does not
//!   change; the next one is another. States hold no colour, no font and no
//!   position on a screen, but where bars and lines go as shares of the space
//!   (see [`view`]), and sentences for the rider.
//! - **Failures of the background**, which no command was there to report, are
//!   [notices](App::notices).
//!
//! - **Everything can leave the process**: each state, each command and each answer
//!   is data that serde writes and reads ([`wire`]). A host passes commands on with
//!   [`App::dispatch`] and sends an interface what
//!   [has changed](App::changed_since) since what it has seen.
//! - **Nobody has to be there**: a ride goes on whether or not anybody looks, and
//!   whoever comes late reads the states as they are.
//!
//! A window that draws frames:
//!
//! ```no_run
//! use coach_app_core::{App, DataDir, DeviceSource, Options};
//!
//! # fn draw(_: &coach_app_core::calendar::CalendarState) {}
//! # let is_open = || false;
//! let app = App::launch(Options::new(DataDir::of_user()?, DeviceSource::Bluetooth))?;
//! let mut calendar = app.calendar();
//! let mut asked = None;
//! while is_open() {
//!     if let Some(state) = calendar.news() {
//!         draw(&state);
//!     }
//!     asked = asked.or_else(|| Some(app.show_this_week()));
//!     if let Some(Err(error)) = asked.as_mut().and_then(|reply| reply.poll_now()) {
//!         eprintln!("{error}");
//!     }
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! A task, on its own runtime:
//!
//! ```no_run
//! # use coach_app_core::{App, DataDir, DeviceSource, Options};
//! # use coach_app_core::prepare::RideChoice;
//! # async fn ride() -> Result<(), Box<dyn std::error::Error>> {
//! let options = Options::new(DataDir::at("/tmp/coach"), DeviceSource::Simulated { seed: 1 });
//! let app = App::attach(options)?;
//! app.choose(RideChoice::Free).await?;
//! app.start_ride().await?;
//! let mut ride = app.ride();
//! while let Some(stage) = ride.changed().await {
//!     if !stage.is_active() {
//!         break;
//!     }
//! }
//! app.close().await;
//! # Ok(())
//! # }
//! ```
//!
//! # Areas
//!
//! | Module | State | What for |
//! |---|---|---|
//! | [`launch`] | [`App::launched`] | An interrupted ride: carry on, save, discard |
//! | [`devices`] | [`App::devices`], [`App::readings`] | The panel and the status bar; what they measure |
//! | [`calendar`] | [`App::calendar`] | Weeks, days, the next session |
//! | [`home`] | [`App::home`] | The page the app opens on: today, the ways into a ride, the week |
//! | [`review`] | [`App::review`] | A ride looked at, and the summary after one |
//! | [`library`] | [`App::library`] | Workouts, courses, files taken in |
//! | [`found`] | [`App::found_routes`] | Routes found on the computer and at intervals.icu |
//! | [`maps`] | [`App::route_map`] | The map of a route |
//! | [`route_preview`] | [`App::chosen_route`] | The route that was chosen |
//! | [`plan_grid`] | none; commands | A plan edited by hand |
//! | [`open_plan`] | [`App::open_plan_state`] | The plan that is looked at |
//! | [`follow`] | [`App::preview_follow`] | What following a plan would be |
//! | [`workout_editor`] | [`App::workout_editor`] | A workout made or changed by hand |
//! | [`plan`] | [`App::plan`] | The plan that is followed, week by week |
//! | [`rider`] | [`App::rider`] | The rider's figures, zones and bicycle |
//! | [`gearing`] | [`App::gearing`] | The chainrings and the cassette, the gears they make |
//! | [`proposals`] | [`App::proposals`] | What the coach and the app suggest |
//! | [`fitness`] | [`App::fitness`] | Load, fitness, fatigue, power curve |
//! | [`prepare`] | [`App::preparation`] | Before the ride |
//! | [`race_setup`] | [`App::race_setup`] | Before a race: its laps, riders and attacks |
//! | [`ride`] | [`App::ride`], [`App::ride_setup`], [`App::ride_road`], [`App::ride_curve`], [`App::live_ride`] | The ride: its stage, what stands still, what moves |
//! | [`ride`] | [`App::ride_race`], [`App::race_field`] | A race: who takes part, what happens, where everybody is |
//! | [`settings`] | [`App::settings`] | Settings |
//! | [`coach`] | none; queries and commands | Conversations, the record of the coach's calls |
//! | [`worlds`] | [`App::worlds`] | The virtual worlds to choose from |
//! | [`sync`] | [`App::sync`] | The connection to intervals.icu |
//! | [`strava`] | [`App::strava`] | The connection to Strava |
//! | [`strava_post`] | [`App::strava_post`] | A ride on its way to Strava |
//! | [`ride_link`] | [`App::link_question`] | Whether a ride was a planned session |
//! | [`system`] | [`App::system`] | The data directory, the coach's connection |
//! | [`notices`] | [`App::notices`] | What went wrong in the background |
//!
//! What can be done about something in a state stands beside it as an
//! [`Offer`](offer::Offer).
//!
//! To add an area: a module with its state, a line in [`wire`]'s list of areas, a
//! `load` that makes it from the store with a line in `Core::refresh` saying what it
//! depends on, or a task that publishes it, and its commands as methods of [`App`]
//! and variants of [`Command`](command::Command).

mod anchor;
mod app;
mod bluetooth;
pub mod calendar;
pub mod coach;
pub mod command;
mod context;
pub mod course;
pub mod demo;
pub mod devices;
pub mod efforts;
mod error;
pub mod fitness;
pub mod follow;
pub mod found;
pub mod ftp_test;
pub mod gearing;
pub mod graphics;
pub mod home;
pub mod launch;
pub mod library;
pub mod look;
pub mod maps;
mod measure;
pub mod notices;
pub mod offer;
pub mod open_page;
pub mod open_plan;
mod plain;
pub mod plan;
pub mod plan_grid;
pub mod prepare;
pub mod preview;
mod private_file;
pub mod proposals;
pub mod race_setup;
mod reply;
pub mod review;
pub mod ride;
pub mod ride_link;
pub mod rider;
pub mod route_preview;
mod sentence;
mod service_state;
pub mod services;
pub mod settings;
mod starters;
pub mod strava;
pub mod strava_post;
pub mod sync;
pub mod system;
pub mod view;
mod week_load;
pub mod wire;
pub mod workout_editor;
pub mod worlds;

pub use app::{App, Clock, DeviceSource, Log, Options, RunningApp};
pub use coach_store::{DataDir, IdSource, counted_ids};
pub use context::CourseChoice;
pub use error::{AppError, Result};
pub use reply::{Reply, Watch};
pub use ride::thread::RideThread;
