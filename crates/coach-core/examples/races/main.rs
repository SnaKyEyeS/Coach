//! Whether the races against bots are believable: many of them, in numbers.
//!
//! ```text
//! cargo run --release -p coach-core --example races                    all rows, 200 races each
//! cargo run --release -p coach-core --example races -- equal attack 50 some of them, 50 races
//! cargo run --release -p coach-core --example races -- equal width=3   on a lane of 3 m
//! cargo run --release -p coach-core --example races -- one 7           one race told, seed 7
//! cargo run --release -p coach-core --example races -- breaks          against Olds 1998
//! cargo run --release -p coach-core --example races -- speed           how long the computing takes
//! ```
//!
//! The rows, by name, are in [`ROWS`]. They do not depend on each other.

mod bodies;
mod breaks;
mod field;
mod one;
mod people;
mod person;
mod stops;
mod table;

type Failure = Box<dyn core::error::Error>;

/// Prints a row, or a few that belong together, of so many races.
type Row = fn(u32) -> Result<(), Failure>;

const ROWS: &[(&str, Row)] = &[
    ("equal", table::equal_bots),
    ("stronger", table::a_stronger_bot),
    ("much-stronger", table::a_much_stronger_bot),
    ("stronger-hills", table::a_stronger_bot_in_the_hills),
    ("attack20", table::a_lone_attack_on_twenty),
    ("attack12", table::a_lone_attack_on_twelve),
    ("sprinters-flat", table::sprinters_on_the_flat),
    ("sprinters-summit", table::sprinters_on_a_summit),
    ("group", table::a_group),
    ("rows5", table::starting_rows_of_five),
    ("rows12", table::starting_rows_of_twelve),
    ("company", table::company),
    ("alone", table::alone),
    ("crawl-few", people::few_crawl),
    ("crawl-some", people::some_crawl),
    ("crawl-many", people::many_crawl),
    ("stops-flat", stops::on_the_flat),
    ("stops-hills", stops::in_the_hills),
    ("bodies", bodies::through_one_another),
    ("long", table::a_long_race),
    ("160km", people::a_very_long_race),
    ("sensible", people::sensible),
    ("200w", people::steady_200),
    ("steady-people", people::steady),
];

fn main() -> Result<(), Failure> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let number = words.iter().find_map(|word| word.parse().ok());
    if let Some(width) = words.iter().find_map(|word| word.strip_prefix("width=")) {
        // Nobody else is there to set it.
        let _ = field::ROAD_WIDTH_M.set(width.parse()?);
    }
    match words.first().map(String::as_str) {
        Some("one") => return one::tell(number.unwrap_or(7)),
        Some("breaks") => return breaks::print(),
        Some("speed") => return table::speed(),
        _ => {}
    }
    let is_wanted = |name: &str| words.iter().any(|word| word == name);
    let is_any = ROWS.iter().any(|(name, _)| is_wanted(name));
    for (name, row) in ROWS {
        if !is_any || is_wanted(name) {
            row(number.unwrap_or(200))?;
        }
    }
    Ok(())
}
