//! Whether the races against bots are believable: many of them, in numbers.
//!
//! ```text
//! cargo run --release -p coach-core --example races             the table, a few minutes
//! cargo run --release -p coach-core --example races -- 50       with 50 races for each row
//! cargo run --release -p coach-core --example races -- one 7    one race told, with seed 7
//! cargo run --release -p coach-core --example races -- breaks   breakaways against Olds 1998
//! cargo run --release -p coach-core --example races -- bots     only the rows without a person
//! cargo run --release -p coach-core --example races -- stronger only those with a stronger bot
//! cargo run --release -p coach-core --example races -- attack   only those with a lone attack
//! cargo run --release -p coach-core --example races -- people   only those with one
//! cargo run --release -p coach-core --example races -- speed    how long the computing takes
//! ```

mod breaks;
mod field;
mod one;
mod table;

type Failure = Box<dyn core::error::Error>;

fn main() -> Result<(), Failure> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize| words.get(index).and_then(|word| word.parse().ok());
    match words.first().map(String::as_str) {
        Some("one") => one::tell(number(1).unwrap_or(7)),
        Some("breaks") => breaks::print(),
        Some("bots") => table::print(number(1).unwrap_or(200)),
        Some("stronger") => table::a_stronger_bot(number(1).unwrap_or(200)),
        Some("attack") => table::a_lone_attack(number(1).unwrap_or(200)),
        Some("people") => table::people(number(1).unwrap_or(50)),
        Some("speed") => table::speed(),
        _ => {
            table::print(number(0).unwrap_or(200))?;
            table::people(number(0).unwrap_or(200).min(50))
        }
    }
}
