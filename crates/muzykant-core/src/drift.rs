//! What has changed since an earlier measurement, and which keys or strings fell on their own.

use crate::{KeyIndex, StringIndex, cents_between, diagnosis::median};

/// A fall beyond that of the neighbours. Readings of one piano repeat within about a cent, but
/// beating strings can move a key by 3.5. Not checked on a real piano yet.
pub const FALLEN_CENTS: f64 = 5.0;
/// The whole piano moves with the humidity, and its middle differently than its ends.
const NEIGHBOURS: u8 = 6;
const ENOUGH_NEIGHBOURS: usize = 3;

/// One pitch of one thing, measured at some time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub key: KeyIndex,
    /// `None` for a whole key. Only a string that sounded alone has a number.
    pub string: Option<StringIndex>,
    pub f1_hz: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fallen {
    pub key: KeyIndex,
    pub string: Option<StringIndex>,
    /// Its own change, below zero.
    pub cents: f64,
    /// Median change of its neighbours.
    pub around_cents: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drift {
    pub compared: usize,
    pub median_cents: f64,
    /// The worst first.
    pub fallen: Vec<Fallen>,
}

/// `None` when nothing was measured both times. Each thing should appear once on each side.
pub fn drift(before: &[Heard], now: &[Heard]) -> Option<Drift> {
    let changes: Vec<(Heard, f64)> = now
        .iter()
        .filter_map(|n| {
            let b = before.iter().find(|b| (b.key, b.string) == (n.key, n.string))?;
            Some((*n, cents_between(n.f1_hz, b.f1_hz)))
        })
        .collect();
    let median_cents = median(changes.iter().map(|(_, c)| *c).collect())?;
    let around = |key: KeyIndex| {
        let others = || changes.iter().filter(move |(h, _)| h.key != key);
        let near = others().filter(|(h, _)| h.key.get().abs_diff(key.get()) <= NEIGHBOURS);
        let near: Vec<f64> = near.map(|(_, c)| *c).collect();
        let used = if near.len() >= ENOUGH_NEIGHBOURS {
            near
        } else {
            others().map(|(_, c)| *c).collect()
        };
        median(used).filter(|_| others().count() >= ENOUGH_NEIGHBOURS)
    };
    let mut fallen: Vec<Fallen> = changes
        .iter()
        .filter_map(|(h, cents)| {
            let around_cents = around(h.key)?;
            let own = Fallen { key: h.key, string: h.string, cents: *cents, around_cents };
            (*cents < 0.0 && cents - around_cents < -FALLEN_CENTS).then_some(own)
        })
        .collect();
    fallen.sort_by(|a, b| (a.cents - a.around_cents).total_cmp(&(b.cents - b.around_cents)));
    Some(Drift { compared: changes.len(), median_cents, fallen })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TargetCurve, shift_cents};

    fn piano(cents: impl Fn(u8) -> f64) -> Vec<Heard> {
        let curve = TargetCurve::typical(440.0);
        let heard = |key: KeyIndex| {
            let f1_hz = shift_cents(curve.f1_hz(key), cents(key.get()));
            Heard { key, string: None, f1_hz }
        };
        KeyIndex::all().map(heard).collect()
    }

    #[test]
    fn a_dry_winter_moves_the_whole_piano_but_no_pin_is_blamed() {
        // The middle falls most, and every reading is off by up to a cent.
        let winter = |k: u8| -12.0 * (f64::from(k) / 28.0).sin().abs() + f64::from(k % 3) - 1.0;
        let d = drift(&piano(|_| 0.0), &piano(winter)).unwrap();
        assert!(d.median_cents < -5.0 && d.compared == 88);
        assert!(d.fallen.is_empty(), "{:?}", d.fallen);
    }

    #[test]
    fn keys_that_fell_more_than_their_neighbours_are_found() {
        let now = piano(|k| match k {
            40 => -11.0,
            60 => -30.0,
            // Went up, or was tuned: no pin lets go upwards.
            70 => 25.0,
            _ => -2.0,
        });
        let d = drift(&piano(|_| 0.0), &now).unwrap();
        let found: Vec<_> = d.fallen.iter().map(|f| f.key.get()).collect();
        assert_eq!(found, [60, 40]);
        assert!((d.fallen[1].cents + 11.0).abs() < 1e-6);
        assert!((d.fallen[1].around_cents + 2.0).abs() < 1e-6);
    }

    #[test]
    fn too_little_to_compare_blames_nobody() {
        let (a, b) = (piano(|_| 0.0), piano(|_| -20.0));
        assert_eq!(drift(&a[..0], &b), None);
        assert!(drift(&a[..3], &b).unwrap().fallen.is_empty());
        // A whole key is never compared with a string of it.
        let string = Heard { string: StringIndex::new(1), ..a[0] };
        assert_eq!(drift(&[string], &b), None);
    }
}
