use crate::core::{model::Project, registry};

pub const LOGICAL_WIDTH: f32 = 640.0;
pub const LOGICAL_HEIGHT: f32 = 480.0;
/// Stable places the 512×384 playfield at storyboard (64, 56): 8 px below centre.
pub const PLAYFIELD_ORIGIN: [f32; 2] = [64.0, 56.0];
pub const DEMO_DURATION: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneTransform {
    pub scale: f32,
    pub offset: [f32; 2],
}

impl SceneTransform {
    pub fn fit(bounds: [f32; 2], zoom: Option<f32>) -> Self {
        let fit = (bounds[0] / LOGICAL_WIDTH)
            .min(bounds[1] / LOGICAL_HEIGHT)
            .max(0.01);
        let scale = zoom.map_or(fit, |zoom| fit * zoom.clamp(0.25, 4.0));
        Self {
            scale,
            offset: [
                (bounds[0] - LOGICAL_WIDTH * scale) * 0.5,
                (bounds[1] - LOGICAL_HEIGHT * scale) * 0.5,
            ],
        }
    }

    pub fn screen_point(self, logical: [f32; 2]) -> [f32; 2] {
        [
            self.offset[0] + logical[0] * self.scale,
            self.offset[1] + logical[1] * self.scale,
        ]
    }

    pub fn playfield_point(self, point: [f32; 2]) -> [f32; 2] {
        self.screen_point([
            PLAYFIELD_ORIGIN[0] + point[0],
            PLAYFIELD_ORIGIN[1] + point[1],
        ])
    }
}

pub fn circle_radius(circle_size: f32) -> f32 {
    (54.4 - 4.48 * circle_size.clamp(0.0, 10.0)) * 1.00041
}

/// Stable slider path radius is the hittable circle minus the 5 px hitcircle padding.
pub fn slider_path_radius(circle_size: f32) -> f32 {
    circle_radius(circle_size) * (59.0 / 64.0)
}

pub fn digit_advance(glyph_width: f32, overlap: f32) -> f32 {
    (glyph_width - overlap).max(glyph_width * 0.2)
}

pub fn approach_scale(age_before_hit: f32) -> f32 {
    1.0 + 3.0 * (age_before_hit / 0.85).clamp(0.0, 1.0)
}

pub fn hit_alpha(age_after_hit: f32) -> f32 {
    1.0 - (age_after_hit / 0.18).clamp(0.0, 1.0)
}

pub fn hit_digit_element(project: &Project) -> &'static str {
    let prefix = hit_circle_ini(project).and_then(|ini| ini.hit_circle_prefix.as_deref());
    match prefix {
        Some(prefix) if prefix.eq_ignore_ascii_case("score") => "score",
        Some(prefix) if prefix.eq_ignore_ascii_case("combo") => "combo",
        _ => "default",
    }
}

pub fn hit_circle_overlap(project: &Project) -> f32 {
    hit_circle_ini(project)
        .and_then(|ini| ini.hit_circle_overlap)
        .unwrap_or(-2) as f32
}

fn hit_circle_ini(project: &Project) -> Option<&crate::core::ini::SkinIni> {
    project
        .selected_source(registry::INI_HIT_CIRCLE)
        .or_else(|| project.selected_source(registry::INI_GENERAL))
        .and_then(|source| source.ini.as_ref())
}

pub fn cubic_point(points: [[f32; 2]; 4], t: f32) -> [f32; 2] {
    let t = t.clamp(0.0, 1.0);
    let u = 1.0 - t;
    let mut output = [0.0; 2];
    for axis in 0..2 {
        output[axis] = points[0][axis] * u * u * u
            + points[1][axis] * 3.0 * u * u * t
            + points[2][axis] * 3.0 * u * t * t
            + points[3][axis] * t * t * t;
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_radius_uses_stable_cs_curve() {
        assert!((circle_radius(4.0) - 36.48 * 1.00041).abs() < 0.001);
        assert!(circle_radius(0.0) > circle_radius(10.0));
        assert!((slider_path_radius(4.0) - circle_radius(4.0) * 59.0 / 64.0).abs() < 0.001);
    }

    #[test]
    fn playfield_origin_matches_stable_storyboard_offset() {
        assert_eq!(PLAYFIELD_ORIGIN, [64.0, 56.0]);
        let transform = SceneTransform::fit([640.0, 480.0], None);
        assert_eq!(transform.playfield_point([0.0, 0.0]), [64.0, 56.0]);
        assert_eq!(transform.playfield_point([256.0, 192.0]), [320.0, 248.0]);
    }

    #[test]
    fn fit_preserves_logical_aspect_ratio() {
        let transform = SceneTransform::fit([800.0, 600.0], None);
        assert!((transform.scale - 1.25).abs() < 0.001);
        assert_eq!(transform.offset, [0.0, 0.0]);
        let wide = SceneTransform::fit([1000.0, 600.0], None);
        assert_eq!(wide.offset, [100.0, 0.0]);
        assert_eq!(wide.screen_point([0.0, 0.0]), [100.0, 0.0]);
    }

    #[test]
    fn zoom_is_relative_to_fit_and_centred() {
        let fit = SceneTransform::fit([800.0, 600.0], None);
        let zoomed = SceneTransform::fit([800.0, 600.0], Some(1.5));
        assert!((zoomed.scale - fit.scale * 1.5).abs() < 0.001);
        assert_eq!(zoomed.screen_point([320.0, 240.0]), [400.0, 300.0]);
    }

    #[test]
    fn overlap_changes_spacing_without_collapsing_digits() {
        assert_eq!(digit_advance(20.0, 4.0), 16.0);
        assert_eq!(digit_advance(20.0, -2.0), 22.0);
        assert_eq!(digit_advance(20.0, 100.0), 4.0);
    }

    #[test]
    fn missing_hitcircle_overlap_uses_stable_default() {
        let project = crate::core::model::Project::default();
        assert_eq!(hit_circle_overlap(&project), -2.0);
    }

    #[test]
    fn hit_animation_has_stable_boundaries() {
        assert_eq!(approach_scale(0.85), 4.0);
        assert_eq!(approach_scale(0.0), 1.0);
        assert_eq!(hit_alpha(-0.1), 1.0);
        assert_eq!(hit_alpha(0.18), 0.0);
    }
}
