#![allow(clippy::unwrap_used, clippy::panic)]

use GraphicsKind::{Dedicated, Integrated, Other};

use super::*;

fn card(kind: GraphicsKind, name: &str) -> Card {
    Card {
        kind,
        name: name.to_owned(),
        is_unusable: false,
    }
}

/// A computer: what each number gives. A number beyond the last gives `beyond`, as the
/// engine then takes a card of its own choice.
#[derive(Debug, Clone)]
struct Computer {
    cards: Vec<Card>,
    beyond: usize,
}

impl Computer {
    fn at(&self, number: u32) -> Card {
        let number = number as usize;
        let index = if number < self.cards.len() {
            number
        } else {
            self.beyond
        };
        self.cards[index].clone()
    }

    fn has(&self, kind: GraphicsKind) -> bool {
        self.cards.iter().any(|card| card.kind == kind)
    }
}

/// Every computer of up to four cards, each card of any kind, any one of them the engine's
/// own choice.
fn computers() -> Vec<Computer> {
    let kinds = [Integrated, Dedicated, Other];
    let mut lists: Vec<Vec<Card>> = vec![Vec::new()];
    let mut computers = Vec::new();
    for count in 0..NUMBERS {
        lists = lists
            .iter()
            .flat_map(|list| {
                kinds.map(|kind| {
                    let mut list = list.clone();
                    list.push(card(kind, &format!("card {count}")));
                    list
                })
            })
            .collect();
        for cards in &lists {
            for beyond in 0..cards.len() {
                let cards = cards.clone();
                computers.push(Computer { cards, beyond });
            }
        }
    }
    computers
}

/// Starts the app as the launcher does, on the number remembered, and again for as long as
/// it is asked to. Gives the card it stays on and how often it was started.
fn open_app(seen: &mut Seen, computer: &Computer, wanted: GraphicsKind) -> (Card, u32) {
    let mut number = seen.best(wanted).unwrap_or(0);
    for starts in 1..=MOST_RESTARTS + 1 {
        let card = computer.at(number);
        match seen.decide(wanted, number, card.clone(), true) {
            Some(next) => number = next,
            None => return (card, starts),
        }
    }
    unreachable!("started again and again: {computer:?}, {wanted:?}")
}

#[test]
fn the_card_is_found_wherever_it_is_and_no_start_is_wasted_the_second_time() {
    for computer in computers() {
        for wanted in [Integrated, Dedicated] {
            let mut seen = Seen::default();
            let (card, starts) = open_app(&mut seen, &computer, wanted);
            // Every number once, and back to the best of them.
            assert!(starts <= NUMBERS + 1, "{computer:?} {wanted:?}: {starts}");
            if computer.has(wanted) {
                assert_eq!(card.kind, wanted, "{computer:?}");
                assert!(!seen.is_missing(wanted), "{computer:?}");
            } else {
                assert!(seen.is_missing(wanted), "{computer:?} {wanted:?}");
                // It does not stay on what merely was tried last.
                if computer.has(Integrated) {
                    assert_eq!(card.kind, Integrated, "{computer:?}");
                }
            }
            let (again, starts) = open_app(&mut seen, &computer, wanted);
            assert_eq!(again.kind, card.kind, "{computer:?}");
            assert_eq!(starts, 1, "{computer:?} {wanted:?}");
        }
    }
}

/// Whatever was remembered of another computer, the app stops starting; of the same cards
/// in another order, it finds the card again.
#[test]
fn what_was_remembered_wrongly_does_no_harm() {
    let computers: Vec<_> = computers()
        .into_iter()
        .filter(|computer| computer.cards.len() <= 3)
        .collect();
    for before in &computers {
        for after in &computers {
            for wanted in [Integrated, Dedicated] {
                let mut seen = Seen::default();
                open_app(&mut seen, before, wanted);
                // `open_app` fails if it is started without end.
                let (card, _) = open_app(&mut seen, after, wanted);
                let is_reordered = before.cards.len() == after.cards.len()
                    && after.cards.iter().all(|card| before.cards.contains(card));
                if is_reordered && after.has(wanted) {
                    assert_eq!(card.kind, wanted, "{before:?} then {after:?}");
                }
            }
        }
    }
}

#[test]
fn a_reordered_list_is_looked_at_again() {
    let built_in = card(Integrated, "built in");
    let added = card(Dedicated, "added");
    let mut computer = Computer {
        cards: vec![built_in.clone(), added.clone()],
        beyond: 1,
    };
    let mut seen = Seen::default();
    assert_eq!(
        open_app(&mut seen, &computer, Dedicated),
        (added.clone(), 2)
    );
    computer.cards.reverse();
    assert_eq!(
        open_app(&mut seen, &computer, Dedicated),
        (added.clone(), 2)
    );
    assert_eq!(seen.number_of(Dedicated), Some(0));
    assert_eq!(open_app(&mut seen, &computer, Integrated), (built_in, 1));
}

#[test]
fn numbers_that_change_at_every_start_do_not_have_it_start_without_end() {
    let mut seen = Seen::default();
    let mut restarts = 0;
    for start in 0..100_u32 {
        // Another card, never the one wanted, whatever number is asked for.
        let one = card(Integrated, &format!("card {start}"));
        match seen.decide(Dedicated, 0, one, true) {
            Some(_) => restarts += 1,
            None => break,
        }
    }
    assert_eq!(restarts, MOST_RESTARTS);
}

#[test]
fn nobody_is_moved_who_may_not_be() {
    let mut seen = Seen::default();
    let next = seen.decide(Dedicated, 0, card(Integrated, "built in"), false);
    assert_eq!(next, None);
    assert_eq!(seen.cards.len(), 1, "what was seen is kept");
}

#[test]
fn a_number_that_fails_is_left_until_another_quality_is_chosen() {
    let built_in = card(Integrated, "built in");
    let mut seen = Seen::default();
    seen.recall("high", None);
    assert_eq!(seen.decide(Dedicated, 0, built_in.clone(), true), Some(1));
    // Nothing came up on 1: back on 0, the others are tried, and all of them fail.
    let mut number = 1;
    let mut starts = 0;
    loop {
        seen.recall("high", Some(number));
        match seen.decide(Dedicated, 0, built_in.clone(), true) {
            Some(next) => number = next,
            None => break,
        }
        starts += 1;
        assert!(starts < NUMBERS);
    }
    assert!(seen.is_missing(Dedicated));
    assert_eq!(seen.best(Dedicated), Some(0));
    seen.recall("high", None);
    assert_eq!(seen.decide(Dedicated, 0, built_in.clone(), true), None);
    // Chosen anew, they are tried again.
    seen.recall("medium", None);
    assert_eq!(seen.decide(Integrated, 0, built_in.clone(), true), None);
    seen.recall("high", None);
    assert_eq!(seen.decide(Dedicated, 0, built_in, true), Some(1));
}

/// Where the card of a number cannot be used by Vulkan, the engine draws with OpenGL on
/// what that has, and says no kind: the app moves to a card that works.
#[test]
fn a_card_the_engine_only_reaches_without_vulkan_is_left() {
    let built_in = card(Integrated, "built in");
    let mut seen = seen_of(&[(0, built_in.clone()), (1, card(Dedicated, "added"))]);
    let fallback = card(Other, "without Vulkan");
    assert_eq!(seen.decide(Dedicated, 1, fallback.clone(), true), Some(0));
    assert_eq!(seen.decide(Dedicated, 0, built_in.clone(), true), Some(2));
    assert_eq!(seen.decide(Dedicated, 2, fallback, true), Some(0));
    assert_eq!(seen.decide(Dedicated, 0, built_in, true), None);
    assert!(seen.is_missing(Dedicated));
}

fn running(card: GraphicsKind, can_move: bool) -> Running {
    let mut running = Running::default();
    running.is_on(card, can_move);
    running
}

fn seen_of(cards: &[(u32, Card)]) -> Seen {
    Seen {
        cards: cards.iter().cloned().collect(),
        restarts: 0,
        quality: String::new(),
    }
}

#[test]
fn a_change_of_card_waits_for_the_next_start_and_is_said() {
    let one = seen_of(&[(0, card(Integrated, "built in"))]);
    let mut on = running(Integrated, true);
    assert_eq!(
        (on.drawn("low", &one), on.note("low", &one)),
        ("low".into(), "")
    );
    assert_eq!(on.drawn("high", &one), "low", "what was drawn before");
    assert_eq!(
        on.note("high", &one),
        "Applies the next time you open Coach."
    );
    assert_eq!(on.drawn("medium", &one), "medium");

    let mut on = running(Dedicated, true);
    assert_eq!(on.drawn("high", &one), "high");
    assert_eq!(
        on.drawn("medium", &one),
        "high",
        "until the app starts again"
    );
    assert_eq!(
        on.note("medium", &one),
        "Applies the next time you open Coach."
    );
}

#[test]
fn high_is_never_drawn_on_the_way_to_its_card() {
    let none = Seen::default();
    let mut on = Running::default();
    assert_eq!(on.drawn("high", &none), "high", "nothing is known");
    assert_eq!(on.note("high", &none), "");
    on.is_on(Integrated, true);
    assert_eq!(on.drawn("high", &none), "medium");
}

#[test]
fn without_a_dedicated_card_high_is_drawn_and_said_to_be_slow() {
    let line = "No dedicated graphics card found. High may not run smoothly.";
    // Every number was tried: the next one gave the same card.
    let both = seen_of(&[
        (0, card(Integrated, "built in")),
        (1, card(Integrated, "built in")),
    ]);
    let mut on = running(Integrated, true);
    assert_eq!(
        (on.drawn("high", &both), on.note("high", &both)),
        ("high".into(), line)
    );
    assert_eq!(on.note("medium", &both), "");
    // And where the app cannot be moved.
    let none = Seen::default();
    let mut on = running(Integrated, false);
    assert_eq!(
        (on.drawn("high", &none), on.note("high", &none)),
        ("high".into(), line)
    );
    let mut on = running(Dedicated, false);
    assert_eq!(
        (on.drawn("low", &none), on.note("low", &none)),
        ("low".into(), "")
    );
    assert_eq!(on.note("high", &none), "");
}

#[test]
fn a_computer_with_only_a_dedicated_card_draws_medium_on_it() {
    let both = seen_of(&[(0, card(Dedicated, "added")), (1, card(Dedicated, "added"))]);
    let mut on = running(Dedicated, true);
    assert_eq!(
        (on.drawn("medium", &both), on.note("medium", &both)),
        ("medium".into(), "")
    );
}
