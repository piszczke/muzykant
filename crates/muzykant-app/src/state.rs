//! What the window shows. Plain data, so tests can set any situation up without sound.

use crate::{
    engine::{Event, Row, Task},
    input::Source,
    widgets::{Needle, Waterfall},
};
use muzykant_core::{
    KeyIndex, Measurement, Rejection, StringMap, TargetCurve,
    display::{COLUMNS, ZOOM_COLUMNS},
};

/// Last known reading of the current key.
#[derive(Clone, Debug)]
pub struct Reading {
    pub hz: f64,
    /// Distance from the target curve.
    pub cents: f64,
    pub confidence: f64,
    /// The tone is gone; the value is history.
    pub stale: bool,
}

pub struct State {
    pub key: KeyIndex,
    pub sounding: u8,
    pub map: StringMap,
    pub curve: TargetCurve,
    pub source: Source,
    pub microphones: Vec<String>,
    pub reading: Option<Reading>,
    /// Last settled measurement of the current key.
    pub settled: Option<Measurement>,
    pub rejection: Option<Rejection>,
    pub listening: bool,
    /// Offsets measured since the start, for the key map.
    pub offsets: [Option<f64>; KeyIndex::COUNT],
    pub needle: Needle,
    pub spectrum: Vec<f32>,
    pub waterfall: Waterfall,
    pub zoom: Waterfall,
    pub strobe_phase: f32,
    /// Problem with the input, already in words.
    pub notice: Option<String>,
    pub dropouts: u64,
    pub frame_p95_ms: Option<f32>,
}

/// What the user asked for. The app carries it out.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    SelectKey(KeyIndex),
    SetSounding(u8),
    SelectSource(Source),
}

impl State {
    pub fn new(key: KeyIndex, a4_hz: f64, source: Source) -> Self {
        let map = StringMap::default();
        Self {
            key,
            sounding: map.strings(key),
            map,
            curve: TargetCurve::typical(a4_hz),
            source,
            microphones: Vec::new(),
            reading: None,
            settled: None,
            rejection: None,
            listening: false,
            offsets: [None; KeyIndex::COUNT],
            needle: Needle::default(),
            spectrum: vec![0.0; COLUMNS],
            waterfall: Waterfall::new("waterfall", COLUMNS, 360),
            zoom: Waterfall::new("zoom", ZOOM_COLUMNS, 90),
            strobe_phase: 0.0,
            notice: None,
            dropouts: 0,
            frame_p95_ms: None,
        }
    }

    pub fn task(&self) -> Task {
        Task::new(&self.curve, self.key, self.sounding)
    }

    pub fn select_key(&mut self, key: KeyIndex) {
        self.key = key;
        self.sounding = self.map.strings(key);
        self.forget_reading();
    }

    pub fn set_sounding(&mut self, sounding: u8) {
        self.sounding = sounding;
        self.forget_reading();
    }

    fn forget_reading(&mut self) {
        self.reading = None;
        self.settled = None;
        self.rejection = None;
        self.listening = false;
        self.needle = Needle::default();
        self.zoom.clear();
    }

    pub fn apply_row(&mut self, row: Row) {
        match row {
            Row::Spectrum(levels) => {
                for (shown, new) in self.spectrum.iter_mut().zip(&levels) {
                    // Rises at once, falls slowly, like any level meter.
                    *shown = new.max(*shown * 0.9 + new * 0.1);
                }
                self.waterfall.push(levels);
            }
            Row::Zoom(z) => {
                self.zoom.push(z.levels);
                self.strobe_phase = z.phase;
            }
        }
    }

    pub fn apply_event(&mut self, event: Event) {
        match event {
            Event::Onset => {
                self.listening = true;
                self.rejection = None;
            }
            Event::Live(key, Ok(m)) if key == self.key => self.show(&m),
            Event::Live(..) => {}
            Event::Settled { task, result, .. } if task == self.task() => {
                self.listening = false;
                match result {
                    Ok(m) => {
                        self.show(&m);
                        self.offsets[m.key.slot()] = Some(self.curve.offset_cents(m.key, m.f1_hz));
                        self.settled = Some(m);
                        self.rejection = None;
                    }
                    Err(e) => {
                        self.rejection = Some(e);
                        // A failed strike must not leave a fresh-looking number behind.
                        self.fade();
                    }
                }
            }
            Event::Settled { .. } => {}
            Event::Faded | Event::End => {
                self.listening = false;
                self.fade();
            }
        }
    }

    fn show(&mut self, m: &Measurement) {
        let cents = self.curve.offset_cents(m.key, m.f1_hz);
        self.reading = Some(Reading { hz: m.f1_hz, cents, confidence: m.confidence, stale: false });
        self.needle.aim(cents);
    }

    fn fade(&mut self) {
        if let Some(r) = &mut self.reading {
            r.stale = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Source;
    use muzykant_core::{Chorus, DSP_VERSION};

    fn measurement(key: KeyIndex, f1_hz: f64) -> Measurement {
        Measurement {
            key,
            f1_hz,
            b: Some(7e-4),
            uncertainty_cents: 0.1,
            confidence: 0.9,
            partials: Vec::new(),
            chorus: Chorus { sounding: 1, pitches_hz: Vec::new(), resolution_cents: 0.0 },
            dsp_version: DSP_VERSION,
        }
    }

    #[test]
    fn a_reading_of_the_previous_key_is_ignored() {
        let mut s = State::new(KeyIndex::A4, 440.0, Source::Synth);
        let old = s.task();
        s.select_key(KeyIndex::new(50).unwrap());
        let result = Ok(measurement(KeyIndex::A4, 439.0));
        s.apply_event(Event::Live(KeyIndex::A4, result.clone()));
        s.apply_event(Event::Settled { task: old, result, audio: Vec::new() });
        assert!(s.reading.is_none() && s.offsets.iter().all(Option::is_none));
    }

    #[test]
    fn rejected_strike_keeps_the_old_offset_and_marks_it_old() {
        let mut s = State::new(KeyIndex::A4, 440.0, Source::Synth);
        let settled = |task, result| Event::Settled { task, result, audio: Vec::new() };
        s.apply_event(settled(s.task(), Ok(measurement(KeyIndex::A4, 439.0))));
        let before = s.offsets[48].unwrap();
        s.apply_event(settled(s.task(), Err(Rejection::NoTone)));
        assert_eq!(s.offsets[48], Some(before));
        assert!(s.reading.as_ref().unwrap().stale);
        assert_eq!(s.rejection, Some(Rejection::NoTone));
    }
}
