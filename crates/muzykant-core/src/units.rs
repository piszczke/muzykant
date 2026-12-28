use serde::{Deserialize, Serialize};

/// Piano key 1–88 (A0 = 1, A4 = 49, C8 = 88). Names exist only in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct KeyIndex(u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UnitError {
    #[error("key {0} is outside 1-88")]
    Key(u8),
    #[error("string {0} is outside 1-3")]
    String(u8),
}

impl KeyIndex {
    pub const FIRST: Self = Self(1);
    pub const A4: Self = Self(49);
    pub const LAST: Self = Self(88);
    pub const COUNT: usize = 88;

    pub const fn new(key: u8) -> Option<Self> {
        if key >= 1 && key <= 88 { Some(Self(key)) } else { None }
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    /// Zero-based position, for indexing 88-element tables.
    pub const fn slot(self) -> usize {
        self.0 as usize - 1
    }

    pub const fn midi(self) -> u8 {
        self.0 + 20
    }

    pub fn offset(self, semitones: i16) -> Option<Self> {
        u8::try_from(i16::from(self.0) + semitones).ok().and_then(Self::new)
    }

    pub fn all() -> impl DoubleEndedIterator<Item = Self> + ExactSizeIterator {
        (1..=88).map(Self)
    }

    /// Equal-tempered frequency. A place to start searching, never a tuning target.
    pub fn equal_tempered_hz(self, a4_hz: f64) -> f64 {
        a4_hz * ((f64::from(self.0) - 49.0) / 12.0).exp2()
    }
}

impl TryFrom<u8> for KeyIndex {
    type Error = UnitError;
    fn try_from(v: u8) -> Result<Self, UnitError> {
        Self::new(v).ok_or(UnitError::Key(v))
    }
}

impl From<KeyIndex> for u8 {
    fn from(k: KeyIndex) -> u8 {
        k.0
    }
}

/// String within a key, 1-based from the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct StringIndex(u8);

impl StringIndex {
    pub const fn new(i: u8) -> Option<Self> {
        if i >= 1 && i <= 3 { Some(Self(i)) } else { None }
    }

    pub const fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for StringIndex {
    type Error = UnitError;
    fn try_from(v: u8) -> Result<Self, UnitError> {
        Self::new(v).ok_or(UnitError::String(v))
    }
}

impl From<StringIndex> for u8 {
    fn from(s: StringIndex) -> u8 {
        s.0
    }
}

/// Signed distance from `reference_hz` to `hz` in cents.
pub fn cents_between(hz: f64, reference_hz: f64) -> f64 {
    1200.0 * (hz / reference_hz).log2()
}

pub fn shift_cents(hz: f64, cents: f64) -> f64 {
    hz * (cents / 1200.0).exp2()
}

/// Keys an instrument has, first and last included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "(KeyIndex, KeyIndex)", into = "(KeyIndex, KeyIndex)")]
pub struct KeyRange {
    first: KeyIndex,
    last: KeyIndex,
}

impl KeyRange {
    pub const FULL: Self = Self { first: KeyIndex::FIRST, last: KeyIndex::LAST };
    /// Fewer keys than an octave are a mistake, not an instrument.
    pub const MIN_KEYS: u8 = 13;
    /// Common keyboards: 88, 85 (older pianos), 76, 73, 61 and 49 keys.
    pub const COMMON: [Self; 6] = [
        Self::FULL,
        Self { first: KeyIndex(1), last: KeyIndex(85) },
        Self { first: KeyIndex(8), last: KeyIndex(83) },
        Self { first: KeyIndex(8), last: KeyIndex(80) },
        Self { first: KeyIndex(16), last: KeyIndex(76) },
        Self { first: KeyIndex(16), last: KeyIndex(64) },
    ];

    pub fn new(first: KeyIndex, last: KeyIndex) -> Option<Self> {
        (last.0 >= first.0 + Self::MIN_KEYS - 1).then_some(Self { first, last })
    }

    pub fn first(self) -> KeyIndex {
        self.first
    }

    pub fn last(self) -> KeyIndex {
        self.last
    }

    pub fn count(self) -> usize {
        usize::from(self.last.0 - self.first.0) + 1
    }

    pub fn contains(self, key: KeyIndex) -> bool {
        (self.first..=self.last).contains(&key)
    }

    /// The key itself, or the nearest one that exists.
    pub fn nearest(self, key: KeyIndex) -> KeyIndex {
        key.clamp(self.first, self.last)
    }

    pub fn keys(self) -> impl DoubleEndedIterator<Item = KeyIndex> + ExactSizeIterator {
        (self.first.0..=self.last.0).map(KeyIndex)
    }
}

impl Default for KeyRange {
    fn default() -> Self {
        Self::FULL
    }
}

impl TryFrom<(KeyIndex, KeyIndex)> for KeyRange {
    type Error = String;
    fn try_from((first, last): (KeyIndex, KeyIndex)) -> Result<Self, String> {
        Self::new(first, last).ok_or_else(|| format!("no keyboard from {first:?} to {last:?}"))
    }
}

impl From<KeyRange> for (KeyIndex, KeyIndex) {
    fn from(r: KeyRange) -> Self {
        (r.first, r.last)
    }
}

/// How many strings each key has and where plain wire starts. Differs per model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawStringMap", into = "RawStringMap")]
pub struct StringMap {
    counts: [u8; KeyIndex::COUNT],
    first_plain: KeyIndex,
    /// Keys that exist; the others have a count, but it means nothing.
    pub keys: KeyRange,
}

#[derive(Clone, Serialize, Deserialize)]
struct RawStringMap {
    counts: Vec<u8>,
    first_plain: KeyIndex,
    /// Absent in maps saved before keyboards could differ.
    #[serde(default)]
    keys: KeyRange,
}

impl TryFrom<RawStringMap> for StringMap {
    type Error = String;
    fn try_from(r: RawStringMap) -> Result<Self, String> {
        let counts: [u8; KeyIndex::COUNT] =
            r.counts.try_into().map_err(|v: Vec<u8>| format!("{} keys instead of 88", v.len()))?;
        if let Some(bad) = counts.iter().find(|c| !(1..=3).contains(*c)) {
            return Err(format!("{bad} strings on one key"));
        }
        Ok(Self { counts, first_plain: r.first_plain, keys: r.keys })
    }
}

impl From<StringMap> for RawStringMap {
    fn from(m: StringMap) -> Self {
        Self { counts: m.counts.to_vec(), first_plain: m.first_plain, keys: m.keys }
    }
}

impl StringMap {
    pub fn strings(&self, key: KeyIndex) -> u8 {
        self.counts[key.slot()]
    }

    /// Returns `false` and changes nothing when `count` is not 1–3.
    pub fn set_strings(&mut self, key: KeyIndex, count: u8) -> bool {
        let ok = (1..=3).contains(&count);
        if ok {
            self.counts[key.slot()] = count;
        }
        ok
    }

    pub fn first_plain(&self) -> KeyIndex {
        self.first_plain
    }

    pub fn set_first_plain(&mut self, key: KeyIndex) {
        self.first_plain = key;
    }

    pub fn is_wound(&self, key: KeyIndex) -> bool {
        key < self.first_plain
    }

    pub fn total(&self) -> u32 {
        self.keys.keys().map(|k| u32::from(self.strings(k))).sum()
    }
}

impl Default for StringMap {
    /// A0–A♯1 single, B1–G♯3 double, A3–C8 triple.
    fn default() -> Self {
        let mut counts = [3; KeyIndex::COUNT];
        counts[..14].fill(1);
        counts[14..36].fill(2);
        Self { counts, first_plain: KeyIndex(37), keys: KeyRange::FULL }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn key_range_is_1_to_88() {
        assert!(KeyIndex::new(0).is_none());
        assert!(KeyIndex::new(89).is_none());
        assert_eq!(KeyIndex::all().count(), 88);
        assert_eq!(KeyIndex::A4.midi(), 69);
        assert_eq!(KeyIndex::LAST.offset(1), None);
        assert_eq!(KeyIndex::FIRST.offset(-1), None);
    }

    #[test]
    fn default_map_has_214_strings() {
        assert_eq!(StringMap::default().total(), 214);
    }

    #[test]
    fn common_keyboards_have_the_right_sizes() {
        assert_eq!(KeyRange::COMMON.map(KeyRange::count), [88, 85, 76, 73, 61, 49]);
        assert!(KeyRange::new(KeyIndex(40), KeyIndex(51)).is_none());
        assert_eq!(KeyRange::COMMON[4].nearest(KeyIndex::LAST).get(), 76);
    }

    proptest! {
        #[test]
        fn cents_round_trip(hz in 20.0..5000.0f64, c in -300.0..300.0f64) {
            prop_assert!((cents_between(shift_cents(hz, c), hz) - c).abs() < 1e-8);
        }
    }
}
