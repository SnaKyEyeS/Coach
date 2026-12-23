//! What the keys do during a ride.

use coach_session::RideCommand;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// The keys, for the last line of the view.
pub(super) const HINTS: &str =
    "space pause  n next step  b back  +/- 1 %  up/down 5 %  r reference  m matching  q finish";
/// The question asked before a ride is ended.
pub(super) const QUESTION: &str =
    "Finish the ride?  y save it   d delete it   any other key: go on";

/// What a key asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Action {
    /// Nothing, or only the view changed.
    None,
    Ride(RideCommand),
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

    /// Takes a key. `in_progress`: there is a ride that ending would cut short.
    pub(super) fn press(&mut self, key: KeyEvent, in_progress: bool) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return if key.code == KeyCode::Char('c') {
                Action::Interrupt
            } else {
                Action::None
            };
        }
        if std::mem::take(&mut self.asking) {
            return match key.code {
                KeyCode::Char('y') => Action::Ride(RideCommand::Finish),
                KeyCode::Char('d') => Action::Ride(RideCommand::Discard),
                _ => Action::None,
            };
        }
        Action::Ride(match key.code {
            KeyCode::Char(' ') => RideCommand::TogglePause,
            KeyCode::Char('n') => RideCommand::SkipStep,
            KeyCode::Char('b') => RideCommand::Back,
            KeyCode::Char('+' | '=') => RideCommand::AdjustIntensity(1),
            KeyCode::Char('-') => RideCommand::AdjustIntensity(-1),
            KeyCode::Up => RideCommand::AdjustIntensity(5),
            KeyCode::Down => RideCommand::AdjustIntensity(-5),
            KeyCode::Char('r') => RideCommand::SwitchReference,
            KeyCode::Char('m') => RideCommand::ToggleMatching,
            KeyCode::Char('q') if !in_progress => RideCommand::Finish,
            KeyCode::Char('q') => {
                self.asking = true;
                return Action::None;
            }
            _ => return Action::None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(code), KeyModifiers::NONE)
    }

    #[test]
    fn ending_a_ride_is_confirmed() {
        for (answer, action) in [
            ('y', Action::Ride(RideCommand::Finish)),
            ('d', Action::Ride(RideCommand::Discard)),
            ('q', Action::None),
            // Not a pause: any other key only takes the question away.
            (' ', Action::None),
        ] {
            let mut keys = Keys::default();
            assert_eq!(keys.press(key('q'), true), Action::None);
            assert!(keys.is_asking());
            assert_eq!(keys.press(key(answer), true), action, "{answer}");
            assert!(!keys.is_asking());
        }
        // Nothing to lose before the start.
        assert_eq!(
            Keys::default().press(key('q'), false),
            Action::Ride(RideCommand::Finish)
        );
    }

    #[test]
    fn keys_give_commands() {
        let mut keys = Keys::default();
        for (code, command) in [
            (' ', RideCommand::TogglePause),
            ('n', RideCommand::SkipStep),
            ('+', RideCommand::AdjustIntensity(1)),
            ('-', RideCommand::AdjustIntensity(-1)),
        ] {
            assert_eq!(keys.press(key(code), true), Action::Ride(command));
        }
        assert_eq!(keys.press(key('x'), true), Action::None);
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(keys.press(ctrl_c, true), Action::Interrupt);
    }
}
