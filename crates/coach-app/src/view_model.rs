//! Decisions the views take, kept apart from layout so they can be tested.

use coach_core::units::Watts;

/// How the power compares with the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adherence {
    /// Close enough.
    OnTarget,
    /// This many watts short.
    Under(u16),
    /// This many watts over.
    Over(u16),
}

/// Compares power with target; within 5 % (and at least 8 W) counts as on target.
#[must_use]
pub fn adherence(actual: Watts, target: Watts) -> Adherence {
    let difference = i32::from(actual.0) - i32::from(target.0);
    let tolerance = (i32::from(target.0) / 20).max(8);
    let size = u16::try_from(difference.unsigned_abs()).unwrap_or(u16::MAX);
    if difference.abs() <= tolerance {
        Adherence::OnTarget
    } else if difference < 0 {
        Adherence::Under(size)
    } else {
        Adherence::Over(size)
    }
}

/// How the screen is arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrangement {
    /// A laptop screen: the three big numbers side by side.
    Wide,
    /// A portrait or near-square window: power on its own row.
    Tall,
}

/// The arrangement that suits a window of this size.
#[must_use]
pub fn arrangement(width: f32, height: f32) -> Arrangement {
    if width < height * 1.15 {
        Arrangement::Tall
    } else {
        Arrangement::Wide
    }
}

/// What a key or a window-close request does to the quit dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuitStep {
    /// Leave the app now.
    Quit,
    /// Ask first.
    Ask,
}

/// Quitting a ride in progress asks once; asking again, or confirming, quits.
#[must_use]
pub fn request_quit(ride_in_progress: bool, already_asked: bool) -> QuitStep {
    if ride_in_progress && !already_asked {
        QuitStep::Ask
    } else {
        QuitStep::Quit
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
    }

    #[test]
    fn half_a_laptop_screen_is_tall() {
        assert_eq!(arrangement(1440.0, 900.0), Arrangement::Wide);
        assert_eq!(arrangement(960.0, 1200.0), Arrangement::Tall);
        assert_eq!(arrangement(1000.0, 1000.0), Arrangement::Tall);
    }

    #[test]
    fn a_ride_in_progress_is_not_left_by_one_key() {
        assert_eq!(request_quit(true, false), QuitStep::Ask);
        assert_eq!(request_quit(true, true), QuitStep::Quit);
        assert_eq!(request_quit(false, false), QuitStep::Quit);
    }
}
