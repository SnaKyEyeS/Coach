//! The ride screen: holds the data feed, redraws when it changes, and turns
//! keys into ride commands.

use std::time::{Duration, Instant};

use coach_session::{RideCommand, RideSnapshot};
use gpui::{
    App, Context, FocusHandle, Focusable, IntoElement, KeyBinding, Render, Subscription, Task,
    Window, actions, div, prelude::*,
};

use super::live_chart::{ChartCache, LiveChart};
use super::metrics::{hero_metrics, secondary_metrics};
use super::quit_dialog::QuitDialog;
use super::status_bar::StatusBar;
use super::step_header::StepHeader;
use super::top_bar::TopBar;
use super::workout_strip::WorkoutStrip;
use super::zone_bar::ZoneBar;
use crate::feed::RideFeed;
use crate::theme::{ActiveTheme, FONT, Mode, Theme, rem_size, space};
use crate::view_model::{Arrangement, QuitStep, arrangement, request_quit};
use crate::zone_scale::{FRAME, Glide, position};

/// How often the feed is polled.
const REFRESH: Duration = Duration::from_millis(100);
const CONTEXT: &str = "RideScreen";

actions!(
    coach,
    [
        TogglePause,
        IntensityUp,
        IntensityDown,
        SkipStep,
        ToggleFullScreen,
        ToggleTheme,
        Quit,
        Escape,
        Confirm
    ]
);

/// Registers the keys of the ride screen.
pub fn bind_keys(cx: &mut App) {
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("space", TogglePause, context),
        KeyBinding::new("up", IntensityUp, context),
        KeyBinding::new("right", IntensityUp, context),
        KeyBinding::new("down", IntensityDown, context),
        KeyBinding::new("left", IntensityDown, context),
        KeyBinding::new("n", SkipStep, context),
        KeyBinding::new("f", ToggleFullScreen, context),
        KeyBinding::new("t", ToggleTheme, context),
        KeyBinding::new("q", Quit, context),
        KeyBinding::new("escape", Escape, context),
        KeyBinding::new("enter", Confirm, context),
    ]);
}

/// The zone bar across the whole screen, under the big numbers.
fn zone_row(bar: ZoneBar, cx: &App) -> gpui::Div {
    div()
        .px(space::LG)
        .py(space::SM)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(bar)
}

/// Where the zone bar's needle should be for this snapshot.
fn needle_target(snapshot: &RideSnapshot) -> f32 {
    snapshot
        .power_3s
        .map_or(0.0, |watts| position(watts, snapshot.ftp))
}

/// The root view.
pub struct RideScreen {
    feed: Box<dyn RideFeed>,
    snapshot: RideSnapshot,
    confirming_quit: bool,
    chart: ChartCache,
    focus: FocusHandle,
    last_tick: Instant,
    /// The zone bar's needle.
    needle: Glide,
    /// Redraws while the needle glides; dropping it stops the previous glide.
    glide_frames: Option<Task<()>>,
    /// Theme the rider chose; `None` follows the system.
    chosen_theme: Option<Mode>,
    _ticker: Task<()>,
    _appearance: Subscription,
}

impl RideScreen {
    /// A screen showing what `feed` reports.
    pub fn new(
        feed: Box<dyn RideFeed>,
        chosen_theme: Option<Mode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH).await;
                if this.update(cx, Self::tick).is_err() {
                    break;
                }
            }
        });
        let appearance = cx.observe_window_appearance(window, Self::follow_system);
        let snapshot = feed.snapshot();
        Self {
            needle: Glide::at(needle_target(&snapshot), Instant::now()),
            glide_frames: None,
            chosen_theme,
            _appearance: appearance,
            snapshot,
            feed,
            confirming_quit: false,
            chart: ChartCache::default(),
            focus,
            last_tick: Instant::now(),
            _ticker: ticker,
        }
    }

    /// Takes the system's theme, unless the rider chose one.
    fn follow_system(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chosen_theme.is_none() {
            Self::apply(Mode::of_appearance(window.appearance()), cx);
        }
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, _: &mut Window, cx: &mut Context<Self>) {
        let mode = cx.theme().mode.toggled();
        self.chosen_theme = Some(mode);
        Self::apply(mode, cx);
    }

    fn apply(mode: Mode, cx: &mut Context<Self>) {
        cx.set_global(Theme::of(mode));
        cx.notify();
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.feed.advance(now - self.last_tick);
        self.last_tick = now;
        self.refresh(cx);
    }

    /// Redraws at [`FRAME`] intervals until the needle is at rest.
    fn animate(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                let moving = this.update(cx, |screen, cx| {
                    cx.notify();
                    screen.needle.is_moving(Instant::now())
                });
                if !matches!(moving, Ok(true)) {
                    break;
                }
            }
        })
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.feed.snapshot();
        if snapshot != self.snapshot {
            if self.needle.aim(needle_target(&snapshot), Instant::now()) {
                self.glide_frames = Some(Self::animate(cx));
            }
            self.snapshot = snapshot;
            cx.notify();
        }
    }

    fn send(&mut self, command: RideCommand, cx: &mut Context<Self>) {
        // The dialog is modal: the ride takes no command behind it.
        if !self.confirming_quit {
            self.feed.command(command);
            self.refresh(cx);
        }
    }

    /// Handles a wish to leave. Returns `true` when the app should quit now.
    pub fn ask_to_quit(&mut self, cx: &mut Context<Self>) -> bool {
        match request_quit(self.snapshot.is_in_progress(), self.confirming_quit) {
            QuitStep::Quit => true,
            QuitStep::Ask => {
                self.confirming_quit = true;
                cx.notify();
                false
            }
        }
    }

    fn quit(&mut self, _: &Quit, _: &mut Window, cx: &mut Context<Self>) {
        if self.ask_to_quit(cx) {
            cx.quit();
        }
    }

    fn escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirming_quit {
            self.confirming_quit = false;
            cx.notify();
        } else {
            self.quit(&Quit, window, cx);
        }
    }

    fn confirm(&mut self, _: &Confirm, _: &mut Window, cx: &mut Context<Self>) {
        if self.confirming_quit {
            cx.quit();
        }
    }
}

impl Focusable for RideScreen {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for RideScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let layout = arrangement(f32::from(viewport.width), f32::from(viewport.height));
        window.set_rem_size(rem_size(viewport, layout));
        let now = Instant::now();
        let theme = cx.theme().clone();
        let snapshot = &self.snapshot;
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &TogglePause, _, cx| {
                this.send(RideCommand::TogglePause, cx);
            }))
            .on_action(cx.listener(|this, _: &IntensityUp, _, cx| {
                this.send(RideCommand::AdjustIntensity(1), cx);
            }))
            .on_action(cx.listener(|this, _: &IntensityDown, _, cx| {
                this.send(RideCommand::AdjustIntensity(-1), cx);
            }))
            .on_action(cx.listener(|this, _: &SkipStep, _, cx| {
                this.send(RideCommand::SkipStep, cx);
            }))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, window, _| {
                window.toggle_fullscreen();
            }))
            .on_action(cx.listener(Self::toggle_theme))
            .on_action(cx.listener(Self::quit))
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(Self::confirm))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(FONT)
            .child(TopBar::new(snapshot))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(StepHeader::new(snapshot))
                    .child(WorkoutStrip::new(snapshot))
                    .child(hero_metrics(snapshot, layout, cx))
                    .child(zone_row(ZoneBar::new(snapshot, self.needle.value(now)), cx))
                    .child(secondary_metrics(snapshot, layout, cx))
                    .child(LiveChart::new(snapshot, &self.chart)),
            )
            .child(StatusBar::new(snapshot).key_hints(layout == Arrangement::Wide))
            .when(self.confirming_quit, |screen| screen.child(QuitDialog))
    }
}
