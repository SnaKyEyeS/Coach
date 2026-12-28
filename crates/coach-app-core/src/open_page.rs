//! What the rider has open, for whoever is told of it: the coach, with each message.
//!
//! The core does not know which page is on the screen, so the interface names it and the id
//! of what is open there. Everything else comes from the states and the store: a page
//! says no name, and a name or an id that is not there is left out.

use coach_core::model::{Id, Ride};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::App;

/// The page that is on the screen, as the interface names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenPage {
    /// Its name: `home`, `calendar`, `plan`, ... One the core does not know says nothing.
    pub page: String,
    /// The id of what is open there, where the core cannot know it by itself: a ride.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// What that page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// The home page.
    Home,
    /// The calendar, at this month ("December 2026").
    Calendar(String),
    /// The list of plans.
    Plans,
    /// A plan at one of its weeks; none while it is being read.
    Plan(Option<PlanWeekShown>),
    /// The grid of a plan, by its name.
    PlanGrid(Option<String>),
    /// The library of workouts.
    Workouts,
    /// The editor of a workout, by the name typed; empty for one not yet named.
    WorkoutEditor(String),
    /// The page before a ride, by the name of what is chosen.
    BeforeRide(Option<String>),
    /// A ride, by its name and day.
    Ride(Option<(String, Date)>),
    /// The page about a ride that was cut off.
    Recover,
    /// The rider's figures.
    Rider,
    /// The devices.
    Devices,
    /// The settings.
    Settings,
}

/// A plan as its page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanWeekShown {
    /// Its name.
    pub name: String,
    /// The week shown, from 1.
    pub week: u16,
    /// Of how many.
    pub of_weeks: usize,
}

impl App {
    /// What the rider sees on `open`; none for a page the core does not know.
    pub async fn shown(&self, open: &OpenPage) -> Option<Shown> {
        Some(match open.page.as_str() {
            "home" => Shown::Home,
            "calendar" => Shown::Calendar(self.calendar().latest().month.clone()),
            "plans" => Shown::Plans,
            "plan" => Shown::Plan(
                self.core()
                    .states
                    .open_plan
                    .watch()
                    .latest()
                    .plan
                    .as_ref()
                    .map(|plan| PlanWeekShown {
                        name: plan.name.clone(),
                        week: plan.week.week,
                        of_weeks: plan.weeks.len(),
                    }),
            ),
            "plan_grid" => Shown::PlanGrid(
                self.core()
                    .states
                    .plan_grid
                    .watch()
                    .latest()
                    .grid
                    .as_ref()
                    .map(|grid| grid.name.clone()),
            ),
            "workouts" => Shown::Workouts,
            "workout_editor" => Shown::WorkoutEditor(
                self.workout_editor()
                    .latest()
                    .editor
                    .as_ref()
                    .map(|editor| editor.name.clone())
                    .unwrap_or_default(),
            ),
            "start" => Shown::BeforeRide(
                self.preparation()
                    .latest()
                    .ride
                    .as_ref()
                    .map(|ride| ride.title.clone()),
            ),
            "ride" => Shown::Ride(self.ride_shown(open.id.as_deref()).await),
            "recover" => Shown::Recover,
            "rider" => Shown::Rider,
            "devices" => Shown::Devices,
            "settings" => Shown::Settings,
            _ => return None,
        })
    }

    async fn ride_shown(&self, id: Option<&str>) -> Option<(String, Date)> {
        let id: Id<Ride> = id?.parse().ok()?;
        self.ride_name(id).await.ok()
    }
}
