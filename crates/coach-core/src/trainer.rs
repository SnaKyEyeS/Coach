//! What a trainer does not say of itself and has to be taken for granted.

/// Figures of a trainer that FTMS neither tells nor sets, taken while it simulates a road.
///
/// They are the same for every trainer as long as nobody has measured another one: those of a
/// KICKR CORE 2 with a Zwift Cog. How much hangs on each is said beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrainerFigures {
    /// The mass it moves up a slope, in kg. Default 80, an assumption. In virtual gears the
    /// trim corrects it, in either direction, by the power meter.
    pub mass: f64,
    /// Mass of its flywheel as felt at the speed of its wheel, in kg. Speeding up the legs
    /// takes power for it, which must not be taken for a load; and it says how fast the wheel
    /// can change its speed. Default 62: fitted to the first two rides with gears (2026-12-24),
    /// which gave 56 to 69, where ERG mode had shown 24 to 27.
    ///
    /// For the bound on a rising load it matters only where the trainer's speed is missing or
    /// cannot be true. There a trainer with a lighter flywheel is the dangerous side: the wind
    /// of a lost wheel, bounded to some 110 W within a second at 62 kg, came to 118 W on one
    /// with 40 kg, 145 with 20, 198 with 10 and 253 with 5 (simulated, a rider who surges by
    /// 320 W; another simulation gave 157 with 10 and 207 with 5). A heavier one is safe, the wind only comes a little later. So for a trainer of
    /// which nothing is known, less would be the safer figure for that case, and the wrong one
    /// for the trim of the only trainer that was measured.
    pub flywheel: f64,
    /// The least force of its brake, in newtons, whatever road it has. Default 8: told a road
    /// without any resistance it took 90 to 110 W at 90 to 96 rpm. A trainer with much more
    /// friction of its own is slower downhill than is reckoned with this; its speed may then not
    /// be believed.
    pub least_force: f64,
}

impl Default for TrainerFigures {
    fn default() -> Self {
        Self {
            mass: 80.0,
            flywheel: 62.0,
            least_force: 8.0,
        }
    }
}
