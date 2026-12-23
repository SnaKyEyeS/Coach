//! A small deterministic random source, so that a simulated ride repeats exactly.

/// SplitMix64 generator.
#[derive(Debug, Clone)]
pub struct Noise(u64);

impl Noise {
    /// A generator with a fixed seed.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// A value in `-1.0..1.0`, triangular around zero.
    pub fn next_signed(&mut self) -> f32 {
        self.next_unit() - self.next_unit()
    }

    fn next_unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // The top 24 bits fit an f32 mantissa exactly.
        (z >> 40) as f32 / (1_u32 << 24) as f32
    }
}
