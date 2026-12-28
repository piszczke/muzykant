//! Short sounds that say what the card says, for someone who looks at the pins and not at
//! the screen.

use muzykant_core::tuning::{Op, Order};
use std::{
    f64::consts::TAU,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// Tighten, then strike.
    Up,
    /// Loosen, then strike.
    Down,
    /// Hands off the lever, strike once more.
    Again,
    /// The string, or the whole key, is finished.
    Done,
    /// Nothing went wrong yet, but the reason is on the screen.
    Look,
    Stop,
}

struct Tone {
    hz: f64,
    at_s: f64,
    len_s: f64,
}

const fn tone(hz: f64, at_s: f64, len_s: f64) -> Tone {
    Tone { hz, at_s, len_s }
}

impl Cue {
    pub const ALL: [Self; 6] =
        [Self::Up, Self::Down, Self::Again, Self::Done, Self::Look, Self::Stop];

    /// After a strike. `None` as the order means that the work waits for the mutes again,
    /// so whatever was being tuned is finished.
    pub fn after(order: Option<Order>, readable: bool) -> Self {
        match order {
            Some(Order::Stop(_)) => Self::Stop,
            None | Some(Order::Done) => Self::Done,
            Some(_) if !readable => Self::Look,
            Some(Order::Turn { op: Op::Tighten, .. }) => Self::Up,
            Some(Order::Turn { op: Op::Loosen, .. }) => Self::Down,
            Some(Order::Hold { .. }) => Self::Again,
            Some(Order::Strike) => Self::Look,
        }
    }

    /// They differ in rhythm and direction, not only in pitch.
    fn tones(self) -> &'static [Tone] {
        const UP: [Tone; 2] = [tone(880.0, 0.0, 0.12), tone(1320.0, 0.14, 0.18)];
        const DOWN: [Tone; 2] = [tone(1320.0, 0.0, 0.12), tone(880.0, 0.14, 0.18)];
        const AGAIN: [Tone; 1] = [tone(1100.0, 0.0, 0.1)];
        const DONE: [Tone; 3] =
            [tone(1046.5, 0.0, 0.1), tone(1318.5, 0.1, 0.1), tone(1568.0, 0.2, 0.35)];
        const LOOK: [Tone; 1] = [tone(440.0, 0.0, 0.4)];
        const STOP: [Tone; 4] = [
            tone(880.0, 0.0, 0.13),
            tone(622.0, 0.15, 0.13),
            tone(880.0, 0.3, 0.13),
            tone(622.0, 0.45, 0.13),
        ];
        match self {
            Self::Up => &UP,
            Self::Down => &DOWN,
            Self::Again => &AGAIN,
            Self::Done => &DONE,
            Self::Look => &LOOK,
            Self::Stop => &STOP,
        }
    }

    pub fn render(self, sample_rate: u32) -> Vec<f32> {
        const FADE_S: f64 = 0.008;
        let fs = f64::from(sample_rate);
        let end = self.tones().iter().map(|t| t.at_s + t.len_s).fold(0.0, f64::max);
        let mut sound = vec![0.0; (end * fs) as usize];
        for t in self.tones() {
            let from = (t.at_s * fs) as usize;
            for (i, x) in sound.iter_mut().skip(from).take((t.len_s * fs) as usize).enumerate() {
                let s = i as f64 / fs;
                // No clicks: a click is all it takes to look like a strike.
                let edge = (s.min(t.len_s - s) / FADE_S).clamp(0.0, 1.0);
                *x += (0.35 * edge * (TAU * t.hz * s).sin()) as f32;
            }
        }
        sound
    }

    /// When its last tone begins.
    pub fn last_onset(self) -> Duration {
        Duration::from_secs_f64(self.tones().iter().map(|t| t.at_s).fold(0.0, f64::max))
    }
}

/// Keeps the microphone from taking the app's own sounds for strikes.
#[derive(Debug, Default)]
pub struct Deaf {
    until: Option<Instant>,
    /// What is being measured now is, or may contain, a signal.
    own: bool,
}

/// Room for the way through the sound card, the air and back.
const ECHO: Duration = Duration::from_millis(500);

impl Deaf {
    /// A signal is on its way; its last tone begins at `last_onset`.
    pub fn on_signal(&mut self, last_onset: Instant) {
        self.until = Some(last_onset + ECHO);
        self.own = true;
    }

    pub fn on_onset(&mut self, now: Instant) {
        self.own = self.until.is_some_and(|until| now < until);
    }

    /// Whether the strike being measured must not count.
    pub fn is_own(&self) -> bool {
        self.own
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muzykant_core::tuning::StopReason;

    #[test]
    fn signals_follow_the_card() {
        let turn = |op| Some(Order::Turn { op, step_cents: 1.0, left_cents: 1.0 });
        for (order, readable, cue) in [
            (turn(Op::Tighten), true, Cue::Up),
            (turn(Op::Loosen), true, Cue::Down),
            // The old order is still on the card, but nobody knows whether it holds.
            (turn(Op::Tighten), false, Cue::Look),
            (Some(Order::Hold { strikes_left: 1 }), true, Cue::Again),
            (Some(Order::Hold { strikes_left: 1 }), false, Cue::Look),
            (Some(Order::Strike), false, Cue::Look),
            (Some(Order::Stop(StopReason::Blind)), false, Cue::Stop),
            (Some(Order::Stop(StopReason::TooHigh)), true, Cue::Stop),
            (None, true, Cue::Done),
        ] {
            assert_eq!(Cue::after(order, readable), cue, "{order:?} {readable}");
        }
    }

    #[test]
    fn signals_are_short_quiet_enough_and_without_clicks() {
        for cue in Cue::ALL {
            let sound = cue.render(48_000);
            assert!(sound.len() < 48_000 * 6 / 10, "{cue:?}");
            assert!(sound.iter().all(|x| x.abs() < 0.5), "{cue:?}");
            let jump = sound.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(jump < 0.08, "{cue:?}: {jump}");
            assert!(sound[0].abs() < 1e-3 && sound[sound.len() - 1].abs() < 0.01, "{cue:?}");
        }
    }

    #[test]
    fn own_sound_is_not_a_strike_and_the_next_strike_is() {
        let (start, ms) = (Instant::now(), Duration::from_millis);
        let mut deaf = Deaf::default();
        deaf.on_onset(start);
        assert!(!deaf.is_own());
        deaf.on_signal(start + ms(140));
        assert!(deaf.is_own(), "a strike cut by a signal is spoiled too");
        for heard in [40, 180, 600] {
            deaf.on_onset(start + ms(heard));
            assert!(deaf.is_own(), "{heard}");
        }
        deaf.on_onset(start + ms(700));
        assert!(!deaf.is_own());
    }
}
