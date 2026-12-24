//! Made-up ride numbers that change at 10 Hz.

pub struct Live {
    pub tick: u64,
    pub power: u32,
    pub heart_rate: u32,
    pub cadence: u32,
    pub speed: f32,
    /// Power of the last 60 s, one value per tick.
    pub history: Vec<f32>,
}

fn power_at(tick: i64) -> f32 {
    let t = tick as f32 * 0.1;
    let base = if (t as i64 / 20) % 2 == 0 { 215.0 } else { 165.0 };
    base + 14.0 * (t * 1.7).sin() + 7.0 * (t * 6.1).sin() + 4.0 * (t * 17.0).cos()
}

impl Live {
    pub fn at(seconds: f32) -> Self {
        let tick = (seconds * 10.0) as i64;
        let t = tick as f32 * 0.1;
        Self {
            tick: tick as u64,
            power: power_at(tick) as u32,
            heart_rate: (148.0 + 6.0 * (t * 0.21).sin()) as u32,
            cadence: (90.0 + 4.0 * (t * 0.9).sin()) as u32,
            speed: 32.0 + 3.0 * (t * 0.33).sin(),
            history: (tick - 599..=tick).map(power_at).collect(),
        }
    }
}

pub const CHART_MIN: f32 = 100.0;
pub const CHART_MAX: f32 = 260.0;
pub const TARGET: f32 = 190.0;
