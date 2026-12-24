//! Chance that can be repeated: the generator SplitMix64 (Steele, Lea and Flood 2014,
//! "Fast splittable pseudorandom number generators").

use serde::{Deserialize, Serialize};

/// A stream of numbers that only its start decides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Chance(u64);

impl Chance {
    /// The stream of this number among those of a seed.
    pub(super) fn new(seed: u32, stream: u32) -> Self {
        Self(Self(u64::from(seed) << 32 | u64::from(stream)).next())
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Any number from 0 to 1, without the 1.
    pub(super) fn share(&mut self) -> f64 {
        // The 53 bits that a float has.
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Any number between these two.
    pub(super) fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.share()
    }

    /// True so often: never at 0, always at 1.
    pub(super) fn happens(&mut self, probability: f64) -> bool {
        self.share() < probability
    }

    /// Puts things in any order.
    pub(super) fn shuffle<T>(&mut self, things: &mut [T]) {
        for last in (1..things.len()).rev() {
            let other = (self.share() * (last + 1) as f64) as usize;
            things.swap(last, other.min(last));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_known_generator() {
        // The first numbers of SplitMix64 from 1234567, as published with it.
        let mut chance = Chance(1_234_567);
        let found = [chance.next(), chance.next(), chance.next()];
        assert_eq!(
            found,
            [
                6_457_827_717_110_365_317,
                3_203_168_211_198_807_973,
                9_817_491_932_198_370_423
            ]
        );
    }

    #[test]
    fn it_is_even_and_no_two_streams_are_the_same() {
        let mean = |mut chance: Chance| (0..10_000).map(|_| chance.share()).sum::<f64>() / 1e4;
        let (one, other) = (Chance::new(7, 0), Chance::new(7, 1));
        assert_ne!(one, other);
        assert_ne!(one, Chance::new(8, 0));
        for chance in [one, other] {
            assert!((mean(chance) - 0.5).abs() < 0.02);
        }
    }

    #[test]
    fn a_shuffle_puts_everything_everywhere() {
        let mut chance = Chance::new(3, 0);
        let mut counts = [[0; 5]; 5];
        for _ in 0..5000 {
            let mut things = [0, 1, 2, 3, 4];
            chance.shuffle(&mut things);
            for (place, thing) in things.into_iter().enumerate() {
                counts[place][thing] += 1;
            }
        }
        assert!(
            counts
                .iter()
                .flatten()
                .all(|count| (880..1120).contains(count))
        );
    }
}
