//! Buttons a rider presses on a device, whatever the brand.

/// A button, by what is printed on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Button {
    /// `+`.
    Plus,
    /// `−`.
    Minus,
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// `A`.
    A,
    /// `B`.
    B,
    /// `Y`.
    Y,
    /// `Z`.
    Z,
}

/// A change of gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shift {
    /// To a harder gear.
    Up,
    /// To an easier gear.
    Down,
}

impl Button {
    /// What pressing it does to the gears, if anything. `B` is there for riders who
    /// have only the half of a pair that carries `+`.
    #[must_use]
    pub fn shift(self) -> Option<Shift> {
        match self {
            Self::Plus => Some(Shift::Up),
            Self::Minus | Self::B => Some(Shift::Down),
            Self::Up | Self::Down | Self::Left | Self::Right | Self::A | Self::Y | Self::Z => None,
        }
    }
}

/// A button going down or up. Of a device whose link is lost, nothing is held any
/// more: no release is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ButtonChange {
    /// Which.
    pub button: Button,
    /// It is held from now on; else it is let go.
    pub is_pressed: bool,
}

impl ButtonChange {
    /// The change of gear this asks for: once for each press, when it goes down.
    #[must_use]
    pub fn shift(self) -> Option<Shift> {
        self.is_pressed.then(|| self.button.shift()).flatten()
    }
}
