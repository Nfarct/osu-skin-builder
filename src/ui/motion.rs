use std::collections::HashMap;

use eframe::egui::{Color32, Context, Id};

use super::{texture::AssetKey, theme};

pub mod timing {
    pub const PRESS: f64 = 0.080;
    pub const MICRO: f64 = 0.100;
    pub const CONTROL: f64 = 0.140;
    pub const PANEL: f64 = 0.200;
    pub const SCREEN: f64 = 0.240;
    pub const TEXTURE: f64 = 0.160;
    pub const TOAST: f64 = 5.5;
}

#[derive(Debug, Clone, Copy)]
pub enum Easing {
    EaseOutCubic,
    EaseInOutCubic,
}

impl Easing {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::EaseOutCubic => ease_out_cubic(t),
            Self::EaseInOutCubic => ease_in_out_cubic(t),
        }
    }
}

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    started: f64,
    duration: f64,
    easing: Easing,
}

impl Tween {
    fn value(self, now: f64) -> f32 {
        if self.duration <= 0.0 {
            return self.to;
        }
        let t = ((now - self.started) / self.duration).clamp(0.0, 1.0) as f32;
        self.from + (self.to - self.from) * self.easing.apply(t)
    }

    fn finished(self, now: f64) -> bool {
        now - self.started >= self.duration
    }
}

#[derive(Default)]
pub struct Motion {
    tweens: HashMap<Id, Tween>,
    transitions: HashMap<Id, f64>,
    textures: HashMap<Id, TextureTransition>,
    reduced_motion: bool,
}

impl Motion {
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    pub fn value(
        &mut self,
        context: &Context,
        id: Id,
        target: f32,
        duration: f64,
        easing: Easing,
    ) -> f32 {
        let now = context.input(|input| input.time);
        let duration = if self.reduced_motion { 0.0 } else { duration };
        let tween = self.tweens.entry(id).or_insert(Tween {
            from: target,
            to: target,
            started: now,
            duration,
            easing,
        });
        if (tween.to - target).abs() > f32::EPSILON {
            let current = tween.value(now);
            *tween = Tween {
                from: current,
                to: target,
                started: now,
                duration,
                easing,
            };
        } else {
            tween.duration = duration;
            tween.easing = easing;
        }
        if !tween.finished(now) {
            context.request_repaint_after(std::time::Duration::from_millis(8));
        }
        tween.value(now)
    }

    pub fn colour(&mut self, context: &Context, id: Id, target: Color32, duration: f64) -> Color32 {
        let mut channel = |name: &'static str, value: u8| {
            self.value(
                context,
                Id::new((id, name)),
                value as f32,
                duration,
                Easing::EaseOutCubic,
            )
            .round()
            .clamp(0.0, 255.0) as u8
        };
        Color32::from_rgba_unmultiplied(
            channel("r", target.r()),
            channel("g", target.g()),
            channel("b", target.b()),
            channel("a", target.a()),
        )
    }

    pub fn reset(&mut self, id: Id) {
        self.tweens.remove(&id);
    }

    pub fn restart(&mut self, context: &Context, id: Id) {
        let now = context.input(|input| input.time);
        self.transitions.insert(id, now);
        context.request_repaint();
    }

    pub fn progress(&mut self, context: &Context, id: Id, duration: f64, easing: Easing) -> f32 {
        let now = context.input(|input| input.time);
        let duration = if self.reduced_motion { 0.0 } else { duration };
        let Some(started) = self.transitions.get(&id).copied() else {
            return 1.0;
        };
        let linear = ((now - started) / duration.max(f64::EPSILON)).clamp(0.0, 1.0) as f32;
        if linear < 1.0 {
            context.request_repaint_after(std::time::Duration::from_millis(8));
        } else {
            self.transitions.remove(&id);
        }
        easing.apply(linear)
    }

    pub fn texture(
        &mut self,
        context: &Context,
        id: Id,
        current: Option<&AssetKey>,
        current_ready: bool,
    ) -> TextureMix {
        let now = context.input(|input| input.time);
        let current = current.cloned();
        let ready = current.is_none() || current_ready;
        let transition = self
            .textures
            .entry(id)
            .or_insert_with(|| TextureTransition {
                previous: None,
                current: current.clone(),
                started: if ready { now - timing::TEXTURE } else { now },
                ready,
            });
        if transition.current != current {
            if transition.ready && transition.current.is_some() {
                transition.previous = transition.current.take();
            }
            transition.current = current;
            transition.started = now;
            transition.ready = ready;
        } else if ready && !transition.ready {
            transition.ready = true;
            transition.started = now;
        }
        let duration = if self.reduced_motion {
            f64::EPSILON
        } else {
            timing::TEXTURE
        };
        let linear = ((now - transition.started) / duration).clamp(0.0, 1.0) as f32;
        if linear < 1.0 || !transition.ready {
            context.request_repaint_after(std::time::Duration::from_millis(8));
        } else if transition.previous.is_some() {
            transition.previous = None;
        }
        TextureMix {
            previous: transition.previous.clone(),
            current: transition.current.clone(),
            progress: ease_out_cubic(linear),
        }
    }
}

struct TextureTransition {
    previous: Option<AssetKey>,
    current: Option<AssetKey>,
    started: f64,
    ready: bool,
}

pub struct TextureMix {
    pub previous: Option<AssetKey>,
    pub current: Option<AssetKey>,
    pub progress: f32,
}

impl TextureMix {
    pub fn paint(
        &self,
        context: &Context,
        textures: &super::texture::TextureCache,
        painter: &eframe::egui::Painter,
        rect: eframe::egui::Rect,
        tint: Color32,
        preserve_aspect: bool,
    ) -> bool {
        let mut drawn = false;
        if let Some(previous) = &self.previous {
            drawn |= textures.paint(
                context,
                previous,
                painter,
                rect,
                theme::mix(tint, Color32::TRANSPARENT, self.progress),
                preserve_aspect,
                1.0,
            );
        }
        if let Some(current) = &self.current {
            drawn |= textures.paint(
                context,
                current,
                painter,
                rect,
                theme::mix(Color32::TRANSPARENT, tint, self.progress),
                preserve_aspect,
                1.0,
            );
        }
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_curves_have_stable_endpoints() {
        for easing in [Easing::EaseOutCubic, Easing::EaseInOutCubic] {
            assert_eq!(easing.apply(0.0), 0.0);
            assert!((easing.apply(1.0) - 1.0).abs() < 0.001);
        }
    }
}
