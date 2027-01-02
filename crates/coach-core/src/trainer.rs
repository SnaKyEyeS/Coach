//! What a trainer does not say of itself and has to be taken for granted, and what it makes of a
//! road by that.

use crate::physics::GRAVITY;

/// Figures of a trainer that FTMS neither tells nor sets, taken while it simulates a road.
///
/// But for `shown_flywheel` they are the same for every trainer as long as nobody has measured another
/// one: those of a KICKR CORE 2 with a Zwift Cog. How much hangs on each is said beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrainerFigures {
    /// The mass it moves up a slope, in kg: rider and bicycle as the trainer imagines them,
    /// whoever sits on it. FTMS can neither ask for it nor set it. Default 80, an assumption
    /// which the power of a KICKR CORE 2 fitted within some percent on the first rides. Some
    /// trainers may keep a weight that another app has set (unverified). In virtual gears the
    /// trim corrects it, in either direction, by the power meter.
    pub mass: f64,
    /// Mass of its flywheel as felt at the speed of its wheel, in kg. Speeding up the legs
    /// takes power for it, which must not be taken for a load; and it says how fast the wheel
    /// can change its speed. Default 62: fitted to the first two rides with gears (2026-12-24),
    /// which gave 56 to 69, where ERG mode had shown 24 to 27.
    ///
    /// For the bound on a rising load it matters only where the trainer's speed is missing or
    /// cannot be true. There a trainer with a lighter flywheel than this is the dangerous side:
    /// its wheel gains speed faster than is reckoned, and a lost wheel's wind comes faster than
    /// the bound allows. With a heavier one it only comes a little later. So for a trainer of
    /// which nothing is known less would be the safer figure for that case, and the wrong one
    /// for the trim of the only trainer that was measured.
    ///
    /// In virtual gears a trainer that tells its speed shows within seconds if it is lighter
    /// ([`crate::flywheel::Flywheel`]), and this is only what it is taken for until then.
    pub flywheel: f64,
    /// The most that its flywheel can weigh by what earlier rides on this very trainer have shown, in
    /// kg; none, the default, if there were none or they showed nothing. It is what makes this figure one
    /// of a single trainer. Only virtual gears look at it, and it only ever makes an order of theirs
    /// smaller: in the same state one that is wrong, in either direction, asks for no more than none would. The
    /// ride goes another way for it, and a later order can be larger (`docs/load-safety.md`).
    pub shown_flywheel: Option<f64>,
    /// The lightest that this flywheel may be in truth, and the heaviest, in kg: how slow a wheel
    /// can be at all is reckoned with these ([`crate::rise::Reckoned::slowest`]), and how fast it can
    /// have become where nobody tells ([`crate::rise::Wheel::speed`]). Default 5 to 150, a guess: the
    /// KICKR's own in ERG mode was 24 to 27, and a light direct drive has less; a trainer that makes
    /// its wheel feel as heavy as rider and bicycle comes to 80 to 120, and 150 leaves some room.
    ///
    /// The price of so wide a range is paid where a trainer tells no speed and no cadence tells it
    /// either, or with real gears: there the wind of a lost wheel comes some seconds later to a rider
    /// who surges.
    pub lightest_flywheel: f64,
    /// See `lightest_flywheel`.
    pub heaviest_flywheel: f64,
    /// The least force of its brake, in newtons, whatever road it has. Default 8: told a road
    /// without any resistance it took 90 to 110 W at 90 to 96 rpm. A trainer with much more
    /// friction of its own is slower downhill than is reckoned with this; its speed may then not
    /// be believed.
    pub least_force: f64,
}

/// The default of [`TrainerFigures::lightest_flywheel`], in kg.
pub(crate) const LIGHTEST_FLYWHEEL: f64 = 5.0;

impl Default for TrainerFigures {
    fn default() -> Self {
        Self {
            mass: 80.0,
            flywheel: 62.0,
            shown_flywheel: None,
            lightest_flywheel: LIGHTEST_FLYWHEEL,
            heaviest_flywheel: 150.0,
            least_force: 8.0,
        }
    }
}

/// The force that a trainer which assumes this mass makes of a road: in newtons where its wheel
/// stands, and what comes to that with the square of the speed of its wheel. `slope` is the
/// gradient and the rolling resistance, both as shares; `wind_resistance` is the drag area times
/// the density of the air, in kg/m.
///
/// It is reckoned with what the caller has, and not with the steps in which a road is told. The
/// order of the operations counts to the last bit: orders hang on it.
#[must_use]
pub fn road_force(slope: f64, wind_resistance: f64, mass: f64) -> (f64, f64) {
    (mass * GRAVITY * slope, 0.5 * wind_resistance)
}

/// What one percent of slope is on a trainer that assumes this mass, in newtons.
#[must_use]
pub fn a_percent(mass: f64) -> f64 {
    mass * GRAVITY / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By hand, for everything that reckons with a road shares this, the simulated trainer too.
    #[test]
    fn a_road_is_as_heavy_as_by_hand() {
        // 80 kg on 5 % with a rolling resistance of 0.004: 80 · 9.80665 · 0.054.
        let (slope, wind) = road_force(0.054, 0.392, 80.0);
        assert!((slope - 42.364_728).abs() < 1e-9, "{slope}");
        assert!((wind - 0.196).abs() < 1e-12, "{wind}");
        assert!((a_percent(80.0) - 7.845_32).abs() < 1e-9);
    }
}
