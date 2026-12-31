//! Short movements of the panel. Nothing runs here by itself: the window asks
//! for the values of the moment, and only as long as something moves.

use std::time::{Duration, Instant};

use crate::{settings::Switch, ui::Action};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    /// The light on the thing under the mouse.
    Hover(Action),
    Knob(Switch),
    /// From one screen to another one.
    Page,
    Scroll,
}

struct Motion {
    key: Key,
    from: f32,
    to: f32,
    since: Instant,
    time: Duration,
}

impl Motion {
    fn part(&self, now: Instant) -> f32 {
        let passed = now.saturating_duration_since(self.since);
        (passed.as_secs_f32() / self.time.as_secs_f32()).min(1.0)
    }
}

#[derive(Default)]
pub struct Motions(Vec<Motion>);

impl Motions {
    /// Moves a value from where it is now. `from` counts when it rests.
    /// Without any time it is there at once.
    pub fn start(&mut self, key: Key, from: f32, to: f32, time: Duration, now: Instant) {
        let from = self.value(key, from, now);
        self.0.retain(|motion| motion.key != key);
        if from != to && !time.is_zero() {
            self.0.push(Motion {
                key,
                from,
                to,
                since: now,
                time,
            });
        }
    }

    /// Forgets a movement, so that the next one starts anew.
    pub fn stop(&mut self, key: Key) {
        self.0.retain(|motion| motion.key != key);
    }

    /// Whether a knob moves, or has just arrived.
    pub fn has_knob(&self) -> bool {
        let mut keys = self.0.iter().map(|motion| motion.key);
        keys.any(|key| matches!(key, Key::Knob(_)))
    }

    /// The value of the moment, or `rest` when it does not move.
    pub fn value(&self, key: Key, rest: f32, now: Instant) -> f32 {
        let motion = self.0.iter().find(|motion| motion.key == key);
        motion.map_or(rest, |motion| {
            // Fast at first, then slower and slower.
            let left = 1.0 - motion.part(now);
            motion.to + (motion.from - motion.to) * left * left * left
        })
    }

    /// Forgets what has arrived. Tells whether anything still moves.
    pub fn moving(&mut self, now: Instant) -> bool {
        self.0.retain(|motion| motion.part(now) < 1.0);
        !self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_move_turn_back_and_rest() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let time = Duration::from_millis(100);
        let mut motions = Motions::default();
        assert_eq!(motions.value(Key::Scroll, 7.0, start), 7.0);
        motions.start(Key::Scroll, 0.0, 80.0, time, start);
        let middle = motions.value(Key::Scroll, 80.0, at(50));
        assert!(middle > 60.0 && middle < 80.0);
        // Turned around in the middle: no jump.
        motions.start(Key::Scroll, 80.0, 0.0, time, at(50));
        assert_eq!(motions.value(Key::Scroll, 0.0, at(50)), middle);
        assert!(motions.moving(at(149)));
        assert!(!motions.moving(at(150)));
        assert_eq!(motions.value(Key::Scroll, 0.0, at(150)), 0.0);
        // Switched off.
        motions.start(Key::Page, 0.0, 1.0, Duration::ZERO, start);
        assert!(!motions.moving(start));
    }
}
