//! One race, told so that a person can read it.

use coach_core::race::result::RiderId;

use crate::Failure;
use crate::field::{all_kinds, hills, race, ride};
use crate::person::{Manner, Person};

/// Eleven bots of all kinds over two hills, and a person at 200 W with uneven pedalling.
pub fn tell(seed: u32) -> Result<(), Failure> {
    let bots = all_kinds();
    let names: Vec<String> = bots.iter().map(|bot| bot.name.clone()).collect();
    let name = |rider: RiderId| match rider {
        RiderId::Human => "YOU".to_owned(),
        RiderId::Bot(index) => names.get(index).cloned().unwrap_or_default(),
    };
    let time = |seconds: f64| format!("{:2}:{:04.1}", (seconds / 60.0) as u32, seconds % 60.0);

    let course = hills()?;
    let mut race = race(bots, &course, seed)?;
    let (mut told, mut next_km) = (0, 0.0);
    ride(
        &mut race,
        &mut Person::new(Manner::Noisy(205), seed),
        |race| {
            for event in &race.events()[told..] {
                let km = event.distance_m / 1000.0;
                println!(
                    "{}  {km:5.2} km  {:14} {:?}",
                    time(event.time_s),
                    name(event.rider),
                    event.kind
                );
            }
            told = race.events().len();
            let riders = race.riders();
            let Some(first) = riders.first() else { return };
            if first.ranked.distance_m < next_km * 1000.0 || first.ranked.time_s.is_some() {
                return;
            }
            next_km += 1.0;
            let groups: Vec<String> = race
                .groups()
                .iter()
                .map(|group| {
                    let gap = riders
                        .iter()
                        .find(|view| Some(&view.ranked.rider) == group.first());
                    let gap = gap.map_or(0.0, |view| view.gap_s);
                    let you = if group.contains(&RiderId::Human) {
                        " with you"
                    } else {
                        ""
                    };
                    format!("+{gap:.0} s: {}{you}", group.len())
                })
                .collect();
            println!(
                "{}  {:5.2} km  {:4.1} km/h  first {:14} {:3} W | {}",
                time(race.elapsed().as_secs_f64()),
                first.ranked.distance_m / 1000.0,
                first.speed * 3.6,
                name(first.ranked.rider),
                first.power.0,
                groups.join(", "),
            );
        },
    );
    println!("\nResult");
    for ranked in race.ranking() {
        let seconds = ranked.time_s.map_or_else(|| "not home".to_owned(), time);
        println!("{:2}. {:14} {seconds}", ranked.rank, name(ranked.rider));
    }
    Ok(())
}
