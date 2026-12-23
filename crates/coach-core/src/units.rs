//! Physical quantities as distinct types, so that watts are never mistaken for
//! beats per minute. Each is a thin wrapper with a public value.

macro_rules! quantity {
    ($(#[$doc:meta])* $name:ident, $inner:ty) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
        pub struct $name(pub $inner);
    };
}

quantity!(
    /// Power in watts. Signed: the Bluetooth power fields are signed.
    #[derive(Eq, Ord, Hash)]
    Watts,
    i16
);
impl Watts {
    /// The nearest whole watt, saturating at the ends of the range; zero for
    /// NaN.
    #[must_use]
    pub fn rounded(watts: f64) -> Self {
        Self(watts.round() as i16)
    }

    /// The value as a float, for calculations.
    #[must_use]
    pub fn as_f64(self) -> f64 {
        f64::from(self.0)
    }
}

quantity!(
    /// Heart rate in beats per minute.
    #[derive(Eq, Ord, Hash)]
    Bpm,
    u16
);
quantity!(
    /// Cadence in revolutions per minute.
    Rpm,
    f32
);
quantity!(
    /// Speed in metres per second.
    MetresPerSecond,
    f32
);
quantity!(
    /// Distance or altitude in metres.
    Metres,
    f64
);
quantity!(
    /// Temperature in degrees Celsius.
    Celsius,
    f32
);
quantity!(
    /// Road gradient in percent (5.0 = 5 %).
    GradePercent,
    f32
);
quantity!(
    /// Share of total power produced by the left leg, in percent.
    LeftBalancePercent,
    f32
);

/// A point in time on the session's monotonic clock, in milliseconds since the
/// session started. The core never reads a clock: callers pass this in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Instant(pub u64);

impl Instant {
    /// Milliseconds elapsed since `earlier`; zero if `earlier` is later.
    #[must_use]
    pub fn millis_since(self, earlier: Instant) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}
