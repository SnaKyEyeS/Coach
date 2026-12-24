//! Breakaways against what Olds worked out: "The mathematics of breaking away and chasing in
//! cycling", Eur J Appl Physiol 77:492-497, 1998, doi 10.1007/s004210050365.
//!
//! His riders are equal, ride in one line with gaps of 0.5 m and share the work, and nobody
//! holds back. So does this: it is a calculation with the shelter and the physics that the
//! races use, not a race. The last part is what bots do of it.

use coach_core::physics::RidingParameters;
use coach_core::race::plan::Style;
use coach_core::race::shelter::{BICYCLE_LENGTH, Place, drag_share};
use coach_core::units::GradePercent;

use crate::Failure;
use crate::field::{Human, bots, flat, race, ride};

/// What everybody gives, in watts.
const POWER: f64 = 260.0;

/// The mean share of the drag in a line of so many riders who take turns.
fn mean_share(riders: u32) -> f64 {
    let place = |rank: u32| Place {
        along_m: -f64::from(rank) * (BICYCLE_LENGTH + 0.5),
        aside_m: 0.0,
    };
    let line: Vec<Place> = (0..riders).map(place).collect();
    line.iter().map(|me| drag_share(*me, &line)).sum::<f64>() / f64::from(riders)
}

/// The speed of a line of so many, in m/s.
fn speed(riders: u32, gradient: f32) -> f64 {
    RidingParameters::default().steady_speed(POWER, GradePercent(gradient), mean_share(riders))
}

/// The lead with which so many just reach the line before the chase, in metres.
fn critical_lead(break_of: u32, chase_of: u32, metres_left: f64, gradient: f32) -> f64 {
    metres_left * (speed(chase_of, gradient) / speed(break_of, gradient) - 1.0)
}

pub fn print() -> Result<(), Failure> {
    println!("Lead that just survives, in m. Everybody gives {POWER} W and shares the work.\n");
    println!("{:46} {:>5} {:>5} {:>5} {:>5}", "Breakaway of", 2, 3, 5, 10);
    let leads = |chase, metres, gradient| {
        [2, 3, 5, 10].map(|riders| critical_lead(riders, chase, metres, gradient))
    };
    let row = |what: &str, leads: [f64; 4]| {
        let leads = leads.map(|lead| format!("{lead:5.0}")).join(" ");
        println!("{what:46} {leads}");
    };
    println!(
        "{:46} {:>5} {:>5} {:>5} {:>5}",
        "Olds, 20 km left, flat, chase of 10", 1350, 850, 350, 0
    );
    row("Here, the same", leads(10, 20_000.0, 0.0));
    row("Here, 10 km left", leads(10, 10_000.0, 0.0));
    row(
        "Here, chase of 20 (Olds for 5: 600)",
        leads(20, 20_000.0, 0.0),
    );
    row("Here, 3 % uphill", leads(10, 20_000.0, 3.0));

    println!("\nFaster than one alone, in %, at the same power (Olds: 5 riders 13, 10 riders 15)");
    for riders in [2, 3, 5, 10, 20] {
        println!(
            "{riders:3} riders: {:4.1}, with {:.2} of the drag on average",
            100.0 * (speed(riders, 0.0) / speed(1, 0.0) - 1.0),
            mean_share(riders)
        );
    }

    println!(
        "\nSteady bots by themselves over 20 km flat, mean of 5 races, from the start to the line"
    );
    for riders in [1, 2, 3, 5, 10, 20] {
        let mut seconds = 0.0;
        for seed in 0..5 {
            let mut race = race(bots(riders, 100.0, Style::Steady), &flat(20_000.0)?, seed)?;
            ride(&mut race, Human::Absent, |_| {});
            let first = race.ranking().first().and_then(|first| first.time_s);
            seconds += first.unwrap_or(f64::NAN) / 5.0;
        }
        println!("{riders:3} bots: {:.1} km/h", 72_000.0 / seconds);
    }
    Ok(())
}
