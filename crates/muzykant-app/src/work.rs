//! Tuning string by string. Plain logic around the guard: which string is next, whether the
//! mutes have been confirmed, and what is worth saving.

use muzykant_core::{
    KeyIndex, StringIndex, TargetCurve,
    tuning::{Guard, Order, Task, UNISON_TOLERANCE_CENTS, key_order, string_tasks},
};
use muzykant_store::{Action, Piano};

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

#[derive(Clone, Debug)]
pub struct Work {
    pub piano: Piano,
    pub run: i64,
    pub curve: TargetCurve,
    tasks: Vec<Task>,
    marks: Vec<Mark>,
    at: Option<usize>,
    guard: Guard,
    from_hz: Option<f64>,
    ear: Ear,
}

impl Work {
    /// `done` holds strings finished before a break.
    pub fn new(
        piano: Piano,
        run: i64,
        curve: TargetCurve,
        done: &[(KeyIndex, StringIndex, f64)],
    ) -> Self {
        let tasks: Vec<Task> = key_order()
            .filter(|k| piano.profile.map.keys.contains(*k))
            .flat_map(|k| string_tasks(k, &piano.profile.map))
            .collect();
        let mark = |t: &Task| {
            let hz = done.iter().rev().find(|(k, s, _)| (*k, *s) == (t.key, t.string));
            hz.map_or(Mark::Open, |(.., hz)| Mark::Done(*hz))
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
            guard,
            from_hz: None,
            ear: Ear::Closed,
        };
        w.enter(w.next_open(0));
        w
    }

    fn next_open(&self, from: usize) -> Option<usize> {
        let n = self.tasks.len();
        (0..n).map(|i| (from + i) % n).find(|i| self.marks[*i] == Mark::Open)
    }

    fn enter(&mut self, at: Option<usize>) {
        self.at = at;
        self.from_hz = None;
        self.ear = Ear::Closed;
        if at.is_some() {
            self.guard = Guard::new(self.target_hz(), self.tolerance_cents());
        }
    }

    /// `None` when every string is done or skipped.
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
        let curve = self.task().map_or(self.curve.a4_hz, |t| self.curve.f1_hz(t.key));
        self.reference_hz().unwrap_or(curve)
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
        (self.ear != Ear::Closed).then(|| self.guard.order())
    }

    pub fn is_stopped(&self) -> bool {
        matches!(self.guard.order(), Order::Stop(_))
    }

    /// The user has set the mutes, or has checked the pin after a stop.
    pub fn confirm(&mut self) {
        if self.is_stopped() {
            self.guard.resume();
        }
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
            Order::Strike | Order::Turn { .. } => return None,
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
            self.enter(self.next_open(at));
        }
        Some(action)
    }

    pub fn skip(&mut self) {
        if let Some(at) = self.at {
            self.marks[at] = Mark::Skipped;
            self.enter(self.next_open(at));
        }
    }

    /// Goes to a chosen key: to its first open string, or to do it all again.
    pub fn go_to(&mut self, key: KeyIndex) {
        let of_key: Vec<usize> =
            (0..self.tasks.len()).filter(|i| self.tasks[*i].key == key).collect();
        let open = of_key.iter().find(|i| self.marks[**i] == Mark::Open).copied();
        if open.is_none() {
            for i in &of_key {
                self.marks[*i] = Mark::Open;
            }
        }
        self.enter(open.or(of_key.first().copied()));
    }

    /// The result could not be saved, so the string has to be heard again.
    pub fn reopen(&mut self, key: KeyIndex, string: StringIndex) {
        if let Some(i) = self.tasks.iter().position(|t| (t.key, t.string) == (key, string)) {
            self.marks[i] = Mark::Open;
            self.enter(Some(i));
        }
    }

    pub fn done(&self) -> usize {
        self.marks.iter().filter(|m| matches!(m, Mark::Done(_))).count()
    }

    pub fn total(&self) -> usize {
        self.tasks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Form;
    use muzykant_core::{shift_cents, tuning::StopReason};

    fn work(done: &[(KeyIndex, StringIndex, f64)]) -> Work {
        let piano = Piano { id: 1, profile: Form::new(440.0).profile() };
        Work::new(piano, 1, TargetCurve::typical(440.0), done)
    }

    fn strike(w: &mut Work, cents: f64) -> Option<Action> {
        w.on_onset();
        w.on_strike(Some(shift_cents(w.target_hz(), cents)))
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
        }
        assert_eq!((w.task(), w.done()), (None, w.total()));
        w.reopen(first.key, first.string);
        assert_eq!(w.task(), Some(&first));
    }
}
