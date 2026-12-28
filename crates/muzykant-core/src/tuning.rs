//! What to turn next, and when to stop turning.

use crate::{KeyIndex, StringIndex, StringMap, cents_between};
use serde::{Deserialize, Serialize};

/// Good enough against the curve.
pub const TARGET_TOLERANCE_CENTS: f64 = 1.0;
/// Good enough against the first string of the same key. Unisons are the most audible.
pub const UNISON_TOLERANCE_CENTS: f64 = 0.5;

// Safety limits (ADR 0005). Changing any of them needs an ADR and a test.

/// Until the string has answered, nobody knows whose pin the lever is on, so the first turns
/// are small in either direction.
pub const PROBE_STEP_CENTS: f64 = 5.0;
/// Most a string may be raised in one action; a longer way is split into steps.
pub const MAX_STEP_UP_CENTS: f64 = 25.0;
/// Further below the target than this is not a job for fine tuning.
pub const MAX_TOTAL_UP_CENTS: f64 = 60.0;
/// A string this far above its target is on its way to breaking.
pub const MAX_OVER_TARGET_CENTS: f64 = 8.0;
/// Strikes without a response before the pin is taken for the wrong one.
pub const MAX_DEAD_STRIKES: u32 = 2;
/// Readings in a row that may fail before turning has to stop.
pub const MAX_BLIND_STRIKES: u32 = 1;
/// A move this far the wrong way means the wrong direction or the wrong pin.
pub const MAX_WRONG_WAY_CENTS: f64 = 2.0;
/// Firm strikes a turned string has to survive, hands off the lever (ADR 0007).
pub const HOLD_STRIKES: u32 = 2;
/// A string that moves further than this between them is still settling.
pub const HOLD_DRIFT_CENTS: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Goal {
    /// The first string of a key goes to the target curve.
    Curve,
    /// The others go to the first one as it was measured, not to the curve.
    Unison,
}

/// One string to bring to one pitch, alone, with the rest of its key muted.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub key: KeyIndex,
    pub string: StringIndex,
    pub of: u8,
    pub goal: Goal,
}

impl Task {
    /// Strings that must be muted.
    pub fn mutes(&self) -> Vec<StringIndex> {
        (1..=self.of).filter_map(StringIndex::new).filter(|s| *s != self.string).collect()
    }

    pub fn tolerance_cents(&self) -> f64 {
        match self.goal {
            Goal::Curve => TARGET_TOLERANCE_CENTS,
            Goal::Unison => UNISON_TOLERANCE_CENTS,
        }
    }
}

/// Keys in tuning order: the temperament octave F3–F4, up to C8, then down to A0.
pub fn key_order() -> impl Iterator<Item = KeyIndex> {
    (33..=88u8).chain((1..33).rev()).filter_map(KeyIndex::new)
}

/// Strings of one key in tuning order: the middle one first, because it is the easiest
/// to leave alone with a mute on each side.
pub fn string_tasks(key: KeyIndex, map: &StringMap) -> Vec<Task> {
    let of = map.strings(key);
    let order: &[u8] = match of {
        1 => &[1],
        2 => &[1, 2],
        _ => &[2, 1, 3],
    };
    let goal = |i| if i == 0 { Goal::Curve } else { Goal::Unison };
    let strings = order.iter().filter_map(|s| StringIndex::new(*s)).enumerate();
    strings.map(|(i, string)| Task { key, string, of, goal: goal(i) }).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Tighten,
    Loosen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// The pin is being turned and this string does not answer: probably another pin.
    NoResponse,
    WrongWay,
    TooHigh,
    /// The sound could not be read, so nobody knows what the string is doing.
    Blind,
    /// Too far below the target for fine tuning.
    TooLow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// Strike the key without touching the pin.
    Strike,
    /// Turn a little, then strike again.
    Turn {
        op: Op,
        /// How far to go in this step.
        step_cents: f64,
        /// How far the target is; more than the step when the way is split.
        left_cents: f64,
    },
    /// In tune, but the pin was turned: strike firmly without touching the lever.
    Hold {
        strikes_left: u32,
    },
    Done,
    /// Take the hand off the lever. Holds until [`Guard::resume`].
    Stop(StopReason),
}

/// Watches one string while its pin is being turned. It cannot see the lever: it only knows
/// what it asked for and what the string did.
#[derive(Clone, Debug)]
pub struct Guard {
    target_hz: f64,
    tolerance_cents: f64,
    last_cents: Option<f64>,
    /// The string has followed the pin at least once.
    answered: bool,
    dead: u32,
    blind: u32,
    /// A pin nobody has touched has nothing to prove.
    turned: bool,
    slipped_cents: Option<f64>,
    order: Order,
}

impl Guard {
    pub fn new(target_hz: f64, tolerance_cents: f64) -> Self {
        Self {
            target_hz,
            tolerance_cents,
            last_cents: None,
            answered: false,
            dead: 0,
            blind: 0,
            turned: false,
            slipped_cents: None,
            order: Order::Strike,
        }
    }

    pub fn order(&self) -> Order {
        self.order
    }

    /// The user has checked the pin and the mutes. Starts over with a strike, so nothing
    /// is turned before the string has been heard again.
    pub fn resume(&mut self) {
        // Whatever made it stop, the lever has been on some pin.
        *self = Self { turned: true, ..Self::new(self.target_hz, self.tolerance_cents) };
    }

    /// How far the string moved by itself when it was being checked, if it just did.
    pub fn slipped_cents(&self) -> Option<f64> {
        self.slipped_cents
    }

    /// Reading of a strike, or `None` when it was rejected.
    pub fn on_strike(&mut self, f1_hz: Option<f64>) -> Order {
        if !matches!(self.order, Order::Stop(_)) {
            self.order = self.judge(f1_hz);
            self.turned |= matches!(self.order, Order::Turn { .. });
        }
        self.order
    }

    fn judge(&mut self, f1_hz: Option<f64>) -> Order {
        let Some(hz) = f1_hz else {
            self.blind += 1;
            // Before anything is turned a failed strike is harmless.
            let turning = matches!(self.order, Order::Turn { .. });
            return if turning && self.blind > MAX_BLIND_STRIKES {
                Order::Stop(StopReason::Blind)
            } else if turning || matches!(self.order, Order::Hold { .. }) {
                self.order
            } else {
                Order::Strike
            };
        };
        self.blind = 0;
        let cents = cents_between(hz, self.target_hz);
        let before = self.last_cents.replace(cents);
        if cents > MAX_OVER_TARGET_CENTS && before.is_some_and(|b| cents > b + 0.5) {
            return Order::Stop(StopReason::TooHigh);
        }
        if cents < -MAX_TOTAL_UP_CENTS {
            return Order::Stop(StopReason::TooLow);
        }
        let holding = match self.order {
            Order::Hold { strikes_left } => Some(strikes_left),
            _ => None,
        };
        let in_tune = cents.abs() <= self.tolerance_cents;
        let drift = before.filter(|_| holding.is_some()).map(|b| cents - b);
        self.slipped_cents = drift.filter(|d| !in_tune || d.abs() > HOLD_DRIFT_CENTS);
        if in_tune {
            return match holding {
                _ if !self.turned => Order::Done,
                Some(left) if self.slipped_cents.is_none() && left <= 1 => Order::Done,
                Some(left) if self.slipped_cents.is_none() => {
                    Order::Hold { strikes_left: left - 1 }
                }
                _ => Order::Hold { strikes_left: HOLD_STRIKES },
            };
        }
        if let (Order::Turn { op, step_cents, .. }, Some(before)) = (self.order, before) {
            let moved = match op {
                Op::Tighten => cents - before,
                Op::Loosen => before - cents,
            };
            if moved < -MAX_WRONG_WAY_CENTS {
                return Order::Stop(StopReason::WrongWay);
            }
            // A tenth of the way, but never less than the noise of a reading.
            if moved < (step_cents * 0.1).max(0.3) {
                self.dead += 1;
                if self.dead >= MAX_DEAD_STRIKES {
                    return Order::Stop(StopReason::NoResponse);
                }
            } else {
                self.dead = 0;
                self.answered = true;
            }
        }
        let left_cents = cents.abs();
        let (op, limit) = if cents < 0.0 {
            (Op::Tighten, MAX_STEP_UP_CENTS)
        } else {
            (Op::Loosen, f64::INFINITY)
        };
        let limit = if self.answered { limit } else { PROBE_STEP_CENTS };
        Order::Turn { op, step_cents: left_cents.min(limit), left_cents }
    }
}

/// Which of several visible pitches moved between two strikes with all strings open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moved {
    Nothing,
    /// This pitch belongs to the string whose pin was turned.
    One {
        from_hz: f64,
        to_hz: f64,
    },
    /// Two explanations fit, a string is hidden, or everything moved.
    Unclear,
}

/// Pitches are first partials, lowest first, as in [`crate::Chorus`]. It answers only when
/// both strikes show every string: with one hidden, any of them could be the one that moved.
pub fn moved_string(before: &[f64], after: &[f64], strings: u8, noise_cents: f64) -> Moved {
    let n = usize::from(strings);
    if before.len() != n || after.len() != n || n < 2 {
        return Moved::Unclear;
    }
    let near = |a: f64, b: f64| cents_between(a, b).abs() <= noise_cents;
    if before.iter().zip(after).all(|(a, b)| near(*a, *b)) {
        return Moved::Nothing;
    }
    // Try every pair as "this one moved to there"; the rest must stay in place.
    let rest = |v: &[f64], skip: usize| -> Vec<f64> {
        v.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, f)| *f).collect()
    };
    let mut found = Vec::new();
    for i in 0..n {
        for j in 0..n {
            let still = rest(before, i).iter().zip(rest(after, j)).all(|(a, b)| near(*a, b));
            if still {
                found.push((before[i], after[j]));
            }
        }
    }
    match found.as_slice() {
        [(from_hz, to_hz)] => Moved::One { from_hz: *from_hz, to_hz: *to_hz },
        _ => Moved::Unclear,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shift_cents;
    use proptest::prelude::*;

    const TARGET: f64 = 440.0;

    fn guard(first: f64) -> Guard {
        let mut g = Guard::new(TARGET, 1.0);
        strike(&mut g, first);
        g
    }

    fn strike(g: &mut Guard, cents: f64) -> Order {
        g.on_strike(Some(shift_cents(TARGET, cents)))
    }

    fn turn(order: Order) -> (Op, f64) {
        match order {
            Order::Turn { op, step_cents, .. } => (op, step_cents),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn nothing_is_turned_before_the_string_is_heard() {
        let mut g = Guard::new(TARGET, 1.0);
        assert_eq!(g.order(), Order::Strike);
        assert_eq!(g.on_strike(None), Order::Strike);
        assert_eq!(turn(strike(&mut g, -6.4)).0, Op::Tighten);
        assert_eq!(strike(&mut g, -0.5), Order::Hold { strikes_left: HOLD_STRIKES });
    }

    #[test]
    fn a_turned_string_has_to_survive_firm_strikes() {
        let mut g = guard(-6.0);
        assert_eq!(strike(&mut g, 0.1), Order::Hold { strikes_left: 2 });
        assert_eq!(strike(&mut g, 0.0), Order::Hold { strikes_left: 1 });
        // A strike that could not be read proves nothing either way.
        assert_eq!(g.on_strike(None), Order::Hold { strikes_left: 1 });
        assert_eq!(strike(&mut g, 0.1), Order::Done);
        // Nobody has turned this one.
        assert_eq!(guard(0.3).order(), Order::Done);
    }

    #[test]
    fn a_string_that_slips_is_tuned_again() {
        let mut g = guard(-6.0);
        strike(&mut g, 0.6);
        // Still in tune, but on the move, so the count starts again.
        assert_eq!(strike(&mut g, -0.4), Order::Hold { strikes_left: HOLD_STRIKES });
        assert!((g.slipped_cents().unwrap() + 1.0).abs() < 1e-6);
        assert_eq!(strike(&mut g, -0.5), Order::Hold { strikes_left: 1 });
        assert_eq!(g.slipped_cents(), None);
        assert_eq!(turn(strike(&mut g, -3.0)).0, Op::Tighten);
        assert!((g.slipped_cents().unwrap() + 2.5).abs() < 1e-6);
        // Slipping is not the answer to a turn, so it does not count as the wrong way.
        assert_eq!(strike(&mut g, 0.0), Order::Hold { strikes_left: HOLD_STRIKES });
    }

    #[test]
    fn a_stop_does_not_excuse_a_string_from_the_check() {
        let mut g = guard(-12.0);
        assert_eq!(strike(&mut g, 9.0), Order::Stop(StopReason::TooHigh));
        g.resume();
        assert_eq!(strike(&mut g, 0.0), Order::Hold { strikes_left: HOLD_STRIKES });
    }

    #[test]
    fn a_pin_without_response_is_the_wrong_pin() {
        let mut g = guard(-12.0);
        turn(strike(&mut g, -11.9));
        assert_eq!(strike(&mut g, -12.1), Order::Stop(StopReason::NoResponse));
        // Even a perfect reading does not lift the stop: the user has to look first.
        assert_eq!(strike(&mut g, 0.0), Order::Stop(StopReason::NoResponse));
        g.resume();
        assert_eq!(g.order(), Order::Strike);
    }

    #[test]
    fn slow_progress_is_not_a_dead_pin() {
        let mut g = guard(-12.0);
        for cents in [-10.0, -8.0, -6.0, -4.5, -3.0, -2.0] {
            turn(strike(&mut g, cents));
        }
    }

    #[test]
    fn moving_the_wrong_way_stops() {
        assert_eq!(strike(&mut guard(-12.0), -15.0), Order::Stop(StopReason::WrongWay));
        assert_eq!(strike(&mut guard(5.0), 7.5), Order::Stop(StopReason::WrongWay));
    }

    #[test]
    fn overshoot_stops_but_a_sharp_string_may_be_loosened() {
        assert_eq!(strike(&mut guard(-12.0), 9.0), Order::Stop(StopReason::TooHigh));
        let mut g = guard(15.0);
        assert_eq!(turn(g.order()), (Op::Loosen, turn(g.order()).1));
        turn(strike(&mut g, 9.5));
        assert_eq!(strike(&mut g, 0.3), Order::Hold { strikes_left: HOLD_STRIKES });
    }

    #[test]
    fn losing_the_sound_while_turning_stops() {
        let mut g = guard(-12.0);
        turn(g.on_strike(None));
        assert_eq!(g.on_strike(None), Order::Stop(StopReason::Blind));
    }

    #[test]
    fn a_long_way_up_is_split_and_a_very_long_one_refused() {
        let mut g = guard(-40.0);
        assert_eq!(turn(g.order()), (Op::Tighten, PROBE_STEP_CENTS));
        assert_eq!(turn(strike(&mut g, -36.0)), (Op::Tighten, MAX_STEP_UP_CENTS));
        assert_eq!(turn(guard(30.0).order()), (Op::Loosen, PROBE_STEP_CENTS));
        assert_eq!(guard(-70.0).order(), Order::Stop(StopReason::TooLow));
    }

    proptest! {
        /// Whatever the string does, the guard never asks to raise one that is too high,
        /// nor to raise by more than the limit.
        #[test]
        fn never_tightens_past_the_limits(path in prop::collection::vec(
            prop::option::weighted(0.9, -80.0..40.0f64), 1..30,
        )) {
            let mut g = Guard::new(TARGET, 1.0);
            for cents in path {
                let order = g.on_strike(cents.map(|c| shift_cents(TARGET, c)));
                if let (Order::Turn { op: Op::Tighten, step_cents, .. }, Some(c)) = (order, cents) {
                    prop_assert!(c < 0.0 && step_cents <= MAX_STEP_UP_CENTS + 1e-9);
                    prop_assert!(c + step_cents <= 1e-6);
                }
            }
        }
    }

    #[test]
    fn order_covers_the_keyboard_and_starts_with_the_temperament_octave() {
        let keys: Vec<u8> = key_order().map(KeyIndex::get).collect();
        assert_eq!((keys[0], keys[12], keys[55], keys[56], keys[87]), (33, 45, 88, 32, 1));
        let unique: std::collections::HashSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), 88);
    }

    #[test]
    fn middle_string_goes_first_and_the_others_follow_it() {
        let tasks = string_tasks(KeyIndex::A4, &StringMap::default());
        let what: Vec<_> = tasks.iter().map(|t| (t.string.get(), t.goal)).collect();
        assert_eq!(what, [(2, Goal::Curve), (1, Goal::Unison), (3, Goal::Unison)]);
        let mutes: Vec<u8> = tasks[0].mutes().iter().map(|s| s.get()).collect();
        assert_eq!(mutes, [1, 3]);
        assert!(string_tasks(KeyIndex::FIRST, &StringMap::default())[0].mutes().is_empty());
    }

    #[test]
    fn moved_string_is_named_only_when_there_is_one_explanation() {
        let hz = |c: &[f64]| c.iter().map(|c| shift_cents(TARGET, *c)).collect::<Vec<_>>();
        let ask = |a: &[f64], b: &[f64]| moved_string(&hz(a), &hz(b), 3, 1.0);
        let is = |m: Moved, from: f64, to: f64| {
            matches!(m, Moved::One { from_hz, to_hz }
                if (cents_between(from_hz, TARGET) - from).abs() < 1e-6
                    && (cents_between(to_hz, TARGET) - to).abs() < 1e-6)
        };
        assert!(is(ask(&[-20.0, -8.0, 0.0], &[-14.0, -8.0, 0.0]), -20.0, -14.0));
        // It overtakes another string on the way.
        assert!(is(ask(&[-20.0, -8.0, 0.0], &[-8.0, -4.0, 0.0]), -20.0, -4.0));
        assert_eq!(ask(&[-20.0, -8.0, 0.0], &[-20.3, -7.8, 0.2]), Moved::Nothing);
        assert_eq!(ask(&[-20.0, -8.0, 0.0], &[-14.0, -3.0, 0.0]), Moved::Unclear);
        assert_eq!(ask(&[-8.0, 0.0], &[-4.0, 0.0]), Moved::Unclear);
    }
}
