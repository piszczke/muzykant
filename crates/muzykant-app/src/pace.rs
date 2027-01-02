//! How long the rest of a pass will take, from how long the last steps took.

use std::collections::VecDeque;

/// The pace changes along the keyboard, so old steps stop counting.
const REMEMBERED: usize = 20;
/// Fewer steps say nothing yet.
const ENOUGH: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct Pace {
    last_s: Option<f64>,
    steps_s: VecDeque<f64>,
}

impl Pace {
    /// Something has been finished, or the pass has just begun. Time runs in seconds from
    /// any moment.
    pub fn step(&mut self, now_s: f64) {
        if let Some(last) = self.last_s.replace(now_s) {
            if self.steps_s.len() == REMEMBERED {
                self.steps_s.pop_front();
            }
            self.steps_s.push_back(now_s - last);
        }
    }

    /// The median, so that a break for tea does not count.
    pub fn left_s(&self, steps: usize) -> Option<f64> {
        let mut all: Vec<f64> = self.steps_s.iter().copied().collect();
        all.sort_by(f64::total_cmp);
        let median = all.get(all.len() / 2).filter(|_| all.len() >= ENOUGH)?;
        (steps > 0).then(|| median * steps as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_break_does_not_change_the_estimate_and_old_steps_are_forgotten() {
        let mut p = Pace::default();
        let mut now = 100.0;
        p.step(now);
        for i in 0..6 {
            assert_eq!(p.left_s(10).is_some(), i >= ENOUGH);
            now += if i == 2 { 3600.0 } else { 10.0 };
            p.step(now);
        }
        assert_eq!((p.left_s(10), p.left_s(0)), (Some(100.0), None));
        for _ in 0..REMEMBERED {
            now += 60.0;
            p.step(now);
        }
        assert_eq!(p.left_s(2), Some(120.0));
    }
}
