//! Tuning string by string. Plain logic around the guard: which string is next, whether the
//! mutes have been confirmed, and what is worth saving.

use muzykant_core::{
    KeyIndex, Measurement, StringIndex, TargetCurve,
    diagnosis::{KeyState, Spread, Verdict, verdict},
    job::Job,
    tuning::{Goal, Guard, Order, Task, UNISON_TOLERANCE_CENTS},
};
use muzykant_store::{Action, Piano};

/// A string left within a cent of its target cannot be stored further from the curve than
/// this. If it is, the record is damaged and other strings must not follow it.
const BELIEVABLE_CENTS: f64 = 5.0;

fn waits_for_strip(task: &Task) -> bool {
    task.of == 3 && task.goal == Goal::Unison
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    Open,
    /// Pitch at which the string was left.
    Done(f64),
    Skipped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ear {
    /// Waits for the user to say that the mutes and the lever are in place.
    Closed,
    /// Waits for a new strike; the old one may still be ringing.
    Waiting,
    Open,
}

/// All strings of a key together, as they will be played. It says how the key is, never
/// which string is off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Check {
    pub key: KeyIndex,
    pub offset_cents: f64,
    pub spread: Spread,
}

#[derive(Clone, Debug)]
struct Whole {
    key: KeyIndex,
    of: u8,
    /// Where to look for the next string.
    from: usize,
    failed: Option<Check>,
}

#[derive(Clone, Debug)]
pub struct Work {
    pub piano: Piano,
    pub run: i64,
    pub curve: TargetCurve,
    tasks: Vec<Task>,
    marks: Vec<Mark>,
    at: Option<usize>,
    /// Middle strings go first, with felt between the others.
    strip: bool,
    /// A key to be done all over again, before going on with the rest.
    again: Option<KeyIndex>,
    /// The key is being checked with its mutes out. Then there is no string in hand.
    whole: Option<Whole>,
    passed: Option<Check>,
    guard: Guard,
    from_hz: Option<f64>,
    ear: Ear,
}

impl Work {
    /// `states` come from the diagnosis; `done` holds strings finished before a break.
    pub fn new(
        piano: Piano,
        run: i64,
        curve: TargetCurve,
        job: Job,
        states: &[KeyState],
        done: &[(KeyIndex, StringIndex, f64)],
    ) -> Self {
        let tasks = job.tasks(&piano.profile.map, states);
        let mark = |t: &Task| {
            let hz = done.iter().rev().find(|(k, s, _)| (*k, *s) == (t.key, t.string));
            let near = |hz: f64| curve.offset_cents(t.key, hz).abs() <= BELIEVABLE_CENTS;
            hz.filter(|(.., hz)| near(*hz)).map_or(Mark::Open, |(.., hz)| Mark::Done(*hz))
        };
        let marks = tasks.iter().map(mark).collect();
        let guard = Guard::new(curve.a4_hz, 0.0);
        let mut w = Self {
            piano,
            run,
            curve,
            tasks,
            marks,
            at: None,
            strip: job.uses_strip(),
            again: None,
            whole: None,
            passed: None,
            guard,
            from_hz: None,
            ear: Ear::Closed,
        };
        w.advance(0);
        w
    }

    /// Goes to the next open string, looking from this one on.
    fn advance(&mut self, from: usize) {
        let open = |i: &usize| self.marks[*i] == Mark::Open;
        let n = self.tasks.len();
        let same = (0..n).filter(open).find(|i| Some(self.tasks[*i].key) == self.again);
        let onward = || (0..n).map(|i| (from + i) % n).filter(open);
        // While the felt is in, nothing that it mutes can be tuned.
        let felt = |i: &usize| self.strip && waits_for_strip(&self.tasks[*i]);
        let next = same.or_else(|| onward().find(|i| !felt(i))).or_else(|| onward().next());
        if same.is_none() {
            self.again = None;
        }
        self.enter(next);
    }

    fn enter(&mut self, at: Option<usize>) {
        self.at = at;
        self.whole = None;
        self.from_hz = None;
        self.ear = Ear::Closed;
        if at.is_some() {
            self.guard = Guard::new(self.target_hz(), self.tolerance_cents());
        }
    }

    /// The key in hand; `None` when there is nothing left to do.
    pub fn key(&self) -> Option<KeyIndex> {
        self.whole.as_ref().map(|w| w.key).or(self.task().map(|t| t.key))
    }

    pub fn sounding(&self) -> u8 {
        self.whole.as_ref().map_or(1, |w| w.of)
    }

    pub fn is_whole(&self) -> bool {
        self.whole.is_some()
    }

    /// Why the whole key did not pass.
    pub fn failed(&self) -> Option<Check> {
        self.whole.as_ref().and_then(|w| w.failed)
    }

    /// The last key that passed, until the next string is begun.
    pub fn passed(&self) -> Option<Check> {
        self.passed
    }

    /// `None` when every string is done or skipped, or when a whole key is being checked.
    pub fn task(&self) -> Option<&Task> {
        self.at.map(|i| &self.tasks[i])
    }

    /// The string of the same key that was tuned first, unless this is the one.
    fn reference_hz(&self) -> Option<f64> {
        let at = self.at?;
        let key = self.tasks[at].key;
        let first = self.tasks.iter().position(|t| t.key == key)?;
        match self.marks[first] {
            Mark::Done(hz) if first != at => Some(hz),
            _ => None,
        }
    }

    /// Unisons follow the first string. Without one, each string follows the curve.
    pub fn target_hz(&self) -> f64 {
        let curve = self.key().map_or(self.curve.a4_hz, |k| self.curve.f1_hz(k));
        self.reference_hz().unwrap_or(curve)
    }

    /// The felt strip mutes the neighbours of this string.
    pub fn is_on_strip(&self) -> bool {
        let first = self.task().is_some_and(|t| t.of == 3 && t.goal == Goal::Curve);
        self.strip && first && self.again.is_none()
    }

    /// The middle strings are done, so the felt has to go before this one.
    pub fn strip_comes_out(&self) -> bool {
        let mut marks = self.tasks.iter().zip(&self.marks).filter(|(t, _)| waits_for_strip(t));
        self.strip
            && self.again.is_none()
            && self.task().is_some_and(waits_for_strip)
            && marks.all(|(_, m)| *m == Mark::Open)
    }

    pub fn has(&self, key: KeyIndex) -> bool {
        self.tasks.iter().any(|t| t.key == key)
    }

    /// Nearest key up or down the keyboard that is to be tuned.
    pub fn neighbour(&self, of: KeyIndex, by: i16) -> Option<KeyIndex> {
        let keys = self.tasks.iter().map(|t| t.key);
        if by < 0 { keys.filter(|k| *k < of).max() } else { keys.filter(|k| *k > of).min() }
    }

    pub fn is_unison(&self) -> bool {
        self.reference_hz().is_some()
    }

    pub fn tolerance_cents(&self) -> f64 {
        let own = self.task().map_or(UNISON_TOLERANCE_CENTS, Task::tolerance_cents);
        if self.is_unison() { own } else { muzykant_core::tuning::TARGET_TOLERANCE_CENTS }
    }

    /// `None` while the mutes are not confirmed.
    pub fn order(&self) -> Option<Order> {
        let order = if self.is_whole() { Order::Strike } else { self.guard.order() };
        (self.ear != Ear::Closed).then_some(order)
    }

    /// Whether the strike being measured counts.
    pub fn hears(&self) -> bool {
        self.ear == Ear::Open && (self.is_whole() || !self.is_stopped())
    }

    pub fn is_stopped(&self) -> bool {
        matches!(self.guard.order(), Order::Stop(_))
    }

    /// How far the string has just moved by itself.
    pub fn slipped_cents(&self) -> Option<f64> {
        self.guard.slipped_cents()
    }

    /// The user has set the mutes, or has checked the pin after a stop.
    pub fn confirm(&mut self) {
        if self.is_stopped() {
            self.guard.resume();
        }
        self.passed = None;
        self.ear = Ear::Waiting;
    }

    pub fn on_onset(&mut self) {
        if self.ear == Ear::Waiting {
            self.ear = Ear::Open;
        }
    }

    /// Takes a strike of the current string, `None` when it could not be read. Returns what
    /// to save when the string is finished or the guard has just stopped.
    pub fn on_strike(&mut self, f1_hz: Option<f64>) -> Option<Action> {
        let at = self.at?;
        if self.ear != Ear::Open || self.is_stopped() {
            return None;
        }
        self.from_hz = self.from_hz.or(f1_hz);
        let stopped = match self.guard.on_strike(f1_hz) {
            Order::Done => None,
            Order::Stop(reason) => Some(reason),
            Order::Strike | Order::Turn { .. } | Order::Hold { .. } => return None,
        };
        let task = self.tasks[at];
        let action = Action {
            key: task.key,
            string: task.string,
            target_hz: self.target_hz(),
            from_hz: self.from_hz,
            to_hz: f1_hz,
            stopped,
        };
        if let (None, Some(hz)) = (stopped, f1_hz) {
            self.marks[at] = Mark::Done(hz);
            self.leave(at);
        }
        Some(action)
    }

    /// After the last string of a key the mutes come out and the key is heard as a whole.
    /// A key with a skipped string is not finished, so there is nothing to check.
    fn leave(&mut self, at: usize) {
        let Task { key, of, .. } = self.tasks[at];
        let mut marks = self.tasks.iter().zip(&self.marks).filter(|(t, _)| t.key == key);
        if of > 1 && marks.all(|(_, m)| matches!(m, Mark::Done(_))) {
            self.enter(None);
            self.whole = Some(Whole { key, of, from: at, failed: None });
        } else {
            self.advance(at);
        }
    }

    /// Takes a strike of the whole key and goes on when it is in tune. `false` when nobody
    /// has asked for it, so it must not be saved.
    pub fn on_whole(&mut self, m: &Measurement) -> bool {
        let Some(whole) = &mut self.whole else { return false };
        if self.ear != Ear::Open || m.key != whole.key {
            return false;
        }
        let check = Check {
            key: m.key,
            offset_cents: self.curve.offset_cents(m.key, m.f1_hz),
            spread: Spread::of(&m.chorus),
        };
        // Strings too close to be told apart have each been measured alone, so that is fine.
        if verdict(check.offset_cents, check.spread) == Verdict::OutOfTolerance {
            whole.failed = Some(check);
        } else {
            let from = whole.from;
            self.advance(from);
            self.passed = Some(check);
        }
        true
    }

    /// Tunes the strings of a key that did not pass once more.
    pub fn redo(&mut self) {
        if let Some(check) = self.failed() {
            self.go_to(check.key);
        }
    }

    /// Leaves the string, or the check of the whole key.
    pub fn skip(&mut self) {
        if let Some(at) = self.at {
            self.marks[at] = Mark::Skipped;
            self.advance(at);
        } else if let Some(from) = self.whole.as_ref().map(|w| w.from) {
            self.advance(from);
        }
    }

    /// Goes to a chosen key: to its first open string, or to do it all again. A key that is
    /// not to be tuned changes nothing.
    pub fn go_to(&mut self, key: KeyIndex) {
        let of_key: Vec<usize> =
            (0..self.tasks.len()).filter(|i| self.tasks[*i].key == key).collect();
        let Some(first) = of_key.first().copied() else { return };
        let open = of_key.iter().find(|i| self.marks[**i] == Mark::Open).copied();
        if open.is_none() {
            for i in &of_key {
                self.marks[*i] = Mark::Open;
            }
        }
        self.again = open.is_none().then_some(key);
        self.enter(Some(open.unwrap_or(first)));
    }

    /// The result could not be saved, so the string has to be heard again.
    pub fn reopen(&mut self, key: KeyIndex, string: StringIndex) {
        if let Some(i) = self.tasks.iter().position(|t| (t.key, t.string) == (key, string)) {
            self.marks[i] = Mark::Open;
            self.enter(Some(i));
        }
    }

    /// Mean offset from the curve of every key whose strings are all done.
    pub fn results(&self) -> [Option<f64>; KeyIndex::COUNT] {
        let mut out = [None; KeyIndex::COUNT];
        for key in KeyIndex::all() {
            let of_key = self.tasks.iter().zip(&self.marks).filter(|(t, _)| t.key == key);
            let cents: Option<Vec<f64>> = of_key
                .map(|(_, m)| match m {
                    Mark::Done(hz) => Some(self.curve.offset_cents(key, *hz)),
                    _ => None,
                })
                .collect();
            out[key.slot()] =
                cents.filter(|c| !c.is_empty()).map(|c| c.iter().sum::<f64>() / c.len() as f64);
        }
        out
    }

    pub fn done(&self) -> usize {
        self.marks.iter().filter(|m| matches!(m, Mark::Done(_))).count()
    }

    /// How many strings wait for their turn.
    pub fn left(&self) -> usize {
        self.marks.iter().filter(|m| **m == Mark::Open).count()
    }

    pub fn total(&self) -> usize {
        self.tasks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Form;
    use muzykant_core::{Chorus, DSP_VERSION, job::Scope, shift_cents, tuning::StopReason};

    fn work(done: &[(KeyIndex, StringIndex, f64)]) -> Work {
        let piano = Piano { id: 1, profile: Form::new(440.0).profile() };
        Work::new(piano, 1, TargetCurve::typical(440.0), Job::default(), &[], done)
    }

    fn octave_on_strip() -> Work {
        let job = Job { scope: Scope::Temperament, strip: true };
        let piano = Piano { id: 1, profile: Form::new(440.0).profile() };
        Work::new(piano, 1, TargetCurve::typical(440.0), job, &[], &[])
    }

    #[test]
    fn with_a_strip_every_middle_string_goes_before_the_unisons() {
        let mut w = octave_on_strip();
        w.go_to(KeyIndex::new(44).unwrap());
        assert_eq!((at(&w), w.is_on_strip()), ((44, 2), true));
        w.confirm();
        strike(&mut w, 0.6).unwrap();
        assert_eq!((at(&w), w.is_on_strip(), w.strip_comes_out()), ((45, 2), true, false));
        while !w.is_unison() || w.task().unwrap().of < 3 {
            w.confirm();
            if w.is_whole() {
                assert!(whole(&mut w, 0.0, &[]));
            } else {
                strike(&mut w, 0.0).unwrap();
            }
        }
        assert!(!w.is_on_strip() && w.strip_comes_out());
        // The unison follows its own middle string, tuned long before.
        w.go_to(KeyIndex::new(44).unwrap());
        assert_eq!(at(&w), (44, 1));
        assert!((w.target_hz() - shift_cents(w.curve.f1_hz(w.key().unwrap()), 0.6)).abs() < 1e-9);
    }

    #[test]
    fn only_finished_keys_have_a_result() {
        let mut w = octave_on_strip();
        let (half, all) = (KeyIndex::new(40).unwrap(), KeyIndex::new(41).unwrap());
        for i in 0..w.tasks.len() {
            let t = w.tasks[i];
            if t.key == all || t.key == half && t.string.get() < 3 {
                let cents = if t.string.get() == 1 { 0.9 } else { 0.0 };
                w.marks[i] = Mark::Done(shift_cents(w.curve.f1_hz(t.key), cents));
            }
        }
        let r = w.results();
        assert!((r[all.slot()].unwrap() - 0.3).abs() < 1e-9);
        assert_eq!(r.iter().flatten().count(), 1);
    }

    #[test]
    fn a_key_done_again_is_finished_before_the_rest() {
        let mut w = octave_on_strip();
        let key = KeyIndex::new(40).unwrap();
        for i in 0..w.tasks.len() {
            if w.tasks[i].key == key {
                w.marks[i] = Mark::Done(w.curve.f1_hz(key));
            }
        }
        w.go_to(key);
        assert!(!w.is_on_strip(), "nobody knows whether the felt is still there");
        for string in [2, 1, 3] {
            assert_eq!(at(&w), (40, string));
            w.confirm();
            strike(&mut w, 0.0).unwrap();
        }
        assert!(w.is_whole());
        w.skip();
        assert_ne!(w.key(), Some(key));
    }

    #[test]
    fn a_damaged_record_does_not_lead_other_strings() {
        let string = StringIndex::new(2).unwrap();
        let done = |cents| {
            let hz = shift_cents(TargetCurve::typical(440.0).f1_hz(KeyIndex::A4), cents);
            let mut w = work(&[(KeyIndex::A4, string, hz)]);
            w.go_to(KeyIndex::A4);
            (at(&w), w.is_unison())
        };
        assert_eq!(done(0.9), ((49, 1), true));
        assert_eq!(done(50.0), ((49, 2), false));
    }

    #[test]
    fn keys_outside_the_job_are_out_of_reach() {
        let mut w = octave_on_strip();
        let before = at(&w);
        w.go_to(KeyIndex::A4);
        assert_eq!(at(&w), before);
        let key = |k| KeyIndex::new(k).unwrap();
        assert_eq!((w.neighbour(key(33), -1), w.neighbour(key(33), 1)), (None, Some(key(34))));
        assert_eq!((w.neighbour(key(45), 1), w.has(key(46))), (None, false));
    }

    fn strike(w: &mut Work, cents: f64) -> Option<Action> {
        w.on_onset();
        w.on_strike(Some(shift_cents(w.target_hz(), cents)))
    }

    /// A strike with the mutes out. Strings in cents around the middle one.
    fn whole(w: &mut Work, cents: f64, strings: &[f64]) -> bool {
        let key = w.key().unwrap();
        let f1_hz = shift_cents(w.curve.f1_hz(key), cents);
        w.on_onset();
        w.on_whole(&Measurement {
            key,
            f1_hz,
            b: None,
            uncertainty_cents: 0.1,
            confidence: 0.9,
            partials: Vec::new(),
            chorus: Chorus {
                sounding: w.sounding(),
                pitches_hz: strings.iter().map(|c| shift_cents(f1_hz, *c)).collect(),
                resolution_cents: 2.0,
            },
            dsp_version: DSP_VERSION,
        })
    }

    /// Tunes the three strings of A4 without a single turn.
    fn a4_done() -> Work {
        let mut w = work(&[]);
        w.go_to(KeyIndex::A4);
        for _ in 0..3 {
            w.confirm();
            strike(&mut w, 0.0).unwrap();
        }
        w
    }

    #[test]
    fn a_finished_key_is_heard_as_a_whole() {
        let mut w = a4_done();
        assert_eq!((w.task(), w.key(), w.sounding()), (None, Some(KeyIndex::A4), 3));
        assert!(!whole(&mut w, 0.0, &[]), "the mutes are still in");
        w.confirm();
        assert!(whole(&mut w, 0.4, &[]));
        assert_eq!((at(&w), w.sounding(), w.order()), ((50, 2), 1, None));
        let passed = w.passed().unwrap();
        assert_eq!((passed.key, passed.spread), (KeyIndex::A4, Spread::Unresolved(2.0)));
    }

    #[test]
    fn a_key_that_moved_is_tuned_again_or_left() {
        for (cents, strings) in [(-2.6, &[][..]), (0.0, &[-1.0, 0.0, 0.8][..])] {
            let mut w = a4_done();
            w.confirm();
            assert!(whole(&mut w, cents, strings));
            assert!(w.failed().is_some() && w.passed().is_none());
            let mut left = w.clone();
            left.skip();
            assert_eq!(at(&left), (50, 2));
            // Another strike may show that it was only a bad one.
            let mut again = w.clone();
            assert!(whole(&mut again, 0.0, &[]));
            assert_eq!(at(&again), (50, 2));
            w.redo();
            assert_eq!((at(&w), w.is_whole(), w.order()), ((49, 2), false, None));
        }
    }

    #[test]
    fn a_key_with_a_skipped_string_is_not_checked() {
        let mut w = work(&[]);
        w.go_to(KeyIndex::A4);
        w.skip();
        for _ in 0..2 {
            w.confirm();
            strike(&mut w, 0.0).unwrap();
        }
        assert_eq!((w.is_whole(), at(&w)), (false, (50, 2)));
    }

    fn at(w: &Work) -> (u8, u8) {
        w.task().map(|t| (t.key.get(), t.string.get())).unwrap()
    }

    #[test]
    fn nothing_counts_until_the_mutes_are_confirmed_and_a_new_strike_comes() {
        let mut w = work(&[]);
        assert_eq!((w.order(), strike(&mut w, 0.0)), (None, None));
        w.confirm();
        // The end of the previous string, still ringing.
        let old = w.target_hz();
        assert_eq!(w.on_strike(Some(old)), None);
        assert_eq!(w.order(), Some(Order::Strike));
        assert!(strike(&mut w, 0.2).is_some());
        assert_eq!(w.order(), None, "the next string needs its own mutes");
    }

    #[test]
    fn other_strings_follow_the_first_one_not_the_curve() {
        let mut w = work(&[]);
        w.go_to(KeyIndex::A4);
        assert_eq!(at(&w), (49, 2));
        w.confirm();
        let first = strike(&mut w, 0.8).unwrap().to_hz.unwrap();
        assert_eq!((at(&w), w.target_hz(), w.is_unison()), ((49, 1), first, true));
        w.skip();
        assert_eq!((at(&w), w.target_hz()), ((49, 3), first));
    }

    #[test]
    fn without_the_first_string_the_others_follow_the_curve() {
        let mut w = work(&[]);
        w.go_to(KeyIndex::A4);
        w.skip();
        assert_eq!((w.is_unison(), w.target_hz()), (false, w.curve.f1_hz(KeyIndex::A4)));
    }

    #[test]
    fn a_stop_is_saved_once_and_holds_until_confirmed() {
        let mut w = work(&[]);
        w.confirm();
        assert_eq!(strike(&mut w, -12.0), None);
        assert_eq!(strike(&mut w, -12.0), None);
        let stop = strike(&mut w, -12.0).unwrap();
        assert_eq!(stop.stopped, Some(StopReason::NoResponse));
        assert_eq!(strike(&mut w, 0.0), None);
        assert!(w.is_stopped());
        w.confirm();
        assert_eq!(w.order(), Some(Order::Strike));
    }

    #[test]
    fn resumes_after_a_break_and_ends() {
        let mut w = work(&[]);
        let first = *w.task().unwrap();
        let hz = w.target_hz();
        let done = [(first.key, first.string, hz)];
        let resumed = work(&done);
        assert_eq!((resumed.done(), resumed.target_hz()), (1, hz));
        assert_ne!(resumed.task(), Some(&first));
        for _ in 0..w.total() {
            w.confirm();
            strike(&mut w, 0.0).unwrap();
            if w.is_whole() {
                w.confirm();
                assert!(whole(&mut w, 0.0, &[]));
            }
        }
        assert_eq!((w.key(), w.done()), (None, w.total()));
        w.reopen(first.key, first.string);
        assert_eq!(w.task(), Some(&first));
    }
}
