//! A simulated tuner with an unsteady hand follows the orders on a virtual piano.
#![allow(clippy::unwrap_used, clippy::panic)]

use muzykant_core::{
    Analyzer, KeyIndex, Request, StringMap, TargetCurve, cents_between,
    tuning::{Goal, Guard, Op, Order, PROBE_STEP_CENTS, StopReason, string_tasks},
};
use muzykant_synth::{Rng, VirtualPiano};

struct Tuner {
    piano: VirtualPiano,
    analyzer: Analyzer,
    hand: Rng,
    /// Puts the lever on the pin of the string next to the right one.
    wrong_pin: bool,
    /// The pin gives way at the first firm strike, once for each string.
    slips_cents: f64,
}

impl Tuner {
    fn listen(&mut self, key: KeyIndex, string: usize, expected_hz: f64) -> Option<f64> {
        let open = std::array::from_fn(|i| i == string);
        let x = self.piano.strike(key.get(), open, 1.4, 48_000);
        let request = Request { expected_hz, ..Request::new(key, 440.0, 1) };
        self.analyzer.measure(&x[12_000..], 48e3, &request).ok().map(|m| m.f1_hz)
    }

    /// Follows orders until the string is done or the guard stops. Returns the last pitch.
    fn tune(
        &mut self,
        key: KeyIndex,
        string: usize,
        target: f64,
        tol: f64,
    ) -> Result<f64, StopReason> {
        let mut guard = Guard::new(target, tol);
        let mut slip = self.slips_cents;
        for _ in 0..40 {
            let heard = self.listen(key, string, target);
            match guard.on_strike(heard) {
                Order::Strike => {}
                Order::Hold { .. } => {
                    self.piano.turn(key.get(), string, -std::mem::take(&mut slip));
                }
                Order::Turn { op, step_cents, .. } => {
                    // The hand does 60–115% of what it should, plus some slip.
                    let done = step_cents * self.hand.range(0.6, 1.15) + 0.15 * self.hand.normal();
                    let sign = if op == Op::Tighten { 1.0 } else { -1.0 };
                    let pin = if self.wrong_pin { (string + 1) % 3 } else { string };
                    self.piano.turn(key.get(), pin, sign * done);
                }
                Order::Done => return Ok(heard.unwrap()),
                Order::Stop(reason) => return Err(reason),
            }
        }
        panic!("{key:?} string {string} never finished");
    }
}

fn tuner(seed: u64) -> Tuner {
    Tuner {
        piano: VirtualPiano::out_of_tune(seed, 440.0),
        analyzer: Analyzer::default(),
        hand: Rng::new(seed),
        wrong_pin: false,
        slips_cents: 0.0,
    }
}

#[test]
fn temperament_octave_ends_in_tune() {
    let curve = TargetCurve::typical(440.0);
    let map = StringMap::default();
    for (seed, slips_cents) in [(3, 0.0), (4, 0.0), (3, 2.5)] {
        let mut t = Tuner { slips_cents, ..tuner(seed) };
        for key in (33..=45).filter_map(KeyIndex::new) {
            let mut first = None;
            for task in string_tasks(key, &map) {
                let target = match task.goal {
                    Goal::Curve => curve.f1_hz(key),
                    Goal::Unison => first.unwrap(),
                };
                let string = usize::from(task.string.get()) - 1;
                let hz = t.tune(key, string, target, task.tolerance_cents()).unwrap();
                first.get_or_insert(hz);
            }
            // Judged by the true strings, not by our own measurement.
            let f = t.piano.strings_hz(key.get());
            let (lo, hi) = f.iter().fold((f64::MAX, 0.0f64), |(l, h), f| (l.min(*f), h.max(*f)));
            assert!(cents_between(hi, lo) <= 1.0 + 0.2, "{key:?}: {f:?}");
            assert!(f.iter().all(|f| curve.offset_cents(key, *f).abs() < 2.0), "{key:?}");
        }
    }
}

#[test]
fn lever_on_the_wrong_pin_is_stopped_before_it_does_harm() {
    let curve = TargetCurve::typical(440.0);
    let mut caught = 0;
    for key in (40..=60).filter_map(KeyIndex::new) {
        let mut t = tuner(5);
        t.wrong_pin = true;
        let target = curve.f1_hz(key);
        let before = t.piano.strings_hz(key.get()).to_vec();
        if cents_between(before[1], target).abs() < 1.5 {
            continue;
        }
        assert_eq!(t.tune(key, 1, target, 1.0), Err(StopReason::NoResponse), "{key:?}");
        // The neighbour was moved by two probing steps at most.
        let moved = cents_between(t.piano.strings_hz(key.get())[2], before[2]).abs();
        assert!(moved <= 2.0 * 1.15 * PROBE_STEP_CENTS + 1.0, "{key:?}: {moved}");
        caught += 1;
    }
    assert!(caught >= 10, "only {caught} cases");
}

/// Whoever learns on the virtual piano must get past the diagnosis.
#[test]
fn practice_piano_may_be_fine_tuned() {
    let piano = VirtualPiano::out_of_tune(7, 440.0);
    let curve = TargetCurve::typical(440.0);
    let mut cents: Vec<f64> = KeyIndex::all()
        .flat_map(|k| {
            piano.strings_hz(k.get()).iter().map(|f| curve.offset_cents(k, *f)).collect::<Vec<_>>()
        })
        .collect();
    cents.sort_by(f64::total_cmp);
    let (lo, median, hi) = (cents[0], cents[cents.len() / 2], cents[cents.len() - 1]);
    println!("{lo:.1} {median:.1} {hi:.1}");
    assert!(median.abs() < 20.0 && lo > -60.0, "{lo} {median}");
}
