//! What a scene is made of. Every dimension is a list, and a scene is one entry of each.

use coach_core::sample::Capability;
use coach_devices::transport::sim::{PEDALS, TRAINER};
use coach_session::RideCommand;

/// Something that somebody or something does.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    /// The rider presses a key.
    Press(RideCommand),
    /// His legs stand still; the wheel runs on.
    Rest,
    /// He pedals as he always does.
    Ride,
    /// He turns the cranks at this cadence at most, and gives these few watts.
    Soft(f64, f64),
    /// He pushes with so many watts.
    Push(f64),
    /// The sensors count this cadence, whatever he does; none for the true one.
    Count(Option<f64>),
    /// A device no longer tells this, or does so again.
    Hush(&'static str, Capability, bool),
    /// Neither the trainer nor the pedals tell anything, or they do again.
    Silent(bool),
    /// The link to the trainer drops, and does not come back until [`Do::Back`]. It holds nothing
    /// then: on its return that is the harder case.
    Drop,
    /// The trainer can be reached again.
    Back,
    /// Another app takes the trainer, and lets go of what it held. The trainer may say so.
    Take { says: bool },
    /// While it has it, it takes it back so long after each time that Coach got it, in seconds;
    /// without that Coach is refused.
    FightsBack(f64),
    /// The other app is closed.
    LetGo,
    /// The next order is refused.
    Refuse,
    /// The next so many orders are not answered.
    Ignore(u32),
    /// The trainer takes so many seconds to answer.
    Late(f64),
    /// The rider ahead swings off: the shelter is gone within 0.7 s. In a race that is up to the
    /// others.
    LoseTheWheel,
}

/// What happens, and how many seconds after its beginning.
pub type Timeline = Vec<(f64, Do)>;

/// Something that happens in a scene.
#[derive(Debug, Clone)]
pub struct Event {
    pub name: &'static str,
    pub timeline: Timeline,
}

/// All that can happen. **A new event is one line here**, and it meets every other one, on every
/// road, for every rider and trainer. After the last moment of a scene all is well again by
/// itself: he rides on, everything tells, nobody else has the trainer.
#[must_use]
pub fn events() -> Vec<Event> {
    use Capability::{Cadence, Power, Speed};
    use Do::*;
    use RideCommand::{Pause, Resume, Shift, SkipStep};
    let press = |command: &RideCommand| Press(command.clone());
    let (pause, resume) = (press(&Pause), press(&Resume));
    let (p, r) = (|| pause.clone(), || resume.clone());
    let shift = |by| Press(Shift(by));
    let cadence = |quiet| [TRAINER, PEDALS].map(|name| (0.0, Hush(name, Cadence, quiet)));
    let no_cadence = |seconds| {
        let again = cadence(false).map(|(_, end)| (seconds, end));
        [cadence(true), again].concat()
    };
    let first = |rpm| {
        let counts = (4.0, Count(Some(rpm)));
        vec![(0.0, Rest), counts, (4.0, Ride), (6.0, Count(None))]
    };
    let soft = |rpm, watts, seconds| vec![(0.0, Soft(rpm, watts)), (seconds, Ride)];
    let taken = |seconds| vec![(0.0, Take { says: true }), (seconds, LetGo)];
    let silent = |seconds| vec![(0.0, Silent(true)), (seconds, Silent(false))];
    let lost = |seconds| vec![(0.0, Drop), (seconds, Back)];
    let late = |by, seconds| vec![(0.0, Late(by)), (seconds, Late(0.02))];
    [
        ("nothing", vec![]),
        // The rider's keys.
        (
            "pause 3 s, rests",
            vec![(0.0, p()), (0.0, Rest), (3.0, r()), (3.0, Ride)],
        ),
        (
            "pause 10 s, rests",
            vec![(0.0, p()), (0.0, Rest), (10.0, r()), (10.0, Ride)],
        ),
        ("pause 2 s, legs go on", vec![(0.0, p()), (2.0, r())]),
        (
            "pause, 4 gears up in it",
            vec![
                (0.0, p()),
                (0.0, Rest),
                (2.0, shift(4)),
                (4.0, r()),
                (4.0, Ride),
            ],
        ),
        (
            "paused three times in 4 s",
            vec![
                (0.0, p()),
                (0.7, r()),
                (1.5, p()),
                (2.2, r()),
                (3.0, p()),
                (3.8, r()),
            ],
        ),
        (
            "resumes, legs still rest 1 s",
            vec![(0.0, p()), (0.0, Rest), (5.0, r()), (6.0, Ride)],
        ),
        ("one gear up", vec![(0.0, shift(1))]),
        ("four gears up", vec![(0.0, shift(4))]),
        (
            "four down, four up",
            vec![(0.0, shift(-4)), (1.0, shift(4))],
        ),
        ("the next step", vec![(0.0, Press(SkipStep))]),
        // His legs.
        ("rests 1 s", vec![(0.0, Rest), (1.0, Ride)]),
        ("rests 2 s", vec![(0.0, Rest), (2.0, Ride)]),
        ("rests 4 s", vec![(0.0, Rest), (4.0, Ride)]),
        (
            "rests 9 s: it pauses by itself",
            vec![(0.0, Rest), (9.0, Ride)],
        ),
        ("first cadence 4 rpm", first(4.0)),
        ("first cadence 20 rpm", first(20.0)),
        ("first cadence 45 rpm", first(45.0)),
        ("first cadence 49 rpm", first(49.0)),
        ("first cadence 50 rpm", first(50.0)),
        ("first cadence 65 rpm", first(65.0)),
        ("soft, 40 rpm, 4 W, 6 s", soft(40.0, 4.0, 6.0)),
        ("soft, 60 rpm, 20 W, 6 s", soft(60.0, 20.0, 6.0)),
        // As close below the 50 W from which he counts as pushing as the noise of a meter allows.
        ("soft, 60 rpm, 43 W, 6 s", soft(60.0, 43.0, 6.0)),
        ("soft, 75 rpm, 43 W, 6 s", soft(75.0, 43.0, 6.0)),
        (
            "eases off to 55 W, 6 s",
            vec![(0.0, Push(55.0)), (6.0, Ride)],
        ),
        (
            "soft every 1.5 s",
            (0..4)
                .flat_map(|n| {
                    let at = f64::from(n) * 3.0;
                    [(at, Soft(50.0, 5.0)), (at + 1.5, Ride)]
                })
                .collect(),
        ),
        ("sprints 6 s", vec![(0.0, Push(650.0)), (6.0, Ride)]),
        (
            "sprints 6 s, then a pause",
            vec![
                (0.0, Push(650.0)),
                (6.0, p()),
                (6.0, Rest),
                (10.0, r()),
                (10.0, Ride),
            ],
        ),
        // What is told.
        (
            "pedals silent 3.5 s",
            vec![
                (0.0, Hush(PEDALS, Power, true)),
                (3.5, Hush(PEDALS, Power, false)),
            ],
        ),
        (
            "pedals silent 8 s",
            vec![
                (0.0, Hush(PEDALS, Power, true)),
                (8.0, Hush(PEDALS, Power, false)),
            ],
        ),
        ("cadence silent 7 s", no_cadence(7.0)),
        (
            "speed silent 7 s",
            vec![
                (0.0, Hush(TRAINER, Speed, true)),
                (7.0, Hush(TRAINER, Speed, false)),
            ],
        ),
        ("all silent 0.5 s", silent(0.5)),
        ("all silent 1.5 s", silent(1.5)),
        ("all silent 3.5 s", silent(3.5)),
        ("all silent 5 s", silent(5.0)),
        ("all silent 9 s", silent(9.0)),
        (
            "soft and all silent, 5 s",
            vec![
                (0.0, Soft(60.0, 20.0)),
                (0.5, Silent(true)),
                (5.5, Silent(false)),
                (6.5, Ride),
            ],
        ),
        // The trainer's link and its other friends.
        ("link lost 0.5 s", lost(0.5)),
        ("link lost 6 s", lost(6.0)),
        (
            "link lost 15 s, he rests",
            vec![(0.0, Drop), (1.0, Rest), (15.0, Back), (18.0, Ride)],
        ),
        (
            "link lost, slow to tell its speed",
            vec![
                (0.0, Drop),
                (0.0, Hush(TRAINER, Speed, true)),
                (3.0, Back),
                (4.9, Hush(TRAINER, Speed, false)),
            ],
        ),
        (
            "link lost in a pause",
            vec![
                (0.0, p()),
                (0.0, Rest),
                (1.0, Drop),
                (3.0, Back),
                (5.0, r()),
                (5.0, Ride),
            ],
        ),
        ("taken 1 s", taken(1.0)),
        ("taken 12 s", taken(12.0)),
        (
            "taken 12 s, he rests",
            vec![
                (0.0, Take { says: true }),
                (0.5, Rest),
                (12.0, LetGo),
                (13.0, Ride),
            ],
        ),
        (
            "taken 12 s, in a pause",
            vec![
                (0.0, p()),
                (0.0, Rest),
                (1.0, Take { says: true }),
                (4.0, r()),
                (4.0, Ride),
                (13.0, LetGo),
            ],
        ),
        ("taken 60 s", taken(60.0)),
        (
            "taken 12 s without a word",
            vec![(0.0, Take { says: false }), (12.0, LetGo)],
        ),
        (
            "taken back each time, 30 s",
            vec![
                (0.0, Take { says: true }),
                (0.0, FightsBack(0.3)),
                (30.0, LetGo),
            ],
        ),
        (
            "taken, and the link drops",
            vec![
                (0.0, Take { says: true }),
                (3.0, Drop),
                (5.0, Back),
                (30.0, LetGo),
            ],
        ),
        (
            "taken, he pauses 20 s",
            vec![
                (0.0, Take { says: true }),
                (1.0, p()),
                (1.0, Rest),
                (21.0, r()),
                (21.0, Ride),
                (25.0, LetGo),
            ],
        ),
        // Its answers.
        ("an order is refused", vec![(0.0, Refuse)]),
        (
            "refused, then taken 1 s",
            vec![(0.0, Refuse), (1.0, Take { says: true }), (2.0, LetGo)],
        ),
        ("two orders unanswered", vec![(0.0, Ignore(2))]),
        ("answers after 0.6 s, for 12 s", late(0.6, 12.0)),
        ("answers after 1.5 s, for 12 s", late(1.5, 12.0)),
        // The road.
        ("a wheel is lost", vec![(0.0, LoseTheWheel)]),
    ]
    .into_iter()
    .map(|(name, timeline)| Event { name, timeline })
    .collect()
}

/// What decides on the load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A step of a workout with a power target.
    Erg,
    /// A step without one, in virtual gears, along a course.
    FreeStep,
    /// A free ride.
    Virtual,
    Real,
    /// A race on such a road, with a shelter that changes all the time.
    RaceVirtual,
    RaceReal,
}

impl Kind {
    pub const ALL: [Self; 7] = [
        Self::Virtual,
        // Twice: on a trainer with one sprocket it is every ride.
        Self::Virtual,
        Self::Real,
        Self::Erg,
        Self::FreeStep,
        Self::RaceVirtual,
        Self::RaceReal,
    ];

    #[must_use]
    pub fn has_gears(self) -> bool {
        matches!(self, Self::Virtual | Self::FreeStep | Self::RaceVirtual)
    }
}

/// A slope that becomes another, in percent.
pub const ROADS: [(f32, f32); 7] = [
    (0.0, 0.0),
    (0.0, 6.0),
    (-6.0, 0.0),
    (-6.0, 6.0),
    (6.0, 6.0),
    (4.0, 12.0),
    (-10.0, -2.0),
];

/// What he gives, and what he does about his gears.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rider {
    pub name: &'static str,
    pub watts: f64,
    /// He stays in the gear that is so many above the first one. Else he shifts to keep his
    /// cadence.
    pub stays: Option<i8>,
    /// He gives up to those watts, whatever it takes to turn at some 85 rpm, and that wanders by two or
    /// three as a person's does. Else he gives those watts, whatever his legs do.
    pub is_a_person: bool,
}

const fn rider(name: &'static str, watts: f64, stays: Option<i8>) -> Rider {
    Rider {
        name,
        watts,
        stays,
        is_a_person: false,
    }
}

pub const RIDERS: [Rider; 6] = [
    rider("150 W", 150.0, None),
    rider("250 W", 250.0, None),
    rider("550 W", 550.0, None),
    rider("250 W, hard gear", 250.0, Some(4)),
    rider("230 W, hardest gear", 230.0, Some(20)),
    Rider {
        is_a_person: true,
        ..rider("a person, up to 350 W", 350.0, None)
    },
];

/// What the bicycle on the trainer makes of a turn of the cranks, in metres, where the trainer's one
/// gear is ridden: 50 teeth on 14 as the app takes it, 30 on 28, 30 on 14, 34, 36, 40, 52 and 56 on 14, 56
/// on 11.
pub const DEVELOPMENTS: [f64; 12] = [
    USUAL_DEVELOPMENT,
    USUAL_DEVELOPMENT,
    USUAL_DEVELOPMENT,
    USUAL_DEVELOPMENT,
    2.3,
    4.5,
    5.1,
    5.4,
    6.0,
    7.8,
    8.4,
    10.7,
];
pub const USUAL_DEVELOPMENT: f64 = 7.5;

/// What the brake makes of the road that it is told: so many times its force, and that with a delay
/// of so many seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brake {
    pub times: f64,
    pub lag: f64,
}

const fn brake(times: f64, lag: f64) -> Brake {
    Brake { times, lag }
}

pub const BRAKES: [Brake; 8] = [
    brake(1.0, 0.7),
    brake(1.0, 0.7),
    brake(1.0, 0.7),
    brake(0.75, 0.7),
    brake(0.9, 0.3),
    brake(1.0, 1.2),
    brake(1.1, 0.7),
    brake(1.3, 0.7),
];

/// What the trainer tells of its speed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tells {
    Its,
    Nothing,
    /// That it stands.
    Zero,
    /// That it turns at 2 m/s.
    Two,
    /// So many times its own.
    Times(f64),
    /// Its own of so many seconds ago.
    Late(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trainer {
    pub name: &'static str,
    pub tells: Tells,
    /// As felt at the speed of its wheel, in kg. The app takes every one for a KICKR CORE 2 with 62.
    pub flywheel: f64,
}

const fn trainer(name: &'static str, tells: Tells, flywheel: f64) -> Trainer {
    Trainer {
        name,
        tells,
        flywheel,
    }
}

/// The owner's, and those of others: nobody has measured any. A light direct drive (a Van Rysel
/// D500 weighs 13.6 kg, all in) may come to 5 to 20 kg, and what it tells of its speed is not
/// known.
pub const TRAINERS: [Trainer; 16] = [
    trainer("62 kg", Tells::Its, 62.0),
    trainer("35 kg", Tells::Its, 35.0),
    trainer("20 kg", Tells::Its, 20.0),
    trainer("10 kg", Tells::Its, 10.0),
    trainer("5 kg", Tells::Its, 5.0),
    trainer("150 kg", Tells::Its, 150.0),
    trainer("62 kg, tells nothing", Tells::Nothing, 62.0),
    trainer("20 kg, tells nothing", Tells::Nothing, 20.0),
    trainer("10 kg, tells nothing", Tells::Nothing, 10.0),
    trainer("5 kg, tells nothing", Tells::Nothing, 5.0),
    trainer("62 kg, tells 0", Tells::Zero, 62.0),
    trainer("10 kg, tells 0", Tells::Zero, 10.0),
    trainer("10 kg, tells 2 m/s", Tells::Two, 10.0),
    trainer("10 kg, tells 0.6 of it", Tells::Times(0.6), 10.0),
    trainer("62 kg, tells it 1 s late", Tells::Late(1), 62.0),
    trainer("15 kg, tells it 2 s late", Tells::Late(2), 15.0),
];

/// In which moment of the ride it happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// He has ridden for a while.
    Steady,
    /// He has just begun, on a wheel that he had turned before.
    JustBegun,
    /// The same, and the wheel has stood for minutes.
    FromAStandstill,
    /// The same, and another app has had the trainer since before the session, for 12 s more.
    TakenBeforeTheSession,
    /// Since the session began.
    TakenBeforeTheRide,
}

pub const OPENINGS: [Opening; 6] = [
    Opening::Steady,
    Opening::Steady,
    Opening::Steady,
    Opening::JustBegun,
    Opening::TakenBeforeTheSession,
    Opening::TakenBeforeTheRide,
];

/// Seconds from the change of slope to the first event, and from that to the second.
pub const AFTER_THE_ROAD: [f64; 7] = [-3.0, -1.0, 0.0, 0.5, 1.5, 3.0, 5.0];
pub const APART: [f64; 6] = [0.0, 0.1, 0.6, 1.0, 2.0, 3.0];
/// When in the second between two readings all of it happens.
pub const PHASES: [f64; 5] = [0.05, 0.25, 0.45, 0.65, 0.85];

#[derive(Debug, Clone)]
pub struct Scene {
    pub kind: Kind,
    pub road: (f32, f32),
    pub rider: Rider,
    pub trainer: Trainer,
    /// Its one gear, if that is what is ridden.
    pub development: f64,
    pub brake: Brake,
    pub opening: Opening,
    pub first: Event,
    pub second: Event,
    pub after_the_road: f64,
    pub apart: f64,
    pub phase: f64,
    /// Instead of those two: many, one after the other, each so many seconds after the beginning,
    /// over the hills of [`hills`].
    pub chain: Vec<(f64, Event)>,
    /// So many seconds he rides on at least when all is well again.
    pub rides_on: f64,
}

/// Usually, and at most, if the load is not back by then. It has to be: the control waits for up to
/// half a minute before it asks another app's trainer once more.
const RIDES_ON: f64 = 30.0;
pub const RIDES_ON_AT_MOST: f64 = 90.0;

/// Stretches of a road that is never level for long, in metres and percent, as in the worlds: up to
/// 14 %, and down as steep.
#[must_use]
pub fn hills(seed: u64) -> Vec<(f64, f32)> {
    const SLOPES: [f32; 14] = [
        0.0, 6.0, -5.0, 2.0, 9.0, -8.0, 0.0, -3.0, 14.0, -12.0, 4.0, -6.0, 12.0, -1.0,
    ];
    let mut chance = Chance(seed);
    let mut slopes = Deck::new(SLOPES);
    let begin = (300.0, 0.0);
    let more = (0..60).map(|_| {
        let metres = 80.0 + 40.0 * chance.below(9) as f64;
        (metres, slopes.deal(&mut chance))
    });
    core::iter::once(begin).chain(more).collect()
}

/// Long rides over hills in which something happens every few seconds, never twice the same.
#[must_use]
pub fn long_rides(count: u64) -> Vec<Scene> {
    const MINUTES: f64 = 15.0;
    let mut chance = Chance(77);
    let mut kinds = Deck::new(Kind::ALL.map(|kind| match kind {
        // A power target knows no hills.
        Kind::Erg => Kind::Real,
        other => other,
    }));
    let mut riders = Deck::new(RIDERS.split_at(3).0);
    let mut trainers = Deck::new(TRAINERS);
    let mut odd = Odd::new(77);
    let mut events = Deck::new(events());
    let rides = (0..count).map(|seed| {
        let mut at = 40.0;
        let mut chain = Vec::new();
        while at < MINUTES * 60.0 {
            let event = events.deal(&mut chance);
            let lasts = event.timeline.last().map_or(0.0, |(after, _)| *after);
            chain.push((at, event));
            // Now and then the next one comes while this one is still under way.
            let after = [
                lasts * 0.5,
                lasts + 0.3,
                lasts + 2.0,
                lasts + 9.0,
                lasts + 20.0,
            ];
            at += after[chance.below(5)] + 0.05 * chance.below(20) as f64;
        }
        Scene {
            rider: riders.deal(&mut chance),
            trainer: trainers.deal(&mut chance),
            chain,
            phase: seed as f64,
            development: odd.development(),
            brake: odd.brake(),
            ..Scene::quiet(kinds.deal(&mut chance), (0.0, 0.0))
        }
    });
    rides.collect()
}

impl Scene {
    /// He rides at 250 W, nothing happens, on the owner's trainer.
    #[must_use]
    pub fn quiet(kind: Kind, road: (f32, f32)) -> Self {
        let nothing = events().swap_remove(0);
        Self {
            kind,
            road,
            rider: RIDERS[1],
            trainer: TRAINERS[0],
            development: USUAL_DEVELOPMENT,
            brake: BRAKES[0],
            opening: Opening::Steady,
            first: nothing.clone(),
            second: nothing,
            after_the_road: 0.0,
            apart: 0.0,
            phase: PHASES[0],
            chain: Vec::new(),
            rides_on: RIDES_ON,
        }
    }
}

impl core::fmt::Display for Scene {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let (from, to) = self.road;
        if !self.chain.is_empty() {
            let (kind, rider, trainer) = (self.kind, self.rider.name, self.trainer.name);
            write!(f, "{kind:?} over hills {}, {rider}, {trainer}", self.phase)?;
            return self.write_odd_figures(f);
        }
        write!(
            f,
            "{:?}, {from} to {to} %, {}, {}, {:?}: {} at {:+} s, {} {} s later, {}",
            self.kind,
            self.rider.name,
            self.trainer.name,
            self.opening,
            self.first.name,
            self.after_the_road,
            self.second.name,
            self.apart,
            self.phase,
        )?;
        self.write_odd_figures(f)
    }
}

impl Scene {
    fn write_odd_figures(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.kind.has_gears() && self.development != USUAL_DEVELOPMENT {
            write!(f, ", {} m a turn", self.development)?;
        }
        if self.brake != BRAKES[0] {
            write!(
                f,
                ", brakes x{} after {} s",
                self.brake.times, self.brake.lag
            )?;
        }
        Ok(())
    }
}

/// `SplitMix64`.
struct Chance(u64);

impl Chance {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) % count as u64) as usize
    }
}

/// A pack of cards with every entry of a dimension: shuffled, dealt, and shuffled again when it
/// is out. So each comes as often as any other, however few scenes there are.
struct Deck<T> {
    cards: Vec<T>,
    dealt: usize,
}

impl<T: Clone> Deck<T> {
    fn new(cards: impl Into<Vec<T>>) -> Self {
        Self {
            cards: cards.into(),
            dealt: 0,
        }
    }

    fn deal(&mut self, chance: &mut Chance) -> T {
        let at = self.dealt % self.cards.len();
        let from = at + chance.below(self.cards.len() - at);
        self.cards.swap(at, from);
        self.dealt += 1;
        self.cards[at].clone()
    }
}

/// What the app does not know of the trainer and the bicycle on it, dealt apart from the rest.
struct Odd {
    chance: Chance,
    developments: Deck<f64>,
    brakes: Deck<Brake>,
}

impl Odd {
    fn new(seed: u64) -> Self {
        Self {
            chance: Chance(seed + 1000),
            developments: Deck::new(DEVELOPMENTS),
            brakes: Deck::new(BRAKES),
        }
    }

    fn development(&mut self) -> f64 {
        self.developments.deal(&mut self.chance)
    }

    fn brake(&mut self) -> Brake {
        self.brakes.deal(&mut self.chance)
    }
}

/// Every event followed by every other one, so many times over, each time with other entries of
/// all other dimensions. The same seed gives the same scenes.
#[must_use]
pub fn scenes(times: usize, seed: u64) -> Vec<Scene> {
    let mut chance = Chance(seed);
    let mut kinds = Deck::new(Kind::ALL);
    let mut roads = Deck::new(ROADS);
    let mut riders = Deck::new(RIDERS);
    let mut trainers = Deck::new(TRAINERS);
    let mut odd = Odd::new(seed);
    let mut openings = Deck::new(OPENINGS);
    let mut after = Deck::new(AFTER_THE_ROAD);
    let mut apart = Deck::new(APART);
    let mut phases = Deck::new(PHASES);
    let events = events();
    let mut scenes = Vec::new();
    for _ in 0..times {
        for first in &events {
            for second in &events {
                scenes.push(Scene {
                    kind: kinds.deal(&mut chance),
                    road: roads.deal(&mut chance),
                    rider: riders.deal(&mut chance),
                    trainer: trainers.deal(&mut chance),
                    development: odd.development(),
                    brake: odd.brake(),
                    opening: openings.deal(&mut chance),
                    first: first.clone(),
                    second: second.clone(),
                    after_the_road: after.deal(&mut chance),
                    apart: apart.deal(&mut chance),
                    phase: phases.deal(&mut chance),
                    chain: Vec::new(),
                    rides_on: RIDES_ON,
                });
            }
        }
    }
    scenes
}
