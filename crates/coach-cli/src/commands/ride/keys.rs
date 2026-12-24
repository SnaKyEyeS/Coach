//! What the keys do during a ride.

use coach_app_core::ride::RideAction;
use coach_session::RideSnapshot;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// The keys, for the last line of the view.
pub(super) const HINTS: &str =
    "space pause  n next step  b back  +/- 1 %  up/down 5 %  r reference  m matching  q finish";
/// The question asked before a ride is ended.
pub(super) const QUESTION: &str =
    "Finish the ride?  y save it   d delete it   any other key: go on";

/// What a key asks for.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Action {
    /// Nothing, or only the view changed.
    None,
    Ride(RideAction),
    /// Ctrl-C: raw mode turns it into a key.
    Interrupt,
}

/// Remembers whether the question is on the screen.
#[derive(Debug, Default)]
pub(super) struct Keys {
    asking: bool,
}

impl Keys {
    /// Whether to show [`QUESTION`].
    pub(super) fn is_asking(&self) -> bool {
        self.asking
    }

    /// Takes a key, pressed when the ride looked like this.
    pub(super) fn press(&mut self, key: KeyEvent, ride: &RideSnapshot) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return if key.code == KeyCode::Char('c') {
                Action::Interrupt
            } else {
                Action::None
            };
        }
        if std::mem::take(&mut self.asking) {
            return match key.code {
                KeyCode::Char('y') => Action::Ride(RideAction::Save),
                KeyCode::Char('d') => Action::Ride(RideAction::Discard),
                _ => Action::None,
            };
        }
        Action::Ride(match key.code {
            KeyCode::Char(' ') => RideAction::TogglePause,
            KeyCode::Char('n') => RideAction::SkipStep,
            KeyCode::Char('b') => RideAction::Back,
            KeyCode::Char('+' | '=') => RideAction::Harder(1),
            KeyCode::Char('-') => RideAction::Harder(-1),
            KeyCode::Up => RideAction::Harder(5),
            KeyCode::Down => RideAction::Harder(-5),
            KeyCode::Char('r') => RideAction::SwitchPowerSource,
            KeyCode::Char('m') => RideAction::ToggleMatching,
            KeyCode::Char('q') if !ride.is_in_progress() => RideAction::Save,
            KeyCode::Char('q') => {
                self.asking = true;
                return Action::None;
            }
            _ => return Action::None,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use coach_core::sample::{Capability, SourceId};
    use coach_core::units::{GradePercent, Instant, Watts};
    use coach_session::{DeviceInfo, Input, RideCommand, RideConfig, RideMachine, RideMode, Roles};

    use super::*;

    /// A ride on a slope, started or not.
    fn ride(is_started: bool) -> RideSnapshot {
        let trainer = [Capability::Power, Capability::TrainerControl];
        let config = RideConfig {
            ftp: Some(Watts(200)),
            ..RideConfig::default()
        };
        let mut machine = RideMachine::new(
            RideMode::slope(GradePercent(3.0)),
            vec![DeviceInfo::new(SourceId(0), "t", "Trainer", &trainer)],
            Roles::default(),
            config,
            Instant(0),
        )
        .unwrap();
        if is_started {
            machine.handle(Input::Command(RideCommand::Start), Instant(0));
        }
        machine.snapshot()
    }

    fn key(code: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(code), KeyModifiers::NONE)
    }

    #[test]
    fn ending_a_ride_is_confirmed() {
        for (answer, action) in [
            ('y', Action::Ride(RideAction::Save)),
            ('d', Action::Ride(RideAction::Discard)),
            ('q', Action::None),
            // Not a pause: any other key only takes the question away.
            (' ', Action::None),
        ] {
            let mut keys = Keys::default();
            assert_eq!(keys.press(key('q'), &ride(true)), Action::None);
            assert!(keys.is_asking());
            assert_eq!(keys.press(key(answer), &ride(true)), action, "{answer}");
            assert!(!keys.is_asking());
        }
        // Nothing to lose before the start.
        assert_eq!(
            Keys::default().press(key('q'), &ride(false)),
            Action::Ride(RideAction::Save)
        );
    }

    #[test]
    fn keys_give_commands() {
        let mut keys = Keys::default();
        for (code, command) in [
            (' ', RideAction::TogglePause),
            ('n', RideAction::SkipStep),
            ('+', RideAction::Harder(1)),
            ('-', RideAction::Harder(-1)),
        ] {
            assert_eq!(keys.press(key(code), &ride(true)), Action::Ride(command));
        }
        assert_eq!(keys.press(key('x'), &ride(true)), Action::None);
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(keys.press(ctrl_c, &ride(true)), Action::Interrupt);
    }
}
