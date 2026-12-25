//! Which riders ride together.

use super::shelter::BICYCLE_LENGTH;
use super::sight::Seen;

/// A gap larger than this, in metres, parts two groups. There is hardly any shelter left
/// across it.
const PARTED: f64 = 10.0;

/// The groups on the road, from the front to the back. Who is home is in none.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Groups {
    /// The group of each rider.
    of: Vec<Option<usize>>,
    /// The riders of each group, the foremost first.
    members: Vec<Vec<usize>>,
}

impl Groups {
    /// `order` is all riders from the front to the back.
    pub(super) fn new(order: &[usize], riders: &[Seen]) -> Self {
        let mut of = vec![None; riders.len()];
        let mut members: Vec<Vec<usize>> = Vec::new();
        let mut last = f64::INFINITY;
        for &index in order.iter().filter(|index| !riders[**index].is_home) {
            let along = riders[index].place.along_m;
            match members.last_mut() {
                Some(group) if last - along <= PARTED + BICYCLE_LENGTH => group.push(index),
                _ => members.push(vec![index]),
            }
            of[index] = members.len().checked_sub(1);
            last = along;
        }
        Self { of, members }
    }

    /// The group that a rider is in, counted from the front.
    pub(super) fn of(&self, rider: usize) -> Option<usize> {
        self.of.get(rider).copied().flatten()
    }

    pub(super) fn all(&self) -> &[Vec<usize>] {
        &self.members
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::race::shelter::Place;

    fn at(along_m: f64, is_home: bool) -> Seen {
        Seen {
            place: Place {
                along_m,
                aside_m: 0.0,
            },
            speed: 10.0,
            gaining: 0.0,
            falls_back: false,
            comes_through: false,
            attacks: false,
            stands: false,
            is_home,
        }
    }

    #[test]
    fn a_gap_parts_them() {
        let riders = [
            at(100.0, false),
            at(150.0, true),
            at(88.4, false),
            at(76.6, false),
            at(70.0, false),
        ];
        let groups = Groups::new(&[1, 0, 2, 3, 4], &riders);
        assert_eq!(groups.all(), [vec![0, 2], vec![3, 4]]);
        assert_eq!(groups.of(1), None);
        assert_eq!(groups.of(4), Some(1));
        assert!(Groups::new(&[1], &riders).all().is_empty());
    }
}
