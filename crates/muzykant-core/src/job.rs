//! Which keys to tune and in what order.

use crate::{
    KeyIndex, StringMap,
    diagnosis::{KeyState, Verdict},
    tuning::{Goal, Task, key_order, string_tasks},
};

/// F3–F4, where tuning starts and where a first try belongs.
pub const TEMPERAMENT: (u8, u8) = (33, 45);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Whole,
    Temperament,
    /// At most this many keys out of tolerance, the worst first.
    Worst(usize),
    /// Both ends included, in either order.
    Between(KeyIndex, KeyIndex),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Job {
    pub scope: Scope,
    /// A strip of felt mutes the outer strings, so every middle string goes first.
    pub strip: bool,
}

impl Job {
    /// Felt between scattered keys saves nothing.
    pub fn uses_strip(&self) -> bool {
        self.strip && !matches!(self.scope, Scope::Worst(_))
    }

    /// Keys in tuning order. `states` come from the last diagnosis.
    pub fn keys(&self, map: &StringMap, states: &[KeyState]) -> Vec<KeyIndex> {
        let within = |first: u8, last: u8| {
            let keys = first.min(last)..=first.max(last);
            key_order().filter(|k| map.keys.contains(*k) && keys.contains(&k.get())).collect()
        };
        match self.scope {
            Scope::Whole => within(KeyIndex::FIRST.get(), KeyIndex::LAST.get()),
            Scope::Temperament => within(TEMPERAMENT.0, TEMPERAMENT.1),
            Scope::Between(a, b) => within(a.get(), b.get()),
            Scope::Worst(n) => {
                let mut bad: Vec<&KeyState> = states
                    .iter()
                    .filter(|s| map.keys.contains(s.key) && s.verdict() == Verdict::OutOfTolerance)
                    .collect();
                bad.sort_by(|a, b| b.percent().total_cmp(&a.percent()));
                bad.iter().take(n).map(|s| s.key).collect()
            }
        }
    }

    /// Strings in tuning order. With the strip, unisons wait until it is out.
    pub fn tasks(&self, map: &StringMap, states: &[KeyState]) -> Vec<Task> {
        let all = self.keys(map, states).into_iter().flat_map(|k| string_tasks(k, map));
        // The strip fits between groups of three; keys with fewer strings get mutes as usual.
        let waits = |t: &Task| self.uses_strip() && t.of == 3 && t.goal == Goal::Unison;
        let (later, mut tasks): (Vec<_>, Vec<_>) = all.partition(waits);
        tasks.extend(later);
        tasks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KeyRange, diagnosis::Spread};

    fn job(scope: Scope) -> Job {
        Job { scope, strip: false }
    }

    fn numbers(scope: Scope, map: &StringMap) -> Vec<u8> {
        job(scope).keys(map, &[]).into_iter().map(KeyIndex::get).collect()
    }

    #[test]
    fn ranges_keep_the_tuning_order_and_the_keyboard() {
        let mut map = StringMap::default();
        assert_eq!(numbers(Scope::Whole, &map).len(), 88);
        assert_eq!(numbers(Scope::Temperament, &map), (33..=45).collect::<Vec<_>>());
        let key = |k| KeyIndex::new(k).unwrap();
        let expected = [33, 34, 32, 31];
        assert_eq!(numbers(Scope::Between(key(31), key(34)), &map), expected);
        assert_eq!(numbers(Scope::Between(key(34), key(31)), &map), expected);
        map.keys = KeyRange::COMMON[4];
        assert_eq!(numbers(Scope::Between(key(14), key(17)), &map), [17, 16]);
    }

    #[test]
    fn worst_keys_are_only_those_out_of_tolerance() {
        let state = |key, offset_cents, spread| KeyState {
            key: KeyIndex::new(key).unwrap(),
            strikes: 1,
            f1_hz: 440.0,
            b: None,
            offset_cents,
            spread,
        };
        let states = [
            state(20, 1.5, Spread::OneString),
            state(40, -4.0, Spread::Cents(0.2)),
            state(50, 0.0, Spread::Cents(9.0)),
            state(60, 6.0, Spread::Unresolved(2.0)),
            state(70, 0.5, Spread::Unresolved(2.0)),
        ];
        let worst = |n| {
            let keys = job(Scope::Worst(n)).keys(&StringMap::default(), &states);
            keys.into_iter().map(KeyIndex::get).collect::<Vec<_>>()
        };
        assert_eq!(worst(2), [50, 60]);
        assert_eq!(worst(10), [50, 60, 40]);
    }

    #[test]
    fn strip_puts_middle_strings_first_and_loses_none() {
        let map = StringMap::default();
        for scope in [Scope::Whole, Scope::Temperament] {
            let tasks = Job { scope, strip: true }.tasks(&map, &[]);
            let plain = job(scope).tasks(&map, &[]);
            assert_eq!(tasks.len(), plain.len());
            assert!(plain.iter().all(|t| tasks.contains(t)));
            let waits = |t: &Task| t.of == 3 && t.goal == Goal::Unison;
            let first = tasks.iter().position(waits).unwrap();
            assert!(tasks[first..].iter().all(waits));
        }
    }
}
