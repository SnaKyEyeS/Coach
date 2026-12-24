//! What a bot makes up its mind about, once a second.

use super::{Bot, EMPTY, Intent, Moment, TIRED};
use crate::race::road::{CLIMB, FILE, held_for, time_left};
use crate::race::shelter::BICYCLE_LENGTH;

/// So many riders are led by one; in a larger group two ride at the front, side by side.
const LED_BY_ONE: usize = 6;

/// How far away a wheel may be that a fresh bot rides up to, and one that is tired, in
/// metres.
const REACH: (f64, f64) = (15.0, 3.0);
/// An attack is answered up to this gap, in metres, ...
const ANSWERED_WITHIN: f64 = 25.0;
/// ... for so long at most, in seconds.
const LONGEST_ANSWER: f64 = 45.0;
/// Who has let somebody go does not think about him again for so long, in seconds.
const LET_GO_FOR: f64 = 60.0;
/// A bot attacks by its own choice only if so much of its reserve is left, from 0 to 1.
const FRESH: f64 = 0.7;
/// ... and not in the first seconds of a race.
const NO_ATTACK_BEFORE: f64 = 90.0;

/// The tempo at the front of a group at the start of a race, as a multiple of what could be
/// held up to the finish. It rises to 1 at the end.
const CALM: f64 = 0.86;
/// A race starts easily, from this share of the tempo, and is up to speed after so many
/// seconds.
const EASY_START: f64 = 0.75;
const START_S: f64 = 60.0;
/// How much is added when others have to be caught, or kept away.
const URGENT: f64 = 0.125;
/// A gap is urgent when it is this share of the time that is left, both in seconds ...
const URGENT_GAP: f64 = 0.05;
/// ... and it is given up when it is this share.
const LOST_GAP: f64 = 0.15;
/// Who is between two groups lets those behind come if they are more than those he is with
/// and nearer than this, in seconds; until then he rides at this share of his tempo.
const WORTH_WAITING: f64 = 20.0;
const WAITING: f64 = 0.85;
/// Those behind are run away from if they are nearer than this, in seconds.
const PURSUED: f64 = 45.0;
/// Who has led for longer than this, in seconds, is relieved: the person on the trainer
/// cannot fall back by himself.
const LONGEST_LEAD: f64 = 60.0;
/// How long a turn in the wind is, in seconds: for one who does no work, and for one who
/// does all of it.
const TURN_S: (f64, f64) = (6.0, 45.0);

impl Bot {
    /// Makes up its mind. To be called once a second.
    pub(in crate::race) fn think(&mut self, at: &Moment<'_>) {
        let before = self.intent;
        self.let_go.retain(|(_, until_s)| *until_s > at.now_s);
        self.tempo_w = self.tempo(at);
        self.watch_the_front(at);
        self.intent = self.next_intent(at);
        if self.intent != before {
            (self.turn_since_s, self.turn_until_s) = (None, None);
        }
        self.wheel = match self.intent {
            Intent::Ride => self.reachable_wheel(at),
            Intent::FallBack => at.sight.free_wheel(1.5, self.wheel),
            _ => None,
        };
        if self.wheel.is_some() {
            (self.turn_since_s, self.turn_until_s) = (None, None);
        }
    }

    /// Who is at the front, and for how long; and the line that it would take there itself.
    fn watch_the_front(&mut self, at: &Moment<'_>) {
        let leader = at.sight.leader().map(|(index, _)| index);
        if leader != self.leader {
            (self.leader, self.leader_since_s) = (leader, at.now_s);
        }
        if leader.is_some() {
            self.file_m = at.sight.file(None);
        }
    }

    fn reachable_wheel(&self, at: &Moment<'_>) -> Option<usize> {
        let (fresh, tired) = REACH;
        let within = tired + (fresh - tired) * (self.legs.freshness() / 0.6).min(1.0);
        at.sight.free_wheel(within, self.wheel)
    }

    fn next_intent(&mut self, at: &Moment<'_>) -> Intent {
        let mine = at.sight.mine();
        if mine.is_home {
            return Intent::Home;
        }
        let is_under_orders = matches!(
            self.intent,
            Intent::Attack { until_s, is_ordered: true, .. } if at.now_s < until_s
        );
        if is_under_orders {
            return self.intent;
        }
        if let Some(order) = self.orders.last().copied()
            && mine.place.along_m >= order.start_m
        {
            self.orders.pop();
            return Intent::Attack {
                power_w: order.power_w,
                until_s: at.now_s + f64::from(order.duration_s),
                is_ordered: true,
            };
        }
        let is_close = self.up_to_the_line(at).as_secs_f64() <= self.sprint_s;
        if is_close || self.intent == Intent::Sprint {
            return Intent::Sprint;
        }
        match self.intent {
            Intent::Attack { until_s, .. } if at.now_s < until_s => self.intent,
            Intent::Attack { .. } | Intent::Away => self.stay_away(at),
            Intent::Answer { rider, until_s } => self.keep_answering(at, rider, until_s),
            Intent::ComeThrough { until_s, file_m } => self.keep_coming(at, until_s, file_m),
            Intent::FallBack => self.keep_falling_back(at),
            Intent::Ride | Intent::Sprint | Intent::Home => self.ride(at),
        }
    }

    /// Alone until somebody is there.
    fn stay_away(&self, at: &Moment<'_>) -> Intent {
        let has_company = at.sight.group().any(|(_, other)| {
            let ahead = at.sight.ahead(other);
            (-6.0..=20.0).contains(&ahead)
        });
        if has_company {
            Intent::Ride
        } else {
            Intent::Away
        }
    }

    fn keep_answering(&mut self, at: &Moment<'_>, rider: usize, until_s: f64) -> Intent {
        let gap = at
            .sight
            .riders
            .get(rider)
            .map(|other| at.sight.wheel(other).gap_m);
        let is_on = gap.is_some_and(|gap| gap < 1.5);
        let is_lost = gap.is_none_or(|gap| gap > 2.0 * ANSWERED_WITHIN)
            || at.now_s > until_s
            || self.legs.freshness() < TIRED;
        if is_on || is_lost {
            self.let_go.push((rider, at.now_s + LET_GO_FOR));
            Intent::Ride
        } else {
            Intent::Answer { rider, until_s }
        }
    }

    fn keep_coming(&mut self, at: &Moment<'_>, until_s: f64, file_m: f64) -> Intent {
        let is_clear = at
            .sight
            .group()
            .all(|(_, other)| at.sight.ahead(other) < -(BICYCLE_LENGTH + 0.4));
        if is_clear {
            self.file_m = file_m;
        }
        if is_clear || at.now_s > until_s || self.legs.freshness() < TIRED {
            Intent::Ride
        } else {
            Intent::ComeThrough { until_s, file_m }
        }
    }

    fn keep_falling_back(&mut self, at: &Moment<'_>) -> Intent {
        // Behind somebody who stands there is nothing to fall back to.
        if let Some(through) = self.come_through(at) {
            return through;
        }
        let is_there = self
            .seen(at, self.wheel)
            .is_some_and(|wheel| at.sight.wheel(wheel).gap_m > 0.0);
        if is_there || at.sight.behind() == 0 && at.sight.leader().is_none() {
            Intent::Ride
        } else {
            Intent::FallBack
        }
    }

    /// Riding with the others: what may come out of it.
    fn ride(&mut self, at: &Moment<'_>) -> Intent {
        if let Some(rider) = self.answered(at) {
            return Intent::Answer {
                rider,
                until_s: at.now_s + LONGEST_ANSWER,
            };
        }
        if self.wants_to_attack(at) {
            let traits = self.traits();
            return Intent::Attack {
                power_w: traits.attack_power * self.ftp_w,
                until_s: at.now_s + traits.attack_s,
                is_ordered: false,
            };
        }
        if let Some(through) = self.come_through(at) {
            return through;
        }
        if self.wheel.is_none() && self.is_done_at_the_front(at) {
            return Intent::FallBack;
        }
        Intent::Ride
    }

    /// Whose attack it goes along with. It thinks about each once.
    fn answered(&mut self, at: &Moment<'_>) -> Option<usize> {
        let sight = &at.sight;
        let (rider, _) = sight.others().find(|(index, other)| {
            other.attacks
                && (-3.0..ANSWERED_WITHIN).contains(&sight.ahead(other))
                && self.let_go.iter().all(|(rider, _)| rider != index)
        })?;
        let answers = self.legs.freshness() > TIRED
            && self
                .chance
                .happens(self.traits().answers.at(at.rolling.gradient));
        if !answers {
            self.let_go.push((rider, at.now_s + LET_GO_FOR));
        }
        answers.then_some(rider)
    }

    fn wants_to_attack(&mut self, at: &Moment<'_>) -> bool {
        let traits = self.traits();
        let often = traits.attacks.at(at.rolling.gradient);
        let done = at.sight.mine().place.along_m / at.road.finish_m();
        if often <= 0.0
            || self.legs.freshness() < FRESH
            || at.now_s < NO_ATTACK_BEFORE
            || at.sight.group().next().is_none()
        {
            return false;
        }
        // From 1 at the start to `attacks_late`, with a mean of 1.
        let late = 2.0 * (1.0 + (traits.attacks_late - 1.0) * done) / (1.0 + traits.attacks_late);
        let share_of_race = at.rolling.speed / at.road.finish_m();
        self.chance.happens(often * late * share_of_race)
    }

    /// Whether it goes to the front, because those there are slower than it would be or have
    /// been there for long.
    fn come_through(&mut self, at: &Moment<'_>) -> Option<Intent> {
        let (_, leader) = at.sight.leader()?;
        // At the start everybody is slow; but one who does not even start is ridden around.
        let is_too_early = at.now_s < START_S / 2.0 && (leader.speed > 1.0 || at.now_s < 5.0);
        if is_too_early || self.legs.freshness() < TIRED {
            return None;
        }
        let rolling = &at.rolling;
        let own = rolling
            .parameters
            .steady_speed(self.in_the_wind(at), rolling.gradient, 1.0);
        let is_slower = |share: f64| leader.speed < share * own && leader.gaining < 0.05;
        let is_long = at.now_s - self.leader_since_s > LONGEST_LEAD;
        let ahead = at.sight.ahead(leader);
        // One after another, and only from the first places.
        let is_next = self.intent == Intent::Ride
            && ahead < 8.0
            && at.sight.before() <= 2
            && !at.sight.is_somebody_coming();
        let often = if is_slower(0.80) && ahead < 20.0 {
            0.3
        } else if (is_slower(0.95) || is_long) && is_next {
            0.2 * self.traits().work
        } else {
            0.0
        };
        self.chance.happens(often).then(|| Intent::ComeThrough {
            until_s: at.now_s + 30.0,
            // In front of him.
            file_m: FILE.copysign(leader.place.aside_m),
        })
    }

    /// Whether it is somebody else's turn in the wind, or there are enough at the front.
    fn is_done_at_the_front(&mut self, at: &Moment<'_>) -> bool {
        let behind = at.sight.behind();
        let ahead = at.sight.heads_ahead();
        let size = at.sight.group().count() + 1;
        let leaders = if size > LED_BY_ONE { 2 } else { 1 };
        if ahead >= leaders {
            return true;
        }
        self.turn_since_s.get_or_insert(at.now_s);
        let until_s = *self.turn_until_s.get_or_insert_with(|| {
            let (none, all) = TURN_S;
            let length = none + (all - none) * self.style.traits().work;
            at.now_s + length * self.chance.between(0.7, 1.3)
        });
        behind > ahead && (at.now_s > until_s || self.legs.freshness() < EMPTY + 0.1)
    }

    /// The power it sets in the wind, on the level.
    fn tempo(&self, at: &Moment<'_>) -> f64 {
        let along = at.sight.mine().place.along_m;
        let finish = at.road.finish_m();
        let climbing = at.road.climbing_left(along);
        let seconds = time_left(at.rolling.parameters, self.ftp_w, finish - along, climbing);
        let held = held_for(self.ftp_w, seconds);
        let is_climbing = at.rolling.gradient.0 >= CLIMB;
        let uphill = if is_climbing {
            self.traits().uphill
        } else {
            1.0
        };
        let calm = if at.sight.group().next().is_none() {
            1.0
        } else {
            let done = (along / finish).clamp(0.0, 1.0);
            CALM + (1.0 - CALM) * done * done
        };
        let start = EASY_START + (1.0 - EASY_START) * (at.now_s / START_S).min(1.0);
        let neighbours = self.neighbours(at);
        let effort = if !is_climbing && self.waits(&neighbours) {
            WAITING * calm
        } else {
            calm + URGENT * self.traits().work * urgency(&neighbours, seconds)
        };
        held * uphill * start * effort
    }

    /// Whether it is better to be caught by those behind than to stay between two groups. Not
    /// on a climb, where there is little shelter to be had.
    fn waits(&self, neighbours: &Neighbours) -> bool {
        let is_between = neighbours.ahead_s.is_some();
        let is_near = neighbours.behind_s.is_some_and(|gap| gap < WORTH_WAITING);
        is_between && is_near && neighbours.is_smaller && self.intent == Intent::Ride
    }

    /// The groups before and after its own.
    fn neighbours(&self, at: &Moment<'_>) -> Neighbours {
        let groups = at.sight.groups;
        let own = groups.of(at.sight.me);
        let group = |index: Option<usize>| groups.all().get(index?).map(Vec::as_slice);
        let ahead = group(own.and_then(|own| own.checked_sub(1)));
        let behind = group(own.map(|own| own + 1));
        let own = group(own);
        let along = |rider: Option<&usize>| {
            let seen = at.sight.riders.get(*rider?)?;
            Some(seen.place.along_m)
        };
        let seconds = |front: Option<&[usize]>, back: Option<&[usize]>| {
            let metres = along(front?.last())? - along(back?.first())?;
            Some((metres / at.rolling.speed.max(3.0)).max(0.0))
        };
        Neighbours {
            ahead_s: seconds(ahead, own),
            behind_s: seconds(own, behind),
            is_smaller: own.map(<[usize]>::len) < behind.map(<[usize]>::len),
        }
    }
}

/// The groups before and after that of a rider.
struct Neighbours {
    /// How far away they are, in seconds; none if there is no such group.
    ahead_s: Option<f64>,
    behind_s: Option<f64>,
    /// Whether the own one is smaller than the one behind.
    is_smaller: bool,
}

/// How much there is to do about those ahead and behind, from 0 to 1.
fn urgency(neighbours: &Neighbours, seconds_left: f64) -> f64 {
    let chase = neighbours.ahead_s.map_or(0.0, |gap| {
        let share = gap / seconds_left.max(1.0);
        if share > LOST_GAP {
            0.0
        } else {
            (share / URGENT_GAP).min(1.0)
        }
    });
    let is_pursued = neighbours.behind_s.is_some_and(|gap| gap < PURSUED);
    chase.max(if is_pursued { 0.6 } else { 0.0 })
}
