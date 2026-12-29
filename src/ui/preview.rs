use std::{path::PathBuf, time::Duration};

use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use serde::Deserialize;
use osu_skin_builder::core::{
    model::{BackgroundMode, Category, PreviewTab, Project},
    preview::{
        DEMO_DURATION, LOGICAL_HEIGHT, LOGICAL_WIDTH, SceneTransform, approach_scale,
        circle_radius, cubic_point, digit_advance, hit_alpha, hit_circle_overlap,
        hit_digit_element,
    },
    preview_engine::{EvaluatedScene, HitObjectKind, PreviewMode},
    registry,
};

use super::{
    motion::{Motion, TextureMix, timing},
    preview_session::PreviewSession,
    texture::{AssetKey, TextureCache, TextureSnapshot},
    theme,
};

const SLIDER_PATH: [[f32; 2]; 4] = [
    [72.0, 250.0],
    [126.0, 328.0],
    [230.0, 326.0],
    [292.0, 238.0],
];

#[derive(Debug)]
pub struct Playback {
    pub playing: bool,
    pub time: f32,
    pub zoom: Option<f32>,
    last_frame: Option<f64>,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            playing: true,
            time: 0.0,
            zoom: None,
            last_frame: None,
        }
    }
}

impl Playback {
    pub fn advance(&mut self, context: &egui::Context, speed: f32) {
        let now = context.input(|input| input.time);
        let elapsed = self
            .last_frame
            .map_or(0.0, |last| (now - last).clamp(0.0, 0.1));
        self.last_frame = Some(now);
        if self.playing {
            self.time = (self.time + elapsed as f32 * speed.clamp(0.1, 2.0)) % DEMO_DURATION;
            context.request_repaint_after(Duration::from_millis(16));
        }
    }

    pub fn replay(&mut self) {
        self.time = 0.0;
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ReferenceCase {
    pub map_hash: String,
    pub difficulty_path: PathBuf,
    pub time_ms: f64,
    pub screenshot_path: PathBuf,
    pub playfield_rect: [f32; 4],
    pub notes: String,
}

#[derive(Debug, Clone)]
pub struct ReferenceOverlay {
    pub open: bool,
    pub enabled: bool,
    pub screenshot_path: Option<PathBuf>,
    pub timestamp_ms: f64,
    pub opacity: f32,
    pub show_playfield_bounds: bool,
    pub show_object_centers: bool,
    pub difference_mode: bool,
    pub cases: Vec<ReferenceCase>,
}

impl Default for ReferenceOverlay {
    fn default() -> Self {
        Self {
            open: false,
            enabled: false,
            screenshot_path: None,
            timestamp_ms: 0.0,
            opacity: 0.45,
            show_playfield_bounds: true,
            show_object_centers: true,
            difference_mode: false,
            cases: load_reference_cases(),
        }
    }
}

fn load_reference_cases() -> Vec<ReferenceCase> {
    let path = std::path::Path::new("test-assets/reference_cases.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    context: &egui::Context,
    project: &Project,
    tab: PreviewTab,
    session: Option<&PreviewSession>,
    textures: &mut TextureCache,
    motion: &mut Motion,
    playback: &mut Playback,
    decorative_effects: bool,
) {
    show_with_reference(
        ui,
        context,
        project,
        tab,
        session,
        textures,
        motion,
        playback,
        decorative_effects,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn show_with_reference(
    ui: &mut egui::Ui,
    context: &egui::Context,
    project: &Project,
    tab: PreviewTab,
    session: Option<&PreviewSession>,
    textures: &mut TextureCache,
    motion: &mut Motion,
    playback: &mut Playback,
    decorative_effects: bool,
    reference: Option<&ReferenceOverlay>,
) {
    let size = ui.available_size().max(Vec2::splat(1.0));
    let (allocated, _) = ui.allocate_exact_size(size, Sense::hover());
    let rect = allocated.intersect(context.screen_rect());
    let transform = SceneTransform::fit([rect.width(), rect.height()], playback.zoom);
    let evaluated = session.and_then(PreviewSession::evaluated_scene);
    let centers: Vec<[f32; 2]> = evaluated
        .as_ref()
        .map(|scene| {
            scene
                .objects
                .iter()
                .map(|obj| [obj.object.position[0] + obj.stack_offset[0], obj.object.position[1] + obj.stack_offset[1]])
                .collect()
        })
        .unwrap_or_default();
    let real_time = session
        .filter(|session| session.state.mode != PreviewMode::Layout)
        .map(|session| session.state.time as f32 / 1000.0);
    let real_playing = session
        .filter(|session| session.state.mode != PreviewMode::Layout)
        .map(|session| session.state.playing);
    let mut renderer = Renderer {
        context,
        painter: ui.painter_at(rect),
        project,
        textures,
        motion,
        rect,
        transform,
        time: real_time.unwrap_or(playback.time),
        playing: real_playing.unwrap_or(playback.playing),
        session,
        evaluated,
        decorative_effects,
    };
    renderer.background();
    match tab {
        PreviewTab::Gameplay if renderer.evaluated.is_some() => renderer.map_gameplay(),
        PreviewTab::Gameplay => renderer.gameplay(),
        PreviewTab::Spinner => renderer.spinner(),
        PreviewTab::SongSelect => renderer.song_select(),
        PreviewTab::Results => renderer.results(),
        PreviewTab::PauseFail => renderer.pause_fail(),
        PreviewTab::Mods => renderer.mods(),
    }
    if let Some(reference) = reference.filter(|r| r.enabled) {
        renderer.reference_overlay(reference, &centers);
    }
}

#[derive(Clone, Copy)]
enum NumberAlign {
    Left,
    Center,
    Right,
}

struct Renderer<'a> {
    context: &'a egui::Context,
    painter: egui::Painter,
    project: &'a Project,
    textures: &'a mut TextureCache,
    motion: &'a mut Motion,
    rect: Rect,
    transform: SceneTransform,
    time: f32,
    playing: bool,
    session: Option<&'a PreviewSession>,
    evaluated: Option<EvaluatedScene<'a>>,
    decorative_effects: bool,
}

impl Renderer<'_> {
    fn background(&mut self) {
        let target = match self.project.preview.background {
            BackgroundMode::Dark => theme::PREVIEW_DARK,
            BackgroundMode::Medium => theme::PREVIEW_MEDIUM,
            BackgroundMode::Custom => Color32::from_rgb(24, 24, 28),
        };
        let colour = self.motion.colour(
            self.context,
            Id::new(("preview", "background_colour")),
            target,
            timing::CONTROL,
        );
        self.painter.rect_filled(self.rect, 0.0, colour);
        if let Some(path) = self
            .session
            .filter(|session| session.state.mode != PreviewMode::Layout)
            .and_then(PreviewSession::background_path)
        {
            let key = AssetKey::standalone(path);
            let snapshot = self.textures.state(self.context, &key);
            let ready = matches!(snapshot, TextureSnapshot::Ready(_));
            let failure = match snapshot {
                TextureSnapshot::Failed(error) => Some(error),
                _ => None,
            };
            let mix = self.motion.texture(
                self.context,
                Id::new(("preview", "beatmap_background")),
                Some(&key),
                ready,
            );
            if !self.paint_background(&mix) && mix.previous.is_none() {
                if let Some(error) = failure {
                    self.scene_message(&format!("Не удалось загрузить фон карты: {error}"));
                } else {
                    self.scene_message("Загрузка фона карты…");
                }
            }
            let dim = self.project.preview.background_dim.clamp(0.0, 1.0);
            self.painter.rect_filled(
                self.rect,
                0.0,
                Color32::from_black_alpha((dim * 220.0) as u8),
            );
            return;
        }
        if self.project.preview.background == BackgroundMode::Custom {
            if let Some(path) = &self.project.preview.custom_background {
                let key = AssetKey::standalone(path.clone());
                let ready = matches!(
                    self.textures.state(self.context, &key),
                    TextureSnapshot::Ready(_)
                );
                let mix = self.motion.texture(
                    self.context,
                    Id::new(("preview", "custom_background")),
                    Some(&key),
                    ready,
                );
                if !self.paint_background(&mix) && mix.previous.is_none() {
                    let message = match self.textures.state(self.context, &key) {
                        TextureSnapshot::Failed(_) => "Не удалось загрузить выбранный фон",
                        _ => "Загрузка фона…",
                    };
                    self.scene_message(message);
                }
            } else {
                self.scene_message("Выберите изображение для фона");
            }
        }
        let dim = self.project.preview.background_dim.clamp(0.0, 1.0);
        self.painter.rect_filled(
            self.rect,
            0.0,
            Color32::from_black_alpha((dim * 220.0) as u8),
        );
    }

    fn paint_background(&self, mix: &TextureMix) -> bool {
        let mut drawn = false;
        for (key, alpha) in [
            (&mix.previous, 1.0 - mix.progress),
            (&mix.current, mix.progress),
        ] {
            if let Some(key) = key
                && let Some(texture) = self.textures.get(self.context, key)
            {
                self.painter.image(
                    texture.id(),
                    cover_rect(self.rect, texture.size_vec2()),
                    uv_rect(),
                    Color32::from_white_alpha((alpha * 255.0) as u8),
                );
                drawn = true;
            }
        }
        drawn
    }

    fn scene_message(&self, message: &str) {
        self.painter.text(
            self.rect.center(),
            Align2::CENTER_CENTER,
            message,
            theme::body_font(theme::type_scale::BODY),
            theme::TEXT_SECONDARY,
        );
    }

    fn screen(&self, point: [f32; 2]) -> Pos2 {
        let point = self.transform.screen_point(point);
        self.rect.min + Vec2::new(point[0], point[1])
    }

    fn playfield(&self, point: [f32; 2]) -> Pos2 {
        let point = self.transform.playfield_point(point);
        self.rect.min + Vec2::new(point[0], point[1])
    }

    fn length(&self, value: f32) -> f32 {
        value * self.transform.scale
    }

    fn gameplay(&mut self) {
        let radius = circle_radius(self.project.preview.circle_size);
        let colours = self.combo_colours();
        let first = rgb(colours.first().copied().unwrap_or([255, 102, 171]));
        let second = rgb(colours.get(1).copied().unwrap_or([102, 204, 255]));
        let third = rgb(colours.get(2).copied().unwrap_or([140, 102, 255]));
        let objects = [
            ([74.0, 70.0], 1, 1.40, first),
            ([190.0, 58.0], 2, 2.00, second),
            ([272.0, 116.0], 3, 2.60, third),
            ([414.0, 66.0], 4, 3.55, second),
            ([450.0, 156.0], 5, 4.15, third),
            ([402.0, 246.0], 6, 4.75, first),
        ];
        let scene_alpha = ((DEMO_DURATION - self.time) / 0.38).clamp(0.0, 1.0);

        if self.project.preview.show_slider {
            self.slider(radius, first, scene_alpha);
        }
        if self.project.preview.show_approach {
            for (position, _, hit, colour) in objects {
                self.approach(position, hit, radius, colour, scene_alpha);
            }
            if self.project.preview.show_slider {
                self.approach(SLIDER_PATH[0], 3.05, radius, first, scene_alpha);
            }
        }
        for (position, number, hit, colour) in objects {
            self.hit_object(position, number, hit, radius, colour, scene_alpha);
        }
        if self.project.preview.show_slider {
            self.hit_object(SLIDER_PATH[0], 7, 3.05, radius, first, scene_alpha);
            self.slider_ball(radius, scene_alpha);
            self.reverse_arrow(radius, scene_alpha);
        }
        if self.project.preview.show_hud {
            self.hud(scene_alpha);
        }
        self.cursor();
        if !self.has_selection(&[Category::Gameplay, Category::Numbers, Category::Cursor]) {
            self.painter.text(
                self.screen([LOGICAL_WIDTH * 0.5, LOGICAL_HEIGHT - 18.0]),
                Align2::CENTER_CENTER,
                "Стандартный fallback · выберите источники элементов",
                theme::body_font(self.length(11.0).max(10.0)),
                theme::TEXT_TERTIARY,
            );
        }
    }

    fn map_gameplay(&mut self) {
        let Some(scene) = self.evaluated.take() else {
            return;
        };
        let Some(map) = self.session.and_then(PreviewSession::current_map) else {
            return;
        };
        let radius = circle_radius(scene.circle_size);
        let map_point = |x: f32, y: f32| -> [f32; 2] {
            [x, if scene.hard_rock { 384.0 - y } else { y }]
        };
        let colours = if map.combo_colours.is_empty() {
            self.combo_colours()
        } else {
            map.combo_colours.clone()
        };
        let colour = |index: usize| {
            rgb(colours
                .get(index % colours.len().max(1))
                .copied()
                .unwrap_or([255, 102, 171]))
        };
        let ini_colours = self
            .project
            .selected_source(registry::INI_COLOURS)
            .or_else(|| self.project.selected_source(registry::INI_GENERAL))
            .and_then(|source| source.ini.as_ref());
        let ini_general = self
            .project
            .selected_source(registry::INI_GENERAL)
            .or_else(|| self.project.selected_source(registry::INI_HIT_CIRCLE))
            .and_then(|source| source.ini.as_ref());
        let slider_border_rgb = ini_colours.and_then(|ini| ini.slider_border());
        let slider_track_rgb = ini_colours.and_then(|ini| ini.slider_track_override());
        let overlay_above_number = ini_general.is_none_or(|ini| ini.hit_circle_overlay_above_number());

        for evaluated in scene.objects.iter().rev() {
            let HitObjectKind::Slider(slider) = &evaluated.object.kind else {
                continue;
            };
            let offset = evaluated.stack_offset;
            let points: Vec<Pos2> = slider
                .path
                .samples()
                .iter()
                .map(|point| self.playfield(map_point(point[0] + offset[0], point[1] + offset[1])))
                .collect();
            if points.len() < 2 {
                continue;
            }
            let combo = colour(evaluated.object.combo_colour);
            let border = with_alpha(
                slider_border_rgb.map_or(Color32::WHITE, rgb),
                evaluated.alpha * 0.92,
            );
            let track = slider_track_rgb.map_or_else(
                || {
                    Color32::from_rgba_unmultiplied(
                        (f32::from(combo.r()) * 0.22) as u8,
                        (f32::from(combo.g()) * 0.22) as u8,
                        (f32::from(combo.b()) * 0.22) as u8,
                        (evaluated.alpha * 155.0) as u8,
                    )
                },
                |c| {
                    Color32::from_rgba_unmultiplied(
                        c[0],
                        c[1],
                        c[2],
                        (evaluated.alpha * 155.0) as u8,
                    )
                },
            );
            let gl_border = slider_border_rgb.map_or(Color32::WHITE, rgb);
            let gl_track = slider_track_rgb.map_or_else(
                || {
                    Color32::from_rgb(
                        (f32::from(combo.r()) * 0.22) as u8,
                        (f32::from(combo.g()) * 0.22) as u8,
                        (f32::from(combo.b()) * 0.22) as u8,
                    )
                },
                rgb,
            );
            if !super::slider_gl::paint_slider_gl(
                &self.painter,
                super::slider_gl::SliderDrawSpec {
                    clip_rect: self.rect,
                    points: points.clone(),
                    radius_px: self.length(radius * 0.95),
                    border: gl_border,
                    track: gl_track,
                    alpha: evaluated.alpha,
                },
            ) {
                let shadow_color = Color32::from_black_alpha((evaluated.alpha * 110.0) as u8);
                let center_track = Color32::from_rgba_unmultiplied(
                    track.r().saturating_add(24),
                    track.g().saturating_add(24),
                    track.b().saturating_add(24),
                    (evaluated.alpha * 125.0) as u8,
                );
                paint_slider_ribbon(&self.painter, &points, self.length(radius * 0.95), shadow_color, shadow_color);
                paint_slider_ribbon(&self.painter, &points, self.length(radius * 0.90), border, border);
                paint_slider_ribbon(&self.painter, &points, self.length(radius * 0.81), track, center_track);
            }
            if slider.beat_length > 0.0 && map.difficulty.slider_tick_rate > 0.0 {
                let tick_ms = slider.beat_length / f64::from(map.difficulty.slider_tick_rate);
                if tick_ms > 10.0 && slider.span_duration > tick_ms + 10.0 {
                    let mut elapsed_tick = tick_ms;
                    while elapsed_tick < slider.span_duration - 10.0 {
                        let p = slider
                            .path
                            .position_at_progress(elapsed_tick / slider.span_duration);
                        let pos = self.playfield(map_point(p[0] + offset[0], p[1] + offset[1]));
                        if !self.draw_asset(
                            "sliderscorepoint",
                            pos,
                            radius * 0.26,
                            Color32::from_white_alpha((evaluated.alpha * 220.0) as u8),
                            0.0,
                        ) {
                            self.painter.circle_filled(
                                pos,
                                self.length(radius * 0.09).max(1.5),
                                Color32::from_white_alpha((evaluated.alpha * 210.0) as u8),
                            );
                        }
                        elapsed_tick += tick_ms;
                    }
                }
            }
            if slider.slides > 1 && slider.span_duration > 0.0 {
                let samples = slider.path.samples();
                let current_span = if scene.map_time <= evaluated.object.start_time {
                    0
                } else {
                    ((scene.map_time - evaluated.object.start_time) / slider.span_duration).floor()
                        as u16
                };
                let max_turn_span = slider.slides.saturating_sub(2);
                let has_end_turn = (0..=max_turn_span).any(|s| s % 2 == 0 && s >= current_span);
                let has_start_turn = scene.map_time >= evaluated.object.start_time
                    && (0..=max_turn_span).any(|s| s % 2 == 1 && s >= current_span);
                if samples.len() >= 2 && has_end_turn {
                    let end = samples[samples.len() - 1];
                    let prev = samples[samples.len() - 2];
                    let angle = (end[1] - prev[1]).atan2(end[0] - prev[0]);
                    let centre = self.playfield(map_point(end[0] + offset[0], end[1] + offset[1]));
                    if !self.draw_asset(
                        "reversearrow",
                        centre,
                        radius * 1.8,
                        Color32::from_white_alpha((evaluated.alpha * 255.0) as u8),
                        angle,
                    ) {
                        let direction = Vec2::angled(angle);
                        let side = Vec2::angled(angle + std::f32::consts::FRAC_PI_2);
                        let tip = centre + direction * self.length(radius * 0.65);
                        let base = centre - direction * self.length(radius * 0.35);
                        self.painter.add(Shape::convex_polygon(
                            vec![
                                tip,
                                base + side * self.length(radius * 0.48),
                                base - side * self.length(radius * 0.48),
                            ],
                            Color32::from_white_alpha((evaluated.alpha * 230.0) as u8),
                            Stroke::NONE,
                        ));
                    }
                }
                if samples.len() >= 2 && has_start_turn {
                    let start = samples[0];
                    let next = samples[1];
                    let start_angle = (start[1] - next[1]).atan2(start[0] - next[0]);
                    let start_centre =
                        self.playfield(map_point(start[0] + offset[0], start[1] + offset[1]));
                    let _ = self.draw_asset(
                        "reversearrow",
                        start_centre,
                        radius * 1.8,
                        Color32::from_white_alpha((evaluated.alpha * 255.0) as u8),
                        start_angle,
                    );
                }
            }
            if self.project.preview.show_approach {
                if let Some(scale) = evaluated.approach_scale {
                    let approach_tint =
                        with_alpha(colour(evaluated.object.combo_colour), evaluated.approach_alpha);
                    self.map_approach(
                        self.playfield(map_point(
                            evaluated.object.position[0] + offset[0],
                            evaluated.object.position[1] + offset[1],
                        )),
                        radius * 2.0 * scale,
                        approach_tint,
                    );
                }
            }
        }

        for pair in scene.objects.windows(2) {
            let a = &pair[0];
            let b = &pair[1];
            if b.object.new_combo
                || matches!(a.object.kind, HitObjectKind::Spinner)
                || matches!(b.object.kind, HitObjectKind::Spinner)
            {
                continue;
            }
            let a_end = match &a.object.kind {
                HitObjectKind::Slider(s) => {
                    let end = s.path.position_at_progress(if s.slides % 2 == 1 { 1.0 } else { 0.0 });
                    [end[0] + a.stack_offset[0], end[1] + a.stack_offset[1]]
                }
                _ => [
                    a.object.position[0] + a.stack_offset[0],
                    a.object.position[1] + a.stack_offset[1],
                ],
            };
            let b_start = [
                b.object.position[0] + b.stack_offset[0],
                b.object.position[1] + b.stack_offset[1],
            ];
            let pa = self.playfield(map_point(a_end[0], a_end[1]));
            let pb = self.playfield(map_point(b_start[0], b_start[1]));
            let dist = (pb - pa).length();
            if dist > self.length(radius * 2.2) {
                let fp_alpha = a.alpha.min(b.alpha) * 0.55;
                let dir = (pb - pa) / dist;
                let inset = self.length(radius * 0.9);
                let start_p = pa + dir * inset;
                let end_p = pb - dir * inset;
                self.painter.line_segment(
                    [start_p, end_p],
                    Stroke::new(
                        self.length(2.2).max(1.0),
                        Color32::from_white_alpha((fp_alpha * 190.0) as u8),
                    ),
                );
            }
        }

        for evaluated in scene.objects.iter().rev() {
            let head_after = if matches!(evaluated.object.kind, HitObjectKind::Slider(_)) {
                ((scene.map_time - evaluated.object.start_time) / 160.0).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let head_alpha = evaluated.alpha * (1.0 - head_after);
            let head_scale = if matches!(evaluated.object.kind, HitObjectKind::Slider(_)) {
                1.0 + 0.25 * head_after
            } else {
                evaluated.hit_scale
            };
            let tint = with_alpha(colour(evaluated.object.combo_colour), head_alpha);
            let offset = evaluated.stack_offset;
            let centre = self.playfield(map_point(
                evaluated.object.position[0] + offset[0],
                evaluated.object.position[1] + offset[1],
            ));
            match &evaluated.object.kind {
                HitObjectKind::Circle | HitObjectKind::Slider(_) => {
                    if head_alpha > 0.01 {
                        let diameter = radius * 2.0 * head_scale;
                        if !self.draw_asset("hitcircle", centre, diameter, tint, 0.0) {
                            self.painter.circle_filled(
                                centre,
                                self.length(radius * 0.94 * head_scale),
                                tint,
                            );
                        }
                        if !overlay_above_number
                            && !self.draw_asset(
                                "hitcircleoverlay",
                                centre,
                                diameter,
                                Color32::from_white_alpha((head_alpha * 255.0) as u8),
                                0.0,
                            )
                        {
                            self.painter.circle_stroke(
                                centre,
                                self.length(radius * 0.96 * head_scale),
                                Stroke::new(self.length(2.0).max(1.0), tint),
                            );
                        }
                        let number_rect =
                            Rect::from_center_size(centre, Vec2::splat(self.length(diameter * 0.49)));
                        if !self.draw_number(
                            hit_digit_element(self.project),
                            evaluated.object.id,
                            &evaluated.object.combo_number.to_string(),
                            number_rect,
                            Color32::from_white_alpha((head_alpha * 255.0) as u8),
                            NumberAlign::Center,
                            hit_circle_overlap(self.project),
                        ) {
                            self.painter.text(
                                centre,
                                Align2::CENTER_CENTER,
                                evaluated.object.combo_number.to_string(),
                                theme::mono_font(self.length(diameter * 0.45).max(8.0)),
                                Color32::from_white_alpha((head_alpha * 255.0) as u8),
                            );
                        }
                        if overlay_above_number
                            && !self.draw_asset(
                                "hitcircleoverlay",
                                centre,
                                diameter,
                                Color32::from_white_alpha((head_alpha * 255.0) as u8),
                                0.0,
                            )
                        {
                            self.painter.circle_stroke(
                                centre,
                                self.length(radius * 0.96 * head_scale),
                                Stroke::new(self.length(2.0).max(1.0), tint),
                            );
                        }
                    }
                    if matches!(evaluated.object.kind, HitObjectKind::Circle)
                        && self.project.preview.show_approach
                    {
                        if let Some(scale) = evaluated.approach_scale {
                            let approach_tint = with_alpha(
                                colour(evaluated.object.combo_colour),
                                evaluated.approach_alpha,
                            );
                            self.map_approach(centre, radius * 2.0 * scale, approach_tint);
                        }
                    }
                }
                HitObjectKind::Spinner => {
                    let centre = self.screen([320.0, 240.0]);
                    let size = Vec2::splat(self.length(360.0));
                    let tint = Color32::from_white_alpha((evaluated.alpha * 255.0) as u8);
                    if !self.draw_image_centred("spinner-circle", centre, size, tint) {
                        self.painter.circle_stroke(
                            centre,
                            self.length(160.0),
                            Stroke::new(self.length(12.0).max(1.0), tint),
                        );
                    }
                    let total = (evaluated.object.end_time - evaluated.object.start_time).max(1.0);
                    let remaining = ((evaluated.object.end_time - scene.map_time) / total)
                        .clamp(0.0, 1.0) as f32;
                    if remaining > 0.0 {
                        let approach = Vec2::splat(self.length(360.0 * remaining));
                        if !self.draw_image_centred("spinner-approachcircle", centre, approach, tint)
                        {
                            self.painter.circle_stroke(
                                centre,
                                self.length(160.0 * remaining),
                                Stroke::new(self.length(3.0).max(1.0), tint),
                            );
                        }
                    }
                }
            }
            if let HitObjectKind::Slider(_) = &evaluated.object.kind {
                if scene.map_time >= evaluated.object.start_time
                    && scene.map_time <= evaluated.object.end_time
                {
                    let ball = self.playfield(evaluated.position);
                    self.draw_animated(
                        "sliderfollowcircle",
                        ball,
                        radius * 2.45,
                        Color32::from_white_alpha((evaluated.alpha * 190.0) as u8),
                    );
                    if !self.draw_animated_rotated(
                        "sliderb",
                        ball,
                        radius * 1.82,
                        Color32::from_white_alpha((evaluated.alpha * 255.0) as u8),
                        evaluated.slider_angle.unwrap_or(0.0),
                    ) {
                        self.painter.circle_filled(
                            ball,
                            self.length(radius * 0.84),
                            Color32::from_white_alpha((evaluated.alpha * 255.0) as u8),
                        );
                    }
                }
            }
        }
        if let Some(cursor) = scene.cursor {
            self.replay_cursor(cursor.position, cursor.keys != 0, &scene.cursor_trail);
        }
    }

    fn reference_overlay(&mut self, reference: &ReferenceOverlay, centers: &[[f32; 2]]) {
        if let Some(path) = &reference.screenshot_path {
            let key = AssetKey::standalone(path.clone());
            if let Some(texture) = self.textures.get(self.context, &key) {
                let target = fit_rect(self.rect, texture.size_vec2());
                let alpha = (reference.opacity.clamp(0.0, 1.0) * 255.0) as u8;
                let tint = if reference.difference_mode {
                    Color32::from_rgba_unmultiplied(120, 255, 220, alpha)
                } else {
                    Color32::from_white_alpha(alpha)
                };
                self.painter.image(texture.id(), target, uv_rect(), tint);
            }
        }
        if reference.show_playfield_bounds {
            let screen_bounds = Rect::from_min_max(
                self.screen([0.0, 0.0]),
                self.screen([LOGICAL_WIDTH, LOGICAL_HEIGHT]),
            );
            self.painter.rect_stroke(
                screen_bounds,
                0.0,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
                egui::StrokeKind::Middle,
            );
            let playfield_bounds = Rect::from_min_max(
                self.playfield([0.0, 0.0]),
                self.playfield([512.0, 384.0]),
            );
            let colour = if reference.difference_mode {
                Color32::from_rgb(0, 240, 255)
            } else {
                theme::ACCENT
            };
            self.painter.rect_stroke(
                playfield_bounds,
                0.0,
                Stroke::new(1.5_f32, colour),
                egui::StrokeKind::Middle,
            );
        }
        if reference.show_object_centers {
            let colour = if reference.difference_mode {
                Color32::from_rgb(255, 230, 80)
            } else {
                Color32::from_rgb(100, 255, 140)
            };
            for point in centers {
                let pos = self.playfield(*point);
                self.painter.line_segment(
                    [pos - Vec2::new(6.0, 0.0), pos + Vec2::new(6.0, 0.0)],
                    Stroke::new(1.5_f32, colour),
                );
                self.painter.line_segment(
                    [pos - Vec2::new(0.0, 6.0), pos + Vec2::new(0.0, 6.0)],
                    Stroke::new(1.5_f32, colour),
                );
            }
        }
    }

    fn map_approach(&mut self, centre: Pos2, diameter: f32, tint: Color32) {
        if !self.draw_asset("approachcircle", centre, diameter, tint, 0.0) {
            self.painter.circle_stroke(
                centre,
                self.length(diameter * 0.5),
                Stroke::new(self.length(2.0).max(1.0), tint),
            );
        }
    }

    fn approach(&mut self, position: [f32; 2], hit: f32, radius: f32, colour: Color32, scene: f32) {
        let before = hit - self.time;
        if !(0.0..=0.85).contains(&before) {
            return;
        }
        let diameter = radius * 2.0 * approach_scale(before);
        let alpha = ((0.85 - before) / 0.2).clamp(0.25, 1.0) * scene;
        let tint = with_alpha(colour, alpha * 0.9);
        if !self.draw_asset(
            "approachcircle",
            self.playfield(position),
            diameter,
            tint,
            0.0,
        ) {
            self.painter.circle_stroke(
                self.playfield(position),
                self.length(diameter * 0.5),
                Stroke::new(self.length(2.4).max(1.0), tint),
            );
        }
    }

    fn hit_object(
        &mut self,
        position: [f32; 2],
        number: u32,
        hit: f32,
        radius: f32,
        colour: Color32,
        scene: f32,
    ) {
        let age = self.time - hit;
        let alpha = if age >= 0.0 { hit_alpha(age) } else { 1.0 } * scene;
        if alpha <= 0.001 {
            return;
        }
        let scale = if age >= 0.0 {
            1.0 - (age / 0.18).clamp(0.0, 1.0) * 0.07
        } else {
            1.0
        };
        let centre = self.playfield(position);
        let diameter = radius * 2.0 * scale;
        if !self.draw_asset(
            "hitcircle",
            centre,
            diameter,
            with_alpha(colour, alpha),
            0.0,
        ) {
            self.painter.circle_filled(
                centre,
                self.length(diameter * 0.47),
                with_alpha(colour, alpha * 0.82),
            );
        }
        if !self.draw_asset(
            "hitcircleoverlay",
            centre,
            diameter,
            Color32::from_white_alpha((alpha * 255.0) as u8),
            0.0,
        ) {
            self.painter.circle_stroke(
                centre,
                self.length(diameter * 0.48),
                Stroke::new(
                    self.length(2.8).max(1.0),
                    Color32::from_white_alpha((alpha * 235.0) as u8),
                ),
            );
        }
        let number_height = diameter * 0.49;
        let rect = Rect::from_center_size(centre, Vec2::splat(self.length(number_height)));
        if !self.draw_number(
            hit_digit_element(self.project),
            u64::from(number),
            &number.to_string(),
            rect,
            Color32::from_white_alpha((alpha * 255.0) as u8),
            NumberAlign::Center,
            hit_circle_overlap(self.project),
        ) {
            self.painter.text(
                centre,
                Align2::CENTER_CENTER,
                number.to_string(),
                theme::mono_font(self.length(number_height).max(10.0)),
                Color32::from_white_alpha((alpha * 255.0) as u8),
            );
        }
    }

    fn slider(&mut self, radius: f32, colour: Color32, scene: f32) {
        let alpha = if self.time > 5.35 {
            ((DEMO_DURATION - self.time) / 0.65).clamp(0.0, 1.0)
        } else {
            1.0
        } * scene;
        let points: Vec<Pos2> = (0..=72)
            .map(|index| self.playfield(cubic_point(SLIDER_PATH, index as f32 / 72.0)))
            .collect();
        let outer = self.length(radius * 1.94);
        let border = self.length(radius * 1.82);
        let inner = self.length(radius * 1.58);
        self.painter.add(Shape::line(
            points.clone(),
            Stroke::new(outer, Color32::from_black_alpha((alpha * 205.0) as u8)),
        ));
        self.painter.add(Shape::line(
            points.clone(),
            Stroke::new(border, with_alpha(colour, alpha * 0.84)),
        ));
        self.painter.add(Shape::line(
            points,
            Stroke::new(
                inner,
                Color32::from_rgba_unmultiplied(25, 25, 31, (alpha * 245.0) as u8),
            ),
        ));
        for (position, number) in [(SLIDER_PATH[0], 0), (SLIDER_PATH[3], 1)] {
            let centre = self.playfield(position);
            self.painter.circle_filled(
                centre,
                self.length(radius * 0.79),
                Color32::from_rgba_unmultiplied(25, 25, 31, (alpha * 245.0) as u8),
            );
            self.painter.circle_stroke(
                centre,
                self.length(radius * 0.91),
                Stroke::new(self.length(2.0), with_alpha(colour, alpha * 0.84)),
            );
            let _ = number;
        }
        if self.decorative_effects && self.element_available("sliderscorepoint") {
            for t in [0.25, 0.5, 0.75] {
                self.draw_asset(
                    "sliderscorepoint",
                    self.playfield(cubic_point(SLIDER_PATH, t)),
                    radius * 0.25,
                    Color32::from_white_alpha((alpha * 210.0) as u8),
                    0.0,
                );
            }
        }
    }

    fn slider_ball(&mut self, radius: f32, scene: f32) {
        let progress = if self.time < 3.0 {
            0.0
        } else if self.time <= 4.25 {
            (self.time - 3.0) / 1.25
        } else if self.time <= 4.55 {
            1.0
        } else if self.time <= 5.65 {
            1.0 - (self.time - 4.55) / 1.1
        } else {
            0.0
        };
        if !(3.0..=5.7).contains(&self.time) {
            return;
        }
        let position = self.playfield(cubic_point(SLIDER_PATH, progress));
        self.draw_animated(
            "sliderfollowcircle",
            position,
            radius * 2.45,
            Color32::from_white_alpha((scene * 190.0) as u8),
        );
        if !self.draw_animated(
            "sliderb",
            position,
            radius * 1.82,
            Color32::from_white_alpha((scene * 255.0) as u8),
        ) {
            self.painter.circle_filled(
                position,
                self.length(radius * 0.84),
                Color32::from_rgb(245, 243, 246).gamma_multiply(scene),
            );
            self.painter.circle_filled(
                position,
                self.length(radius * 0.58),
                Color32::from_rgb(72, 67, 78).gamma_multiply(scene),
            );
        }
    }

    fn reverse_arrow(&mut self, radius: f32, scene: f32) {
        let end = SLIDER_PATH[3];
        let previous = cubic_point(SLIDER_PATH, 0.98);
        let angle = (end[1] - previous[1]).atan2(end[0] - previous[0]);
        let centre = self.playfield(end);
        if !self.draw_asset(
            "reversearrow",
            centre,
            radius * 1.8,
            Color32::from_white_alpha((scene * 255.0) as u8),
            angle,
        ) {
            let direction = Vec2::angled(angle);
            let side = Vec2::angled(angle + std::f32::consts::FRAC_PI_2);
            let tip = centre + direction * self.length(radius * 0.65);
            let base = centre - direction * self.length(radius * 0.35);
            self.painter.add(Shape::convex_polygon(
                vec![
                    tip,
                    base + side * self.length(radius * 0.48),
                    base - side * self.length(radius * 0.48),
                ],
                Color32::from_white_alpha((scene * 230.0) as u8),
                Stroke::NONE,
            ));
        }
    }

    /// Демо-HUD режима «Макет»: примерные цифры для подбора элементов скина.
    /// В реальных режимах (`map_gameplay`) HUD не рисуется, чтобы не выдумывать
    /// live score, combo и judgement'ы.
    fn hud(&mut self, scene: f32) {
        let hits = [1.40, 2.00, 2.60, 3.05, 3.55, 4.15, 4.75]
            .into_iter()
            .filter(|hit| self.time >= *hit)
            .count();
        let score = 298000 + hits as u32 * 731;
        let score_rect = Rect::from_min_size(
            self.screen([452.0, 14.0]),
            Vec2::new(self.length(174.0), self.length(28.0)),
        );
        if !self.draw_number(
            "score",
            1,
            &format!("{score:08}"),
            score_rect,
            Color32::from_white_alpha((scene * 245.0) as u8),
            NumberAlign::Right,
            0.0,
        ) {
            self.painter.text(
                score_rect.right_center(),
                Align2::RIGHT_CENTER,
                format!("{score:08}"),
                theme::mono_font(self.length(23.0).max(11.0)),
                Color32::from_white_alpha((scene * 245.0) as u8),
            );
        }
        let combo_rect = Rect::from_min_size(
            self.screen([14.0, 428.0]),
            Vec2::new(self.length(126.0), self.length(36.0)),
        );
        let combo = if self.time > 5.65 { 0 } else { hits };
        if !self.draw_number(
            "combo",
            2,
            &combo.to_string(),
            combo_rect,
            Color32::from_white_alpha((scene * 245.0) as u8),
            NumberAlign::Left,
            0.0,
        ) {
            self.painter.text(
                combo_rect.left_center(),
                Align2::LEFT_CENTER,
                format!("{combo}x"),
                theme::mono_font(self.length(28.0).max(12.0)),
                Color32::from_white_alpha((scene * 245.0) as u8),
            );
        } else {
            self.draw_asset(
                "score-x",
                combo_rect.left_center() + Vec2::new(self.length(34.0), 0.0),
                18.0,
                Color32::from_white_alpha((scene * 245.0) as u8),
                0.0,
            );
        }
        let accuracy_rect = Rect::from_min_size(
            self.screen([534.0, 48.0]),
            Vec2::new(self.length(92.0), self.length(19.0)),
        );
        if !self.draw_number(
            "score",
            3,
            "100",
            accuracy_rect,
            Color32::from_white_alpha((scene * 200.0) as u8),
            NumberAlign::Right,
            0.0,
        ) {
            self.painter.text(
                accuracy_rect.right_center(),
                Align2::RIGHT_CENTER,
                "100%",
                theme::mono_font(self.length(14.0).max(10.0)),
                Color32::from_white_alpha((scene * 200.0) as u8),
            );
        }
        self.draw_asset(
            "inputoverlay-key",
            self.screen([600.0, 444.0]),
            24.0,
            Color32::from_white_alpha((scene * 180.0) as u8),
            0.0,
        );
    }

    fn cursor(&mut self) {
        let position = if self.time < 2.8 {
            let segment = (self.time / 0.7).floor() as usize;
            let local = (self.time % 0.7) / 0.7;
            let points = [
                [74.0, 70.0],
                [190.0, 58.0],
                [272.0, 116.0],
                [414.0, 66.0],
                [450.0, 156.0],
            ];
            let a = points[segment.min(points.len() - 1)];
            let b = points[(segment + 1).min(points.len() - 1)];
            [a[0] + (b[0] - a[0]) * local, a[1] + (b[1] - a[1]) * local]
        } else {
            cubic_point(SLIDER_PATH, ((self.time - 3.0) / 2.65).clamp(0.0, 1.0))
        };
        let centre = self.playfield(position);
        if self.decorative_effects {
            self.draw_asset(
                "cursortrail",
                centre - Vec2::new(self.length(9.0), self.length(7.0)),
                24.0,
                Color32::from_white_alpha(80),
                0.0,
            );
        }
        if !self.draw_asset("cursor", centre, 28.0, Color32::WHITE, 0.0) {
            self.painter
                .circle_filled(centre, self.length(5.0), Color32::WHITE);
            self.painter.circle_stroke(
                centre,
                self.length(8.0),
                Stroke::new(self.length(1.4), Color32::from_black_alpha(180)),
            );
        }
    }

    fn replay_cursor(
        &mut self,
        position: [f32; 2],
        pressed: bool,
        trail: &[osu_skin_builder::core::preview_engine::CursorSample],
    ) {
        let cursor_expand = self
            .project
            .selected_source(registry::INI_GENERAL)
            .and_then(|source| source.ini.as_ref())
            .and_then(|ini| ini.cursor_expand)
            .unwrap_or(true);
        let expand = if pressed && cursor_expand { 1.25 } else { 1.0 };
        let cursor_scale = 32.0 * 0.625 * expand;
        let trail_len = trail.len().max(1);
        for (index, sample) in trail.iter().rev().enumerate() {
            let t = (index + 1) as f32 / trail_len as f32;
            let pos = self.playfield(sample.position);
            let alpha = (t * 0.65 * 255.0) as u8;
            if !self.draw_asset(
                "cursortrail",
                pos,
                28.0 * 0.625 * (0.65 + 0.35 * t),
                Color32::from_white_alpha(alpha),
                0.0,
            ) {
                self.painter.circle_filled(
                    pos,
                    self.length(3.5 * t),
                    Color32::from_white_alpha((t * 0.45 * 255.0) as u8),
                );
            }
        }
        let centre = self.playfield(position);
        if pressed {
            self.draw_asset(
                "cursormiddle",
                centre,
                24.0 * 0.625 * expand,
                Color32::from_white_alpha(200),
                0.0,
            );
        }
        if !self.draw_asset("cursor", centre, cursor_scale, Color32::WHITE, 0.0) {
            self.painter
                .circle_filled(centre, self.length(5.0 * expand), Color32::WHITE);
            self.painter.circle_stroke(
                centre,
                self.length(8.0 * expand),
                Stroke::new(self.length(1.4), Color32::from_black_alpha(180)),
            );
        }
    }

    fn spinner(&mut self) {
        self.draw_image("spinner-background", self.rect, Color32::WHITE, false);
        let centre = self.rect.center();
        let size = self.rect.height().min(self.rect.width()) * 0.65;
        self.draw_image_centred(
            "spinner-approachcircle",
            centre,
            Vec2::splat(size * 1.2),
            Color32::WHITE,
        );
        self.draw_image_centred("spinner-circle", centre, Vec2::splat(size), Color32::WHITE);
        self.draw_animated(
            "spinner-spin",
            centre,
            size * 0.35 / self.transform.scale,
            Color32::WHITE,
        );
        self.draw_image(
            "spinner-metre",
            Rect::from_min_size(
                self.rect.left_bottom() + Vec2::new(20.0, -58.0),
                Vec2::new(self.rect.width() - 40.0, 24.0),
            ),
            Color32::WHITE,
            true,
        );
        self.draw_image_centred("spinner-osu", centre, Vec2::splat(58.0), Color32::WHITE);
        self.draw_image_centred(
            "spinner-rpm",
            self.rect.center_bottom() - Vec2::new(0.0, 30.0),
            Vec2::new(110.0, 28.0),
            Color32::WHITE,
        );
        self.empty_hint(&[Category::Spinner]);
    }

    fn song_select(&mut self) {
        self.draw_image(
            "menu-background",
            self.rect,
            Color32::from_white_alpha(130),
            true,
        );
        for row in 0..3 {
            let panel = Rect::from_min_size(
                self.rect.min
                    + Vec2::new(
                        self.rect.width() * (0.10 + row as f32 * 0.018),
                        24.0 + row as f32 * 64.0,
                    ),
                Vec2::new(self.rect.width() * 0.80, 54.0),
            );
            self.draw_image("song-panel", panel, Color32::WHITE, true);
            for star in 0..4 {
                self.draw_image_centred(
                    "star",
                    panel.left_bottom() + Vec2::new(18.0 + star as f32 * 16.0, -10.0),
                    Vec2::splat(12.0),
                    Color32::WHITE,
                );
            }
        }
        let labels = [
            "selection-mode",
            "selection-mods",
            "selection-random",
            "selection-options",
        ];
        let width = (self.rect.width() - 32.0) / labels.len() as f32;
        for (index, id) in labels.into_iter().enumerate() {
            let button = Rect::from_min_size(
                self.rect.left_bottom() + Vec2::new(16.0 + width * index as f32, -64.0),
                Vec2::new(width - 6.0, 44.0),
            );
            self.draw_image(id, button, Color32::WHITE, true);
        }
        self.empty_hint(&[Category::SongSelect, Category::Menu]);
    }

    fn results(&mut self) {
        let panel = Rect::from_center_size(
            self.rect.center(),
            Vec2::new(self.rect.width() * 0.86, self.rect.height() * 0.76),
        );
        self.draw_image("ranking-panel", panel, Color32::WHITE, true);
        self.draw_image(
            "ranking-title",
            Rect::from_min_size(
                panel.min + Vec2::new(24.0, 16.0),
                Vec2::new(panel.width() * 0.45, 36.0),
            ),
            Color32::WHITE,
            true,
        );
        self.draw_image(
            "ranking-graph",
            Rect::from_min_size(
                panel.min + Vec2::new(24.0, 70.0),
                Vec2::new(panel.width() * 0.50, panel.height() * 0.42),
            ),
            Color32::WHITE,
            true,
        );
        self.draw_image("ranking-perfect", panel, Color32::WHITE, true);
        for (offset, grade) in [
            (0.0, "ranking-X"),
            (58.0, "ranking-S"),
            (116.0, "ranking-A"),
        ] {
            self.draw_image_centred(
                grade,
                panel.right_top() + Vec2::new(-58.0, 58.0 + offset),
                Vec2::splat(64.0),
                Color32::WHITE,
            );
        }
        self.empty_hint(&[Category::Results]);
    }

    fn pause_fail(&mut self) {
        self.draw_image(
            "fail-background",
            self.rect,
            Color32::from_white_alpha(150),
            true,
        );
        self.draw_image("pause-overlay", self.rect, Color32::WHITE, true);
        self.draw_image("fail-overlay", self.rect, Color32::WHITE, true);
        for (index, id) in ["pause-continue", "pause-retry", "pause-back", "pause-quit"]
            .into_iter()
            .enumerate()
        {
            let button = Rect::from_center_size(
                self.rect.center() + Vec2::new(0.0, (index as f32 - 1.5) * 54.0),
                Vec2::new(self.rect.width() * 0.48, 44.0),
            );
            self.draw_image(id, button, Color32::WHITE, true);
        }
        self.empty_hint(&[Category::PauseFail]);
    }

    fn mods(&mut self) {
        let selected: Vec<_> = registry::elements_in(Category::Mods)
            .filter(|element| self.project.selected_source(element.id).is_some())
            .collect();
        let columns = 8;
        let cell = ((self.rect.width() - 40.0) / columns as f32).min(66.0);
        for (index, element) in selected.iter().enumerate() {
            let centre = self.rect.left_top()
                + Vec2::new(
                    28.0 + (index % columns) as f32 * cell,
                    36.0 + (index / columns) as f32 * cell,
                );
            self.draw_image_centred(element.id, centre, Vec2::splat(cell - 12.0), Color32::WHITE);
        }
        self.empty_hint(&[Category::Mods]);
    }

    fn element_available(&self, id: &str) -> bool {
        self.project.selected_source(id).is_some_and(|source| {
            registry::element_by_id(id)
                .is_some_and(|element| registry::resolve(source, element).available)
        })
    }

    fn has_selection(&self, categories: &[Category]) -> bool {
        categories.iter().any(|category| {
            registry::elements_in(*category).any(|element| {
                self.project
                    .selected_source(element.id)
                    .is_some_and(|source| registry::resolve(source, element).available)
            })
        })
    }

    fn empty_hint(&self, categories: &[Category]) {
        if !self.has_selection(categories) {
            self.scene_message("Выберите элементы для этого предпросмотра");
        }
    }

    fn combo_colours(&self) -> Vec<[u8; 3]> {
        self.project
            .selected_source(registry::INI_COLOURS)
            .or_else(|| self.project.selected_source(registry::INI_GENERAL))
            .and_then(|source| source.ini.as_ref())
            .map(|ini| ini.combo_colours.clone())
            .unwrap_or_default()
    }

    fn draw_image_centred(&mut self, id: &str, centre: Pos2, size: Vec2, tint: Color32) -> bool {
        self.draw_image(id, Rect::from_center_size(centre, size), tint, true)
    }

    fn draw_asset(
        &mut self,
        id: &str,
        centre: Pos2,
        logical_size: f32,
        tint: Color32,
        rotation: f32,
    ) -> bool {
        let Some(key) = self.asset(id) else {
            return false;
        };
        let ready = matches!(
            self.textures.state(self.context, &key),
            TextureSnapshot::Ready(_)
        );
        let mix = self.motion.texture(
            self.context,
            Id::new(("gameplay_sprite", id)),
            Some(&key),
            ready,
        );
        self.paint_mix(
            &mix,
            centre,
            logical_size,
            reference_canvas(id),
            tint,
            rotation,
        )
    }

    fn paint_mix(
        &mut self,
        mix: &TextureMix,
        centre: Pos2,
        logical_size: f32,
        reference: f32,
        tint: Color32,
        rotation: f32,
    ) -> bool {
        let mut drawn = false;
        if let Some(previous) = &mix.previous {
            drawn |= self.paint_file(
                previous,
                centre,
                logical_size,
                reference,
                with_alpha(tint, 1.0 - mix.progress),
                rotation,
            );
        }
        if let Some(current) = &mix.current {
            drawn |= self.paint_file(
                current,
                centre,
                logical_size,
                reference,
                with_alpha(tint, mix.progress),
                rotation,
            );
        }
        drawn
    }

    fn paint_file(
        &mut self,
        key: &AssetKey,
        centre: Pos2,
        logical_size: f32,
        reference: f32,
        tint: Color32,
        rotation: f32,
    ) -> bool {
        let Some(texture) = self.textures.get(self.context, key) else {
            return false;
        };
        let density = if key.is_hd() { 2.0 } else { 1.0 };
        let logical_pixels = texture.size_vec2() / density;
        let scale = self.length(logical_size) / reference;
        let rect = Rect::from_center_size(centre, logical_pixels * scale);
        paint_texture(&self.painter, &texture, rect, tint, rotation);
        true
    }

    fn asset(&self, id: &str) -> Option<AssetKey> {
        let source = self.project.selected_source(id)?;
        let element = registry::element_by_id(id)?;
        let file = registry::first_image(source, element)?;
        Some(AssetKey::full(
            source.id,
            source.generation,
            source.file_path(file),
            file.is_hd,
        ))
    }

    fn draw_animated(&mut self, id: &str, centre: Pos2, logical_size: f32, tint: Color32) -> bool {
        self.draw_animated_rotated(id, centre, logical_size, tint, 0.0)
    }

    fn draw_animated_rotated(
        &mut self,
        id: &str,
        centre: Pos2,
        logical_size: f32,
        tint: Color32,
        rotation: f32,
    ) -> bool {
        let Some(source) = self.project.selected_source(id) else {
            return false;
        };
        let Some(element) = registry::element_by_id(id) else {
            return false;
        };
        let files = registry::preferred_files(source, element);
        let Some(anchor) = files.first() else {
            return false;
        };
        let frame = if self.playing && files.len() > 1 {
            (self.time * 12.0) as usize % files.len()
        } else {
            0
        };
        let file = files[frame];
        let key = |file| {
            AssetKey::full(
                source.id,
                source.generation,
                source.file_path(file),
                file.is_hd,
            )
        };
        let anchor_key = key(anchor);
        let current = key(file);
        let ready = matches!(
            self.textures.state(self.context, &anchor_key),
            TextureSnapshot::Ready(_)
        );
        let mix = self.motion.texture(
            self.context,
            Id::new(("gameplay_sprite", id)),
            Some(&anchor_key),
            ready,
        );
        if frame == 0 {
            self.paint_mix(
                &mix,
                centre,
                logical_size,
                reference_canvas(id),
                tint,
                rotation,
            )
        } else if let Some(previous) = &mix.previous {
            let previous_drawn = self.paint_file(
                previous,
                centre,
                logical_size,
                reference_canvas(id),
                with_alpha(tint, 1.0 - mix.progress),
                rotation,
            );
            let current_drawn = self.paint_file(
                &current,
                centre,
                logical_size,
                reference_canvas(id),
                with_alpha(tint, mix.progress),
                rotation,
            );
            previous_drawn || current_drawn
        } else {
            self.paint_file(
                &current,
                centre,
                logical_size,
                reference_canvas(id),
                tint,
                rotation,
            )
        }
    }

    fn draw_image(&mut self, id: &str, rect: Rect, tint: Color32, preserve_aspect: bool) -> bool {
        let key = self.project.selected_source(id).and_then(|source| {
            let element = registry::element_by_id(id)?;
            let file = registry::first_image(source, element)?;
            Some(AssetKey::full(
                source.id,
                source.generation,
                source.file_path(file),
                file.is_hd,
            ))
        });
        let Some(key) = key else {
            return false;
        };
        let ready = matches!(
            self.textures.state(self.context, &key),
            TextureSnapshot::Ready(_)
        );
        let mix = self.motion.texture(
            self.context,
            Id::new(("preview_image", id)),
            Some(&key),
            ready,
        );
        mix.paint(
            self.context,
            self.textures,
            &self.painter,
            rect,
            tint,
            preserve_aspect,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_number(
        &mut self,
        id: &str,
        slot: u64,
        value: &str,
        rect: Rect,
        tint: Color32,
        align: NumberAlign,
        overlap: f32,
    ) -> bool {
        let Some(source) = self.project.selected_source(id) else {
            return false;
        };
        let characters: Vec<char> = value.chars().collect();
        let mut glyphs = Vec::new();
        for character in characters {
            let digit = character.to_digit(10);
            let path = digit
                .and_then(|digit| registry::digit_file(source, id, digit))
                .map(|file| {
                    AssetKey::full(
                        source.id,
                        source.generation,
                        source.file_path(file),
                        file.is_hd,
                    )
                });
            let density = if path.as_ref().is_some_and(AssetKey::is_hd) {
                2.0
            } else {
                1.0
            };
            let dimensions = path
                .as_ref()
                .and_then(|key| self.textures.dimensions(self.context, key));
            let (width, scale) = dimensions.map_or((rect.height() * 0.58, 1.0), |size| {
                let scale = rect.height() / (size.y / density).max(1.0);
                (size.x / density * scale, scale)
            });
            let advance = digit_advance(width, overlap * scale);
            glyphs.push((path, width, advance));
        }
        let total_width = glyphs.iter().map(|(_, _, advance)| *advance).sum::<f32>()
            - glyphs
                .last()
                .map_or(0.0, |(_, width, advance)| advance - width);
        let mut x = match align {
            NumberAlign::Left => rect.left(),
            NumberAlign::Center => rect.center().x - total_width * 0.5,
            NumberAlign::Right => rect.right() - total_width,
        };
        let mut any_drawn = false;
        for (index, (path, width, advance)) in glyphs.into_iter().enumerate() {
            if let Some(path) = path {
                let ready = matches!(
                    self.textures.state(self.context, &path),
                    TextureSnapshot::Ready(_)
                );
                let mix = self.motion.texture(
                    self.context,
                    Id::new(("preview_number", id, slot, index)),
                    Some(&path),
                    ready,
                );
                any_drawn |= mix.paint(
                    self.context,
                    self.textures,
                    &self.painter,
                    Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(width, rect.height())),
                    tint,
                    true,
                );
            } else {
                self.painter.text(
                    Pos2::new(x + width * 0.5, rect.center().y),
                    Align2::CENTER_CENTER,
                    value.chars().nth(index).unwrap_or('0').to_string(),
                    theme::mono_font(rect.height() * 0.95),
                    tint,
                );
                any_drawn = true;
            }
            x += advance;
        }
        any_drawn
    }
}

fn reference_canvas(id: &str) -> f32 {
    match id {
        "cursor" | "cursortrail" | "cursormiddle" => 32.0,
        "sliderscorepoint" => 16.0,
        "inputoverlay-key" => 48.0,
        "score-x" => 36.0,
        _ => 128.0,
    }
}

fn paint_texture(
    painter: &egui::Painter,
    texture: &egui::TextureHandle,
    rect: Rect,
    tint: Color32,
    rotation: f32,
) {
    if rotation.abs() < 0.001 {
        painter.image(texture.id(), rect, uv_rect(), tint);
        return;
    }
    let mut mesh = egui::Mesh::with_texture(texture.id());
    let sin = rotation.sin();
    let cos = rotation.cos();
    for (position, uv) in [
        (rect.left_top(), Pos2::new(0.0, 0.0)),
        (rect.right_top(), Pos2::new(1.0, 0.0)),
        (rect.right_bottom(), Pos2::new(1.0, 1.0)),
        (rect.left_bottom(), Pos2::new(0.0, 1.0)),
    ] {
        let offset = position - rect.center();
        let rotated = Vec2::new(
            offset.x * cos - offset.y * sin,
            offset.x * sin + offset.y * cos,
        );
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.center() + rotated,
            uv,
            color: tint,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(mesh);
}

fn paint_slider_ribbon(
    painter: &egui::Painter,
    points: &[Pos2],
    half_width: f32,
    edge_color: Color32,
    center_color: Color32,
) {
    if points.len() < 2 || half_width <= 0.5 {
        return;
    }
    let start_pt = points[0];
    let end_pt = points[points.len() - 1];
    if edge_color == center_color {
        for pt in [start_pt, end_pt] {
            painter.circle_filled(pt, half_width, edge_color);
        }
        painter.add(Shape::line(
            points.to_vec(),
            Stroke::new(half_width * 2.0, edge_color),
        ));
        return;
    }
    for pt in [start_pt, end_pt] {
        painter.circle_filled(pt, half_width, edge_color);
        painter.circle_filled(pt, half_width * 0.65, center_color);
    }
    let mut mesh = egui::Mesh::default();
    for index in 0..points.len() {
        let p = points[index];
        let dir = if index == 0 {
            points[1] - p
        } else if index + 1 == points.len() {
            p - points[index - 1]
        } else {
            points[index + 1] - points[index - 1]
        };
        let len = dir.length();
        let normal = if len > 1e-4 {
            Vec2::new(-dir.y / len, dir.x / len)
        } else {
            Vec2::new(0.0, 1.0)
        };
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p + normal * half_width,
            uv: Pos2::ZERO,
            color: edge_color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p,
            uv: Pos2::ZERO,
            color: center_color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p - normal * half_width,
            uv: Pos2::ZERO,
            color: edge_color,
        });
        if index > 0 {
            let prev = base - 3;
            mesh.indices.extend_from_slice(&[
                prev, prev + 1, base,
                prev + 1, base + 1, base,
                prev + 1, prev + 2, base + 1,
                prev + 2, base + 2, base + 1,
            ]);
        }
    }
    painter.add(mesh);
}

fn with_alpha(colour: Color32, alpha: f32) -> Color32 {
    colour.gamma_multiply(alpha.clamp(0.0, 1.0))
}

fn uv_rect() -> Rect {
    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

fn cover_rect(bounds: Rect, image_size: Vec2) -> Rect {
    if image_size.x <= 0.0 || image_size.y <= 0.0 {
        return bounds;
    }
    let scale = (bounds.width() / image_size.x).max(bounds.height() / image_size.y);
    Rect::from_center_size(bounds.center(), image_size * scale)
}

fn fit_rect(bounds: Rect, image_size: Vec2) -> Rect {
    if image_size.x <= 0.0 || image_size.y <= 0.0 {
        return bounds;
    }
    let scale = (bounds.width() / image_size.x).min(bounds.height() / image_size.y);
    Rect::from_center_size(bounds.center(), image_size * scale)
}

fn rgb(colour: [u8; 3]) -> Color32 {
    Color32::from_rgb(colour[0], colour[1], colour[2])
}
