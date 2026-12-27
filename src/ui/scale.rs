use std::time::{Duration, Instant};

use eframe::egui;

pub const PRESETS: [f32; 6] = [0.80, 0.90, 1.00, 1.10, 1.25, 1.50];
const DEBOUNCE: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub struct UiScale {
    applied: f32,
    pending: Option<(f32, Instant)>,
    dirty: bool,
}

impl UiScale {
    pub fn new(value: f32) -> Self {
        Self {
            applied: normalize(value),
            pending: None,
            dirty: true,
        }
    }

    pub fn set_immediate(&mut self, value: f32) {
        let value = normalize(value);
        let changed = (self.applied - value).abs() > f32::EPSILON;
        self.applied = value;
        self.pending = None;
        self.dirty |= changed;
    }

    pub fn applied(&self) -> f32 {
        self.applied
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn request(&mut self, value: f32) {
        self.request_at(value, Instant::now());
    }

    pub fn sync(&mut self, context: &egui::Context) {
        let now = Instant::now();
        if self.poll_at(now).is_some() {
            context.set_zoom_factor(self.applied);
        }
        if let Some((_, changed)) = self.pending {
            context.request_repaint_after(DEBOUNCE.saturating_sub(now.duration_since(changed)));
        }
    }

    fn request_at(&mut self, value: f32, now: Instant) {
        let target = normalize(value);
        if (self.applied - target).abs() <= f32::EPSILON {
            self.pending = None;
            return;
        }
        self.pending = Some((target, now));
    }

    fn poll_at(&mut self, now: Instant) -> Option<f32> {
        if let Some((target, changed)) = self.pending
            && now.duration_since(changed) >= DEBOUNCE
        {
            let changed = (self.applied - target).abs() > f32::EPSILON;
            self.applied = target;
            self.pending = None;
            self.dirty |= changed;
        }
        self.dirty.then(|| {
            self.dirty = false;
            self.applied
        })
    }
}

pub fn step(value: f32, direction: i32) -> f32 {
    if direction > 0 {
        PRESETS
            .into_iter()
            .find(|preset| *preset > value + 0.001)
            .unwrap_or(PRESETS[PRESETS.len() - 1])
    } else {
        PRESETS
            .into_iter()
            .rev()
            .find(|preset| *preset < value - 0.001)
            .unwrap_or(PRESETS[0])
    }
}

fn normalize(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(PRESETS[0], PRESETS[PRESETS.len() - 1])
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_waits_for_debounce_and_latest_value_wins() {
        let start = Instant::now();
        let mut scale = UiScale::new(1.0);
        assert_eq!(scale.poll_at(start), Some(1.0));
        scale.request_at(1.25, start);
        scale.request_at(1.50, start + Duration::from_millis(40));
        assert_eq!(scale.poll_at(start + Duration::from_millis(139)), None);
        assert_eq!(scale.applied, 1.0);
        assert_eq!(scale.poll_at(start + Duration::from_millis(140)), Some(1.5));
        assert_eq!(scale.poll_at(start + Duration::from_millis(200)), None);
    }

    #[test]
    fn repeated_scale_sequence_returns_to_identical_geometry_factor() {
        let mut scale = UiScale::new(1.0);
        let mut now = Instant::now();
        let _ = scale.poll_at(now);
        for _ in 0..10 {
            for value in [0.8, 1.0, 1.5, 1.0, 0.8, 1.0] {
                scale.request_at(value, now);
                now += Duration::from_millis(100);
                assert_eq!(scale.poll_at(now), Some(value));
            }
            assert_eq!(scale.applied, 1.0);
        }
    }

    #[test]
    fn immediate_preset_cancels_pending_slider_change() {
        let now = Instant::now();
        let mut scale = UiScale::new(1.0);
        let _ = scale.poll_at(now);
        scale.request_at(1.5, now);
        scale.set_immediate(0.8);
        assert_eq!(scale.poll_at(now + Duration::from_millis(100)), Some(0.8));
        assert_eq!(scale.poll_at(now + Duration::from_millis(200)), None);
    }

    #[test]
    fn setting_the_applied_value_again_does_not_mark_dirty() {
        let now = Instant::now();
        let mut scale = UiScale::new(1.0);
        let _ = scale.poll_at(now);
        scale.set_immediate(1.0);
        assert_eq!(scale.poll_at(now + Duration::from_millis(16)), None);
    }

    #[test]
    fn request_back_to_applied_value_cancels_pending_work() {
        let now = Instant::now();
        let mut scale = UiScale::new(1.0);
        let _ = scale.poll_at(now);
        scale.request_at(1.5, now);
        assert!(scale.is_pending());
        scale.request_at(1.0, now + Duration::from_millis(30));
        assert!(!scale.is_pending());
        assert_eq!(scale.poll_at(now + Duration::from_millis(400)), None);
        assert_eq!(scale.applied(), 1.0);
    }

    #[test]
    fn keyboard_steps_use_stable_presets() {
        assert_eq!(step(1.0, 1), 1.1);
        assert_eq!(step(1.1, 1), 1.25);
        assert_eq!(step(1.0, -1), 0.9);
        assert_eq!(step(0.8, -1), 0.8);
        assert_eq!(step(1.5, 1), 1.5);
    }
}
