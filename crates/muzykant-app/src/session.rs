//! One guided pass over the keyboard. Plain logic: saving is the keeper's job.

use muzykant_core::{KeyIndex, KeyRange, Measurement};
use muzykant_store::Piano;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Open,
    Done,
    Skipped,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub piano: Piano,
    pub run: i64,
    marks: [Mark; KeyIndex::COUNT],
    /// Keys in the order they were dealt with, for taking back.
    history: Vec<KeyIndex>,
    current: Option<KeyIndex>,
}

impl Session {
    /// `done` and `skipped` come from the database when a run is resumed.
    pub fn new(piano: Piano, run: i64, done: &[KeyIndex], skipped: &[KeyIndex]) -> Self {
        let mut marks = [Mark::Open; KeyIndex::COUNT];
        let mut history = Vec::new();
        for (keys, mark) in [(skipped, Mark::Skipped), (done, Mark::Done)] {
            for key in keys {
                marks[key.slot()] = mark;
            }
        }
        for key in skipped.iter().chain(done) {
            if !history.contains(key) {
                history.push(*key);
            }
        }
        let mut s = Self { piano, run, marks, history, current: None };
        s.current = s.next_open(s.range().first());
        s
    }

    pub fn range(&self) -> KeyRange {
        self.piano.profile.map.keys
    }

    fn next_open(&self, from: KeyIndex) -> Option<KeyIndex> {
        let open = |k: &KeyIndex| self.marks[k.slot()] == Mark::Open;
        let keys = || self.range().keys();
        keys().filter(|k| *k >= from).find(open).or_else(|| keys().find(open))
    }

    /// `None` when every key is measured or skipped.
    pub fn current(&self) -> Option<KeyIndex> {
        self.current
    }

    pub fn done(&self) -> usize {
        self.count(Mark::Done)
    }

    pub fn skipped(&self) -> usize {
        self.count(Mark::Skipped)
    }

    /// How many keys wait for their turn.
    pub fn left(&self) -> usize {
        self.count(Mark::Open)
    }

    fn count(&self, mark: Mark) -> usize {
        self.range().keys().filter(|k| self.marks[k.slot()] == mark).count()
    }

    fn close(&mut self, key: KeyIndex, mark: Mark) {
        self.marks[key.slot()] = mark;
        self.history.retain(|k| *k != key);
        self.history.push(key);
        self.current = self.next_open(key);
    }

    /// Returns whether the reading belongs to the key being asked for.
    pub fn accept(&mut self, m: &Measurement) -> bool {
        let wanted = self.current == Some(m.key);
        if wanted {
            self.close(m.key, Mark::Done);
        }
        wanted
    }

    pub fn skip(&mut self) -> Option<KeyIndex> {
        let key = self.current?;
        self.close(key, Mark::Skipped);
        Some(key)
    }

    /// Goes back to the last key dealt with.
    pub fn take_back(&mut self) -> Option<KeyIndex> {
        let key = self.history.pop()?;
        self.reopen(key);
        Some(key)
    }

    /// The reading could not be saved, so the key has to be struck again.
    pub fn reopen(&mut self, key: KeyIndex) {
        self.marks[key.slot()] = Mark::Open;
        self.history.retain(|k| *k != key);
        self.current = Some(key);
    }

    /// Jumps to a chosen key, to measure it now or again.
    pub fn go_to(&mut self, key: KeyIndex) {
        self.current = Some(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muzykant_core::{Chorus, DSP_VERSION, StringMap};
    use muzykant_store::NewPiano;

    fn session(done: &[u8], skipped: &[u8]) -> Session {
        let profile = NewPiano {
            name: "p".into(),
            model: String::new(),
            notes: String::new(),
            a4_hz: 440.0,
            map: StringMap::default(),
        };
        let keys = |v: &[u8]| v.iter().map(|k| key(*k)).collect::<Vec<_>>();
        Session::new(Piano { id: 1, profile }, 1, &keys(done), &keys(skipped))
    }

    fn key(k: u8) -> KeyIndex {
        KeyIndex::new(k).unwrap()
    }

    fn reading(k: u8) -> Measurement {
        Measurement {
            key: key(k),
            f1_hz: 100.0,
            b: None,
            uncertainty_cents: 0.1,
            confidence: 0.9,
            partials: Vec::new(),
            chorus: Chorus { sounding: 1, pitches_hz: Vec::new(), resolution_cents: 0.0 },
            dsp_version: DSP_VERSION,
        }
    }

    #[test]
    fn goes_up_and_ends_after_88_keys() {
        let mut s = session(&[], &[]);
        for k in 1..=88 {
            assert_eq!(s.current(), Some(key(k)));
            assert!(s.accept(&reading(k)));
        }
        assert_eq!((s.current(), s.done()), (None, 88));
    }

    #[test]
    fn a_shorter_keyboard_ends_at_its_last_key() {
        let mut s = session(&[], &[]);
        s.piano.profile.map.keys = KeyRange::new(key(8), key(20)).unwrap();
        let mut s = Session::new(s.piano, 1, &[], &[]);
        for k in 8..=20 {
            assert!(s.accept(&reading(k)));
        }
        assert_eq!((s.current(), s.done()), (None, 13));
    }

    #[test]
    fn reading_of_another_key_changes_nothing() {
        let mut s = session(&[], &[]);
        assert!(!s.accept(&reading(2)));
        assert_eq!((s.current(), s.done()), (Some(key(1)), 0));
    }

    #[test]
    fn resumes_at_the_first_gap_and_takes_back_in_order() {
        let mut s = session(&[1, 2, 4], &[3]);
        assert_eq!((s.current(), s.done(), s.skipped()), (Some(key(5)), 3, 1));
        s.accept(&reading(5));
        assert_eq!(s.skip(), Some(key(6)));
        assert_eq!(s.take_back(), Some(key(6)));
        assert_eq!(s.take_back(), Some(key(5)));
        assert_eq!((s.current(), s.done(), s.skipped()), (Some(key(5)), 3, 1));
    }

    #[test]
    fn a_jump_returns_to_the_gap_it_left() {
        let mut s = session(&[1, 2], &[]);
        s.go_to(key(88));
        s.accept(&reading(88));
        assert_eq!(s.current(), Some(key(3)));
    }
}
