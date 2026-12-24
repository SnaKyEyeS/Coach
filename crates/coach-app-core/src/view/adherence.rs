//! How the power compares with the target, in one word for the ride screen and
//! second by second for the time on target.

use coach_core::units::Watts;
use serde::{Deserialize, Serialize};

/// How the power compares with the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Adherence {
    /// Close enough.
    OnTarget,
    /// This many watts short.
    #[serde(rename = "under_w")]
    Under(u16),
    /// This many watts over.
    #[serde(rename = "over_w")]
    Over(u16),
}

impl Adherence {
    /// It in words: "on target", "24 W under".
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Self::OnTarget => "on target".to_owned(),
            Self::Under(watts) => format!("{watts} W under"),
            Self::Over(watts) => format!("{watts} W over"),
        }
    }
}

/// How far from the target still counts as on it, in watts: 5 %, and at least 8 W.
#[must_use]
pub fn tolerance(target: f64) -> f64 {
    (target / 20.0).max(8.0)
}

/// Compares power with target; within 5 % (and at least 8 W) counts as on target.
#[must_use]
pub fn adherence(actual: Watts, target: Watts) -> Adherence {
    let difference = i32::from(actual.0) - i32::from(target.0);
    let tolerance = tolerance(target.as_f64()) as i32;
    let size = u16::try_from(difference.unsigned_abs()).unwrap_or(u16::MAX);
    if difference.abs() <= tolerance {
        Adherence::OnTarget
    } else if difference < 0 {
        Adherence::Under(size)
    } else {
        Adherence::Over(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_differences_are_on_target() {
        let target = Watts(200);
        assert_eq!(adherence(Watts(190), target), Adherence::OnTarget);
        assert_eq!(adherence(Watts(210), target), Adherence::OnTarget);
        assert_eq!(adherence(Watts(189), target), Adherence::Under(11));
        assert_eq!(adherence(Watts(230), target), Adherence::Over(30));
        assert_eq!(adherence(Watts(92), Watts(100)), Adherence::OnTarget);
        let told = [Watts(200), Watts(189), Watts(230)].map(|w| adherence(w, target).text());
        assert_eq!(told, ["on target", "11 W under", "30 W over"]);
    }
}
