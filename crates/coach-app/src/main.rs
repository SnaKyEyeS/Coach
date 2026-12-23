//! Coach: the graphical front end, for now riding a simulated workout.

mod args;
mod chart;
mod feed;
mod fonts;
mod format;
mod profile;
mod sim;
mod theme;
mod ui;
mod view_model;
mod zone_scale;

use std::process::ExitCode;

use gpui::{App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};

use crate::args::{Args, Invocation, USAGE};
use crate::sim::Simulator;
use crate::theme::{Mode, Theme};
use crate::ui::ride_screen::{self, RideScreen};

const TITLE: &str = "Coach";

fn main() -> ExitCode {
    match args::parse(std::env::args().skip(1)) {
        Ok(Invocation::Run(args)) => match Simulator::new(args.speed, args.course) {
            Ok(mut ride) => {
                ride.fast_forward(args.at);
                run(args, ride);
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("coach-app: cannot simulate a ride: {error}");
                ExitCode::FAILURE
            }
        },
        Ok(Invocation::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run(args: Args, ride: Simulator) {
    gpui_platform::application().run(move |cx: &mut App| {
        if let Err(error) = open(args, ride, cx) {
            eprintln!("coach-app: cannot start: {error:#}");
            cx.quit();
        }
    });
}

fn open(args: Args, ride: Simulator, cx: &mut App) -> gpui::Result<()> {
    fonts::load(cx)?;
    let system = Mode::of_appearance(cx.window_appearance());
    cx.set_global(Theme::of(args.theme.unwrap_or(system)));
    ride_screen::bind_keys(cx);
    cx.on_window_closed(|cx, _| cx.quit()).detach();

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1440.0), px(900.0)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            ..Default::default()
        }),
        window_min_size: Some(size(px(800.0), px(560.0))),
        app_id: Some("coach".to_owned()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let screen = cx.new(|cx| RideScreen::new(Box::new(ride), args.theme, window, cx));
        let weak = screen.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |screen, cx| screen.ask_to_quit(cx))
                .unwrap_or(true)
        });
        screen
    });
    cx.spawn(async move |cx| {
        if let Err(error) = opened.await {
            eprintln!("coach-app: cannot open the window: {error:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.activate(true);
    Ok(())
}
