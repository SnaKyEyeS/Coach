//! What a bot makes up its mind about, once a second.

use super::company::{Others, Pays, Situation};
use super::judgement::{
    ALL_OUT, ANSWERED_WITHIN, AS_STRONG, AT_THE_FRONT, CALM, CHASING, CLOSING, COMPARED_OVER,
    EASY_START, EMPTY, FRESH, GOING_LATE, LAST_TURNS, LET_GO_FOR, LETS_OTHERS_LEAD, LONGEST_ANSWER,
    LONGEST_LEAD, MOST_EASY, REACH, SHARED, START_S, TIRED, TURN_S, TURNS_VARY, WAITING, WORKING,
};
use super::{Bot, Intent, Moment};
use crate::race::curve::value_at;
use crate::race::lane::FILE;
use crate::race::road::{CLIMB, by_gradient, files, held_for, time_left};
use crate::race::roll_out::Line;
use crate::race::shelter::BICYCLE_LENGTH;
use crate::race::sight::Wheels;

impl Bot {
    /// Makes up its mind. To be called once a second.
    pub(in crate::race) fn think(&mut self, at: &Moment<'_>) {
        let before = self.intent;
        self.let_go.retain(|(_, until_s)| *until_s > at.now_s);
        self.tempo_w = self.tempo(at);
        let rolling = &at.rolling;
        self.alone_mps =
            rolling
                .parameters
                .steady_speed(self.in_the_wind(at), rolling.gradient, 0.0);
        self.watch_the_front(at);
        self.compare(at);
        if at.now_s == 0.0 {
            // In its row it is behind somebody already. Else all but the first row would fall back
            // in the first second, and nobody be a wheel for who stands behind them.
            self.wheel = self.reachable_wheel(at);
        }
        self.intent = self.next_intent(at);
        if self.intent != before {
            (self.turn_since_s, self.turn_until_s) = (None, None);
        }
        self.wheel = match self.intent {
            Intent::Ride => self.reachable_wheel(at),
            Intent::FallBack => at.sight.free_wheel(Wheels::NotOfAttackers, 1.5, self.wheel),
            _ => None,
        };
        if self.wheel.is_some() {
            (self.turn_since_s, self.turn_until_s) = (None, None);
        }
    }

    /// The same while it is neutral: it rides with the others, and thinks of nothing else. Who has the
    /// car ahead of him keeps to it, also when somebody comes up beside him: there is room for three.
    pub(in crate::race) fn roll_out(&mut self, at: &Moment<'_>) {
        let along_m = at.sight.mine().place.along_m;
        let is_first = |car: Line| car.is_right_behind(along_m);
        self.wheel = if self.wheel.is_none() && at.car.is_some_and(is_first) {
            None
        } else {
            self.reachable_wheel(at)
        };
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

    /// How strong it is, told by what a rider sees: the speed at the front, and what that
    /// would take him in the wind against what he would give there himself.
    fn compare(&mut self, at: &Moment<'_>) {
        let Some((_, leader)) = at.sight.leader() else {
            return;
        };
        if self.intent != Intent::Ride || at.now_s < START_S || leader.attacks {
            return;
        }
        let rolling = &at.rolling;
        let takes = rolling
            .parameters
            .power_at(leader.speed, rolling.gradient, AT_THE_FRONT, 0.0);
        let gives = self.tempo_w * by_gradient(rolling.gradient);
        let more = (gives / takes.max(MOST_EASY * gives) - 1.0).max(-1.0);
        // One weak rider at the front makes nobody strong: it takes long to believe it, and
        // the next one who is as good is enough not to.
        let (up, down) = COMPARED_OVER;
        let over = if more > self.strength { up } else { down };
        self.strength += (more - self.strength) / over;
    }

    fn reachable_wheel(&self, at: &Moment<'_>) -> Option<usize> {
        let (fresh, tired) = REACH;
        let within = tired + (fresh - tired) * (self.legs.freshness() / 0.6).min(1.0);
        at.sight
            .free_wheel(Wheels::NotOfAttackers, within, self.wheel)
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
        if often > 0.0 && self.goes_late(at) {
            return true;
        }
        let done = at.sight.mine().place.along_m / at.road.finish_m();
        if often <= 0.0
            || self.legs.freshness() < FRESH
            || at.now_s < START_S
            || at.sight.group().next().is_none()
        {
            return false;
        }
        // From 1 at the start to `attacks_late`, with a mean of 1.
        let late = 2.0 * (1.0 + (traits.attacks_late - 1.0) * done) / (1.0 + traits.attacks_late);
        let share_of_race = at.rolling.speed / at.road.finish_m();
        self.chance.happens(often * late * share_of_race)
    }

    /// Whether it tries it alone from some minutes before the line: who is stronger than the
    /// others has more from that than from a sprint against all of them.
    fn goes_late(&mut self, at: &Moment<'_>) -> bool {
        let left = self.up_to_the_line(at).as_secs_f64();
        let is_time = (LAST_TURNS..ALL_OUT.as_secs_f64()).contains(&left);
        let more = (self.strength - AS_STRONG).max(0.0);
        is_time && self.legs.freshness() > TIRED && self.chance.happens(GOING_LATE * more)
    }

    /// Whether it goes to the front, because those there are slower than it would be or have
    /// been there for long.
    fn come_through(&mut self, at: &Moment<'_>) -> Option<Intent> {
        let (_, leader) = at.sight.leader()?;
        // At the start everybody is slow, from the standstill and from the pace of a lead car.
        if at.now_s < START_S / 2.0 || self.legs.freshness() < TIRED {
            return None;
        }
        let is_slower = leader.speed < 0.95 * self.alone_mps && leader.gaining < 0.05;
        let is_long = at.now_s - self.leader_since_s > LONGEST_LEAD;
        let ahead = at.sight.ahead(leader);
        // One after another, and only from the first places.
        let is_next = self.intent == Intent::Ride
            && ahead < 8.0
            && at.sight.before() <= 2
            && !at.sight.is_somebody_coming();
        let often = if (is_slower || is_long) && is_next {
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
        if ahead >= files(size) {
            return true;
        }
        self.turn_since_s.get_or_insert(at.now_s);
        let until_s = *self.turn_until_s.get_or_insert_with(|| {
            let (none, all) = TURN_S;
            let length = none + (all - none) * self.style.traits().work;
            at.now_s + length * self.chance.between(TURNS_VARY.0, TURNS_VARY.1)
        });
        // Nobody likes to lead the others to the line, unless there is somebody to catch.
        let leads_the_race = at.sight.groups.of(at.sight.me) == Some(0);
        let is_late = leads_the_race && self.up_to_the_line(at).as_secs_f64() < LAST_TURNS;
        let is_over = at.now_s > until_s || is_late && self.chance.happens(LETS_OTHERS_LEAD);
        let is_tired = self.legs.freshness() < f64::midpoint(EMPTY, TIRED);
        behind > ahead && (is_over || is_tired)
    }

    /// The power it sets in the wind, on the level.
    fn tempo(&self, at: &Moment<'_>) -> f64 {
        let along = at.sight.mine().place.along_m;
        let finish = at.road.finish_m();
        let climbing = at.road.climbing_left(along);
        let seconds = time_left(at.rolling.parameters, self.ftp_w, finish - along, climbing);
        // Planned for fresh legs. That they tire on the way they show themselves, and nobody
        // plans for more than he can hold by now.
        let planned = held_for(self.ftp_w, seconds);
        let held = planned.min(self.legs.critical_power_w());
        let is_climbing = at.rolling.gradient.0 >= CLIMB;
        let uphill = if is_climbing {
            self.traits().uphill
        } else {
            1.0
        };
        let done = (along / finish).clamp(0.0, 1.0);
        let calm = CALM + (1.0 - CALM) * done * done;
        let riders = (at.sight.group().count() + 1) as f64;
        let shared = if is_climbing {
            1.0
        } else {
            1.0 + value_at(SHARED, riders) * self.traits().work
        };
        let start = EASY_START + (1.0 - EASY_START) * (at.now_s / START_S).min(1.0);
        // Uphill there is little shelter to be had, and the legs decide.
        let pays = if is_climbing || self.intent != Intent::Ride {
            Pays::RidingOn(0.0)
        } else {
            self.situation(at, climbing, seconds).pays()
        };
        let effort = match pays {
            Pays::Closing => CLOSING,
            Pays::Waiting => WAITING * calm,
            Pays::RidingOn(open) => {
                let willing = (CHASING * open).max(value_at(WORKING, riders));
                calm + (shared - calm).max(0.0) * willing
            }
        };
        held * uphill * start * effort
    }

    /// The groups around its own, for whether to ride up to one of them or to wait.
    fn situation<'a>(&self, at: &Moment<'a>, climbing_m: f64, seconds: f64) -> Situation<'a> {
        let groups = at.sight.groups;
        let own = groups.of(at.sight.me);
        let group = |index: Option<usize>| groups.all().get(index?).map(Vec::as_slice);
        let along = |rider: Option<&usize>| {
            let seen = at.sight.riders.get(*rider?)?;
            Some(seen.place.along_m)
        };
        let others = |front: Option<&[usize]>, back: Option<&[usize]>, them: Option<&[usize]>| {
            let gap_m = along(front?.last())? - along(back?.first())? - BICYCLE_LENGTH;
            Some(Others {
                riders: them?.len(),
                gap_m,
            })
        };
        let ahead = group(own.and_then(|own| own.checked_sub(1)));
        let behind = group(own.map(|own| own + 1));
        let own = group(own);
        let lifting = at.rolling.parameters.work_to_lift(climbing_m);
        Situation {
            own: own.map_or(1, <[usize]>::len),
            ahead: others(ahead, own, ahead),
            behind: others(own, behind, behind),
            left_m: at.road.finish_m() - at.sight.mine().place.along_m,
            in_the_air: ON_THE_LEVEL * (1.0 - lifting / (self.ftp_w * seconds)).max(0.0),
            speed: at.rolling.speed,
            spare_j: self.legs.spare_j(TIRED),
            parameters: at.rolling.parameters,
        }
    }
}

/// The part of the work that goes into the air on a level road; the rest is for the tyres.
const ON_THE_LEVEL: f64 = 0.87;
