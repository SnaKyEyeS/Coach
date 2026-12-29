//! What the rider has open, for whoever is told of it: the coach, with each message.
//!
//! The core does not know which page is on the screen, so the interface names it and the id
//! of what is open there. Everything else comes from the states and the store: a page
//! says no name, and a name or an id that is not there is left out.

use coach_core::model::{Id, Ride};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::view::format::day;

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
    /// The coach's page of the settings.
    CoachSettings,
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
            "coach_settings" => Shown::CoachSettings,
            _ => return None,
        })
    }

    /// What the rider may want to ask on `open`, at most three, in his words.
    pub async fn suggestions(&self, open: &OpenPage) -> Vec<String> {
        const WEEK: &str = "How was my week?";
        const NEW_GOAL: &str = "Plan a new goal";
        let home = || vec!["What should I ride today?", WEEK, NEW_GOAL];
        let shown = self.shown(open).await.unwrap_or(Shown::Home);
        let texts = match shown {
            Shown::Calendar(_) => vec![WEEK, "What should I ride tomorrow?"],
            Shown::Ride(_) => vec![
                "How did this ride go?",
                "Compare it with last week's",
                "What does it change for the plan?",
            ],
            Shown::Plan(_) | Shown::PlanGrid(_) => vec![
                "Is this plan still right for me?",
                "Make next week lighter",
                "I can't ride on some days",
            ],
            Shown::Plans => vec![NEW_GOAL, "Which plan suits me now?"],
            Shown::Workouts => vec!["Which workout should I ride today?", "Write me a workout"],
            _ => home(),
        };
        let mut texts: Vec<String> = texts.into_iter().map(str::to_owned).collect();
        // The nearest goal of a followed plan.
        if matches!(shown, Shown::Calendar(_))
            && let Some(goal) = self.plan().latest().goals.first()
        {
            texts.push(format!("Am I on track for {}?", day(goal.goal_date)));
        }
        texts
    }

    async fn ride_shown(&self, id: Option<&str>) -> Option<(String, Date)> {
        let id: Id<Ride> = id?.parse().ok()?;
        self.ride_name(id).await.ok()
    }
}
