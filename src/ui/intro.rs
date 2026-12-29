//! Стартовая заставка «osu! + кисть».
//!
//! Сцена целиком вычисляется из времени `t` (см. [`storyboard`]): фон сходится
//! за 0.18 с, затем акцентная точка вытягивается в дугу кольца, кисть едет по
//! дуге и линия заканчивается ровно у её кончика. С 0.55 до 1.02 с появляется
//! знак «osu!» с масштабом 0.88 → 1.0 и умеренным overshoot, с 0.74 с — подпись
//! «Skin Builder» со сдвигом 8 px. С 1.25 до 1.65 с сцена уходит ускоренным
//! zoom-ом, а workspace синхронно проявляется fade + scale 0.99 → 1.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};

use super::{
    motion::ease_out_cubic,
    theme,
    widgets::{self, ButtonStyle},
};

/// Начало дуги (верхняя правая часть кольца, правее разрыва).
pub(crate) const TRAIL_START_DEG: f32 = -34.0;
/// Дуга идёт по часовой стрелке и заканчивается в точке разрыва -56°.
pub(crate) const TRAIL_SWEEP_DEG: f32 = 338.0;
pub(crate) const TRAIL_END_DEG: f32 = TRAIL_START_DEG + TRAIL_SWEEP_DEG;

pub(crate) const POINT_START: f32 = 0.04;
pub(crate) const ARC_START: f32 = 0.18;
pub(crate) const ARC_END: f32 = 0.72;
pub(crate) const SIGN_START: f32 = 0.55;
pub(crate) const SIGN_END: f32 = 1.02;
pub(crate) const TITLE_START: f32 = 0.74;
pub(crate) const TITLE_DURATION: f32 = 0.24;
pub(crate) const TITLE_SHIFT: f32 = 8.0;
pub(crate) const HOLD_START: f32 = 1.02;
pub(crate) const HOLD_END: f32 = 1.25;
const _: () = assert!(HOLD_END - HOLD_START >= 0.22);
/// Уход сцены: 1.25 → 1.65 с.
pub(crate) const EXIT_DURATION: f32 = 0.40;
pub(crate) const SPLASH_END: f32 = HOLD_END + EXIT_DURATION;
/// Пропуск Escape/Enter/Space/кликом: fade 150–200 мс.
pub(crate) const SKIP_DURATION: f32 = 0.18;
/// Reduced motion: короткий статичный показ и crossfade 200–250 мс.
pub(crate) const REDUCED_HOLD_END: f32 = 0.30;
pub(crate) const REDUCED_CROSSFADE: f32 = 0.22;
pub(crate) const REDUCED_SKIP_DURATION: f32 = 0.20;

// Пропорции знака в единицах радиуса кольца. Те же пропорции использует
// генератор `assets/brand/generate_brand_assets.py`, поэтому SVG, PNG и
// программная отрисовка совпадают по геометрии.
pub(crate) const STROKE_RATIO: f32 = 0.204;
pub(crate) const GLYPH_SIZE_RATIO: f32 = 0.62;
pub(crate) const BRUSH_LEAVE_START: f32 = ARC_END;
pub(crate) const BRUSH_LEAVE_END: f32 = 0.92;
pub(crate) const BRUSH_LEAVE_DISTANCE: f32 = 0.95;

const SPLASH_BG: Color32 = Color32::from_rgb(10, 10, 14);
const FERRULE: Color32 = Color32::from_rgb(201, 205, 214);

#[derive(Debug, Clone, Copy)]
pub(crate) struct Storyboard {
    /// Схождение фоновых фигур к центру, 0..1 (0.00–0.18 с).
    pub bg: f32,
    pub bg_alpha: f32,
    /// Маленькая акцентная точка в начале дуги, 0..1.
    pub dot: f32,
    /// Пройденный дугой угол; конец дуги всегда совпадает с кончиком кисти.
    pub arc_sweep_deg: f32,
    pub tip_angle_deg: f32,
    pub arc_alpha: f32,
    pub brush_alpha: f32,
    /// Уход кисти по касательной после завершения дуги, 0..1.
    pub brush_leave: f32,
    pub glyph_alpha: f32,
    pub glyph_scale: f32,
    pub title_alpha: f32,
    pub title_shift: f32,
}

fn clamp01(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

fn ease_in_cubic(p: f32) -> f32 {
    let p = clamp01(p);
    p * p * p
}

/// Overshoot: 1.0 в конце, максимум ~1.12 при p ≈ 0.68.
fn ease_out_back(p: f32) -> f32 {
    let p = clamp01(p);
    const C1: f32 = 2.2;
    const C3: f32 = C1 + 1.0;
    1.0 + C3 * (p - 1.0).powi(3) + C1 * (p - 1.0).powi(2)
}

pub(crate) fn storyboard(time: f32, reduced: bool) -> Storyboard {
    if reduced {
        return Storyboard {
            bg: 1.0,
            bg_alpha: 1.0,
            dot: 0.0,
            arc_sweep_deg: TRAIL_SWEEP_DEG,
            tip_angle_deg: TRAIL_END_DEG,
            arc_alpha: 1.0,
            brush_alpha: 1.0,
            brush_leave: 0.0,
            glyph_alpha: 1.0,
            glyph_scale: 1.0,
            title_alpha: 1.0,
            title_shift: 0.0,
        };
    }
    let bg = ease_out_cubic(clamp01(time / 0.18));
    let bg_alpha = clamp01(time / 0.10);

    let dot_in = clamp01((time - POINT_START) / 0.10);
    let dot_out = clamp01((time - ARC_START) / 0.06);
    let dot = dot_in * (1.0 - dot_out);

    let arc_p = ease_out_cubic(clamp01((time - ARC_START) / (ARC_END - ARC_START)));
    let arc_sweep_deg = TRAIL_SWEEP_DEG * arc_p;
    let tip_angle_deg = TRAIL_START_DEG + arc_sweep_deg;
    let arc_alpha = if time >= ARC_START { 1.0 } else { dot_in };

    let brush_in = clamp01((time - ARC_START) / 0.06);
    let leave_p = clamp01((time - BRUSH_LEAVE_START) / (BRUSH_LEAVE_END - BRUSH_LEAVE_START));
    let brush_leave = ease_in_cubic(leave_p);
    let brush_alpha = brush_in * (1.0 - leave_p);

    let sign_p = clamp01((time - SIGN_START) / (SIGN_END - SIGN_START));
    let glyph_alpha = ease_out_cubic(sign_p);
    let glyph_scale = 0.88 + 0.12 * ease_out_back(sign_p);

    let title_p = ease_out_cubic(clamp01((time - TITLE_START) / TITLE_DURATION));
    let title_alpha = title_p;
    let title_shift = TITLE_SHIFT * (1.0 - title_p);

    Storyboard {
        bg,
        bg_alpha,
        dot,
        arc_sweep_deg,
        tip_angle_deg,
        arc_alpha,
        brush_alpha,
        brush_leave,
        glyph_alpha,
        glyph_scale,
        title_alpha,
        title_shift,
    }
}

/// Кончик кисти в полярных координатах кольца плюс её уход по касательной.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BrushPose {
    pub tip_angle_deg: f32,
    /// Радиус кончика в единицах радиуса кольца (1.0, пока кисть на дуге).
    #[cfg_attr(not(test), allow(dead_code))]
    pub tip_radius: f32,
    /// Направление ручки (касательная по часовой стрелке), градусы.
    #[cfg_attr(not(test), allow(dead_code))]
    pub axis_deg: f32,
    pub alpha: f32,
}

pub(crate) fn brush_pose(board: &Storyboard) -> BrushPose {
    let end = board.tip_angle_deg.to_radians();
    let axis = Vec2::new(-end.sin(), end.cos());
    let end_point = Vec2::new(end.cos(), end.sin());
    let tip = end_point + axis * board.brush_leave * BRUSH_LEAVE_DISTANCE;
    BrushPose {
        tip_angle_deg: board.tip_angle_deg,
        tip_radius: tip.length(),
        axis_deg: board.tip_angle_deg + 90.0,
        alpha: board.brush_alpha,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExitKind {
    /// Штатный уход 1.25–1.65 с: zoom сцены + синхронный fade workspace.
    Timeline,
    /// Escape/Enter/Space/клик: fade 180 мс.
    Skip,
    /// Reduced motion: crossfade 220 мс без scale/zoom.
    Reduced,
    /// Reduced motion + пропуск: fade 200 мс.
    ReducedSkip,
}

impl ExitKind {
    fn duration(self) -> f32 {
        match self {
            Self::Timeline => EXIT_DURATION,
            Self::Skip => SKIP_DURATION,
            Self::Reduced => REDUCED_CROSSFADE,
            Self::ReducedSkip => REDUCED_SKIP_DURATION,
        }
    }

    fn is_reduced(self) -> bool {
        matches!(self, Self::Reduced | Self::ReducedSkip)
    }

    fn zooms(self) -> bool {
        self == Self::Timeline
    }
}

#[derive(Debug)]
pub struct Intro {
    started: Instant,
    warmup_frames: u8,
    frozen_at: Option<f32>,
    exiting_at: Option<Instant>,
    exit_kind: Option<ExitKind>,
    done: bool,
    reduced_motion: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct IntroOutput {
    /// Заставка полностью завершилась; приложение удаляет её состояние.
    pub finished: bool,
}

impl Intro {
    pub fn new(reduced_motion: bool) -> Self {
        Self {
            started: Instant::now(),
            warmup_frames: 0,
            frozen_at: None,
            exiting_at: None,
            exit_kind: None,
            done: false,
            reduced_motion,
        }
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    pub fn blocks_input(&self) -> bool {
        !self.done
    }

    /// Время, прошедшее с первого стабильного кадра заставки.
    pub fn elapsed_secs(&self) -> f32 {
        self.elapsed()
    }

    /// Единый прогресс проявления workspace для всех панелей: синхронный fade
    /// без каскада по карточкам. `index` оставлен для совместимости вызовов.
    pub fn region_progress(&self, _index: usize) -> f32 {
        self.workspace_reveal().0
    }

    /// (opacity, scale) workspace во время выхода заставки.
    /// 1.25–1.65 с: fade + scale 0.99 → 1; reduced motion: только crossfade.
    pub(crate) fn workspace_reveal(&self) -> (f32, f32) {
        if self.done {
            return (1.0, 1.0);
        }
        let no_scale = if self.reduced_motion { 1.0 } else { 0.99 };
        let Some(started) = self.exiting_at else {
            return (0.0, no_scale);
        };
        let kind = self.exit_kind.unwrap_or(ExitKind::Timeline);
        let p = (started.elapsed().as_secs_f32() / kind.duration()).clamp(0.0, 1.0);
        let opacity = ease_out_cubic(p);
        let scale = if kind.is_reduced() {
            1.0
        } else {
            0.99 + 0.01 * opacity
        };
        (opacity, scale)
    }

    /// Масштаб слоя workspace для синхронного появления (0.99 → 1).
    pub(crate) fn workspace_scale(&self) -> f32 {
        self.workspace_reveal().1
    }

    pub fn show(
        &mut self,
        context: &egui::Context,
        ready: bool,
        init_error: Option<&str>,
    ) -> IntroOutput {
        if self.done {
            return IntroOutput { finished: true };
        }
        if self.warmup_frames < 2 {
            self.started = Instant::now();
            self.warmup_frames += 1;
        }
        let input = context.input(|input| {
            (
                input.key_pressed(egui::Key::Escape),
                input.key_pressed(egui::Key::Enter),
                input.key_pressed(egui::Key::Space),
                input.pointer.primary_pressed(),
            )
        });
        let can_leave = ready || init_error.is_some();
        if (input.0 || input.1 || input.2 || input.3)
            && self.exiting_at.is_none()
            && self.elapsed() > 0.05
        {
            self.frozen_at = Some(self.elapsed());
            if can_leave {
                self.begin_exit(if self.reduced_motion {
                    ExitKind::ReducedSkip
                } else {
                    ExitKind::Skip
                });
            }
        }

        let elapsed = self.frozen_at.unwrap_or_else(|| self.elapsed());
        let reduced = self.reduced_motion;
        let timeline_exit = if reduced { REDUCED_HOLD_END } else { HOLD_END };
        let timeline_holder = elapsed >= timeline_exit;
        if self.exiting_at.is_none() && can_leave && timeline_holder {
            let kind = if self.frozen_at.is_some() {
                if reduced {
                    ExitKind::ReducedSkip
                } else {
                    ExitKind::Skip
                }
            } else if reduced {
                ExitKind::Reduced
            } else {
                ExitKind::Timeline
            };
            self.begin_exit(kind);
        }

        let exit_p = self
            .exiting_at
            .zip(self.exit_kind)
            .map_or(0.0, |(started, kind)| {
                (started.elapsed().as_secs_f32() / kind.duration()).clamp(0.0, 1.0)
            });
        if exit_p >= 1.0 {
            self.done = true;
            return IntroOutput { finished: true };
        }
        let waiting_for_init = !can_leave;
        let waiting = waiting_for_init
            && (self.frozen_at.is_some()
                || elapsed >= SPLASH_END
                || reduced && elapsed >= REDUCED_HOLD_END);
        let spin = self.elapsed();
        let screen = context.screen_rect();
        egui::Area::new(egui::Id::new("startup_intro"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(context, |ui| {
                let response = ui.allocate_rect(screen, Sense::click());
                response.context_menu(|_| {});
                let painter = ui.painter_at(screen);
                draw_splash(
                    &painter,
                    screen,
                    elapsed,
                    reduced,
                    self.exit_kind,
                    exit_p,
                    waiting,
                    spin,
                );
            });
        context.request_repaint_after(Duration::from_millis(if waiting { 33 } else { 16 }));
        IntroOutput { finished: false }
    }

    fn begin_exit(&mut self, kind: ExitKind) {
        self.exiting_at = Some(Instant::now());
        self.exit_kind = Some(kind);
    }

    fn elapsed(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_splash(
    painter: &egui::Painter,
    screen: Rect,
    time: f32,
    reduced: bool,
    exit_kind: Option<ExitKind>,
    exit_p: f32,
    waiting: bool,
    spin: f32,
) {
    let centre = intro_centre(screen);
    let unit = (screen.width() / 1440.0)
        .min(screen.height() / 900.0)
        .clamp(0.8, 1.2);
    let exiting = exit_kind.is_some();
    let timed = exit_kind.is_some_and(ExitKind::zooms);

    let overlay_alpha = if exiting { 1.0 - exit_p } else { 1.0 };
    let content_alpha = if exiting {
        if timed {
            1.0 - clamp01(exit_p / 0.72)
        } else {
            1.0 - exit_p
        }
    } else {
        1.0
    };
    let zoom = if timed {
        1.0 + 0.22 * exit_p * exit_p
    } else {
        1.0
    };
    let board = storyboard(time, reduced);
    let r = 100.0 * unit * zoom;

    painter.rect_filled(screen, 0.0, with_alpha(SPLASH_BG, overlay_alpha));

    // 0.00–0.18 с: крупные низкоконтрастные фигуры сходятся к центру.
    let bg_alpha = board.bg_alpha * content_alpha;
    if bg_alpha > 0.002 {
        draw_background(painter, screen, centre, unit, board.bg, bg_alpha);
    }

    let sign_alpha = content_alpha;
    let ring = |colour: Color32, alpha: f32| with_alpha(colour, alpha * sign_alpha);
    let point_at = |angle_deg: f32, radius: f32| {
        let angle = angle_deg.to_radians();
        centre + Vec2::new(angle.cos(), angle.sin()) * radius
    };

    // Маленькая акцентная точка (0.04–0.18 с), затем её «вытягивает» дуга.
    if board.dot > 0.001 {
        painter.circle_filled(
            point_at(TRAIL_START_DEG, r),
            (STROKE_RATIO * 0.5 * 0.56 * r) * board.dot,
            ring(theme::ACCENT, board.dot * board.arc_alpha.min(1.0)),
        );
    }

    // 0.18–0.72 с: дуга кольца; её конец — ровно кончик кисти.
    if board.arc_sweep_deg > 0.01 {
        let width_scale = lerp(0.56, 1.0, clamp01((time - ARC_START) / 0.08));
        let stroke_width = STROKE_RATIO * r * width_scale;
        let colour = ring(theme::ACCENT, board.arc_alpha);
        let steps = ((board.arc_sweep_deg / 3.0).ceil() as usize).max(1);
        let points: Vec<Pos2> = (0..=steps)
            .map(|index| {
                let angle = TRAIL_START_DEG + board.arc_sweep_deg * index as f32 / steps as f32;
                point_at(angle, r)
            })
            .collect();
        painter.add(Shape::line(
            points,
            Stroke::new(stroke_width.max(1.0), colour),
        ));
        let cap = stroke_width * 0.5;
        painter.circle_filled(point_at(TRAIL_START_DEG, r), cap, colour);
        painter.circle_filled(point_at(board.tip_angle_deg, r), cap, colour);
    }

    // 0.55–1.02 с: внутренняя типографика знака 0.88 → 1.0 с умеренным overshoot.
    if board.glyph_alpha > 0.001 {
        painter.text(
            centre,
            Align2::CENTER_CENTER,
            "osu!",
            theme::display_font(GLYPH_SIZE_RATIO * r * board.glyph_scale),
            ring(theme::TEXT, board.glyph_alpha),
        );
    }

    // Кисть: едет кончиком по дуге, ручка — по касательной; после 0.72 с
    // уходит по касательной и растворяется, не заходя на текст.
    if board.brush_alpha > 0.001 {
        draw_brush(painter, centre, r, &board, sign_alpha);
    }

    // 0.74–0.98 с: «Skin Builder» появляется сдвигом на 8 px и alpha.
    if board.title_alpha > 0.001 {
        let title_y = centre.y + 1.10 * r + 40.0 * unit * zoom + board.title_shift;
        painter.text(
            Pos2::new(centre.x, title_y),
            Align2::CENTER_CENTER,
            "Skin Builder",
            theme::display_font(27.0 * unit * zoom),
            ring(theme::TEXT, board.title_alpha),
        );
    }

    if waiting {
        let y = centre.y + 1.10 * r + 40.0 * unit * zoom + 48.0 * unit;
        painter.text(
            Pos2::new(centre.x, y),
            Align2::CENTER_CENTER,
            "Подготовка рабочего пространства…",
            theme::body_font(13.0 * unit),
            with_alpha(theme::TEXT_SECONDARY, 0.92),
        );
        let spinner_centre = Pos2::new(centre.x, y + 26.0 * unit);
        if reduced {
            painter.circle_stroke(
                spinner_centre,
                7.0 * unit,
                Stroke::new(1.5_f32, with_alpha(theme::TEXT_SECONDARY, 0.8)),
            );
        } else {
            let start = spin * 4.2;
            let points: Vec<Pos2> = (0..=18)
                .map(|index| {
                    let angle = start + index as f32 / 18.0 * std::f32::consts::PI * 1.45;
                    spinner_centre + Vec2::new(angle.cos(), angle.sin()) * 7.0 * unit
                })
                .collect();
            painter.add(Shape::line(
                points,
                Stroke::new(1.6_f32, with_alpha(theme::ACCENT, 0.95)),
            ));
        }
    }
}

fn draw_background(
    painter: &egui::Painter,
    screen: Rect,
    centre: Pos2,
    unit: f32,
    converge: f32,
    alpha: f32,
) {
    let lerp = |from: f32, to: f32, t: f32| from + (to - from) * t;
    let reach = |from: f32, to: f32| lerp(from, to, converge);
    let ring_colour = with_alpha(theme::SURFACE_RAISED, alpha * 0.62);
    let line_colour = with_alpha(theme::SURFACE_RAISED, alpha * 0.5);
    let accent_colour = with_alpha(theme::VIOLET, alpha * 0.22);

    // Большое кольцо: сжимается и доворачивается к финальной позиции.
    let ring_radius = 468.0 * unit * reach(1.26, 1.0);
    let ring_rotation = lerp(-34.0_f32, 0.0, converge).to_radians();
    let ring: Vec<Pos2> = (0..=72)
        .map(|index| {
            let angle =
                ring_rotation + index as f32 / 72.0 * std::f32::consts::TAU * (285.0 / 360.0);
            centre + Vec2::new(angle.cos(), angle.sin()) * ring_radius
        })
        .collect();
    painter.add(Shape::line(ring, Stroke::new(1.6_f32, ring_colour)));

    // Второй контур — ромб с разворотом, тоже сходится к центру.
    let diamond_radius = 352.0 * unit * reach(1.38, 1.0);
    let diamond_rotation = lerp(26.0_f32, 8.0, converge).to_radians();
    let diamond: Vec<Pos2> = (0..=4)
        .map(|index| {
            let angle = diamond_rotation
                + index as f32 / 4.0 * std::f32::consts::TAU
                + std::f32::consts::FRAC_PI_2;
            centre + Vec2::new(angle.cos(), angle.sin()) * diamond_radius
        })
        .collect();
    painter.add(Shape::line(diamond, Stroke::new(1.4_f32, line_colour)));

    // Две боковые акцентные линии едут к центру слева и справа.
    let span = screen.height() * 0.16;
    let side_x = 560.0 * unit * reach(1.42, 1.0);
    for direction in [-1.0_f32, 1.0] {
        let x = centre.x + direction * side_x;
        painter.line_segment(
            [
                Pos2::new(x, centre.y - span * 0.5),
                Pos2::new(x, centre.y + span * 0.5),
            ],
            Stroke::new(1.6_f32, accent_colour),
        );
    }
}

fn draw_brush(painter: &egui::Painter, centre: Pos2, r: f32, board: &Storyboard, alpha: f32) {
    let pose = brush_pose(board);
    let end = pose.tip_angle_deg.to_radians();
    let tangent = Vec2::new(-end.sin(), end.cos());
    let end_point = centre + Vec2::new(end.cos(), end.sin()) * r;
    let tip = end_point + tangent * board.brush_leave * BRUSH_LEAVE_DISTANCE * r;
    let axis = tangent;
    let normal = Vec2::new(-axis.y, axis.x);
    let at = |x: f32, y: f32| tip + axis * (x * r) + normal * (y * r);
    let brush_alpha = pose.alpha * alpha;
    let fill = |colour: Color32, extra: f32| with_alpha(colour, extra * brush_alpha);

    // Тёмная подложка отделяет кисть от кольца и фона.
    let backing = vec![
        at(0.110, -0.066),
        at(0.238, -0.066),
        at(0.238, 0.066),
        at(0.110, 0.066),
    ];
    painter.add(Shape::convex_polygon(
        backing,
        fill(SPLASH_BG, 0.92),
        Stroke::NONE,
    ));

    // Щетина/плоский кончик — акцентный, сужается к кончику на кольце.
    let bristles = vec![
        at(-0.006, 0.0),
        at(0.024, -0.045),
        at(0.128, -0.058),
        at(0.128, 0.058),
        at(0.024, 0.045),
    ];
    painter.add(Shape::convex_polygon(
        bristles,
        fill(theme::ACCENT, 1.0),
        Stroke::NONE,
    ));

    // Металлическая обойма.
    let ferrule = vec![
        at(0.122, -0.056),
        at(0.232, -0.056),
        at(0.232, 0.056),
        at(0.122, 0.056),
    ];
    painter.add(Shape::convex_polygon(
        ferrule,
        fill(FERRULE, 1.0),
        Stroke::NONE,
    ));

    // Ручка со скруглённым торцом.
    let mut handle = vec![at(0.232, -0.050), at(0.598, -0.050)];
    for step in 1..=8 {
        let angle = (-90.0 + step as f32 * 22.5).to_radians();
        handle.push(at(0.598 + 0.050 * angle.cos(), 0.050 * angle.sin()));
    }
    handle.push(at(0.232, 0.050));
    painter.add(Shape::convex_polygon(
        handle,
        fill(theme::TEXT, 1.0),
        Stroke::NONE,
    ));
}

fn intro_centre(screen: Rect) -> Pos2 {
    Pos2::new(screen.center().x, screen.top() + screen.height() * 0.43)
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

fn with_alpha(colour: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        colour.r(),
        colour.g(),
        colour.b(),
        (colour.a() as f32 * alpha.clamp(0.0, 1.0)) as u8,
    )
}

/// Скрытое окно ошибки инициализации: показывается после заставки, если
/// настройки не удалось загрузить. Ошибка не скрывается за заставкой.
pub fn init_error_screen(context: &egui::Context, error: &str, retry: &mut bool) {
    let mut retry_clicked = false;
    egui::Window::new("Ошибка инициализации")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(
            egui::Frame::new()
                .fill(theme::SURFACE_SECONDARY)
                .corner_radius(10)
                .inner_margin(20.0),
        )
        .show(context, |ui| {
            ui.set_width(390.0);
            ui.label(
                RichText::new("Не удалось загрузить настройки приложения")
                    .font(theme::display_font(15.0))
                    .color(theme::TEXT),
            );
            ui.add_space(8.0);
            ui.label(RichText::new(error).color(theme::ERROR));
            ui.add_space(12.0);
            let mut motion = super::motion::Motion::default();
            if widgets::button(
                ui,
                &mut motion,
                egui::Id::new("retry_initialization_screen"),
                None,
                "Повторить",
                ButtonStyle::Secondary,
                true,
                Vec2::new(120.0, 34.0),
            )
            .clicked()
            {
                retry_clicked = true;
            }
        });
    *retry = retry_clicked;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storyboard_follows_the_spec_timeline() {
        // 0.00–0.18 с: сходятся фоновые фигуры, появляется точка.
        let early = storyboard(0.05, false);
        assert!(early.bg > 0.0 && early.bg < 1.0);
        assert_eq!(early.arc_sweep_deg, 0.0, "дуга ещё не должна начинаться");
        assert!(early.arc_alpha > 0.0, "акцентная точка уже видна");
        let bg_end = storyboard(0.18, false);
        assert!((bg_end.bg - 1.0).abs() < 1e-4);

        // 0.18–0.72 с: дуга рисуется, кисть движется.
        let quarter = storyboard(0.30, false);
        assert!(quarter.arc_sweep_deg > 0.0 && quarter.arc_sweep_deg < TRAIL_SWEEP_DEG);
        assert!(quarter.brush_alpha > 0.99);
        let arc_done = storyboard(ARC_END, false);
        assert!((arc_done.arc_sweep_deg - TRAIL_SWEEP_DEG).abs() < 0.05);
        assert!((arc_done.tip_angle_deg - TRAIL_END_DEG).abs() < 0.05);
        // Кисть завершает дугу и уходит только после ARC_END.
        assert_eq!(arc_done.brush_leave, 0.0);
        let leaving = storyboard(0.82, false);
        assert!(leaving.brush_leave > 0.0 && leaving.brush_leave < 1.0);
        assert!(leaving.brush_alpha < 1.0);
        assert!(storyboard(0.95, false).brush_alpha < 0.01);

        // 0.55–1.02 с: знак 0.88 → 1.0 с overshoot; подпись со сдвигом 8 px.
        let sign_start = storyboard(SIGN_START, false);
        assert!((sign_start.glyph_scale - 0.88).abs() < 1e-4);
        assert!(sign_start.glyph_alpha < 1e-4);
        let overshoot = (0..=100)
            .map(|i| {
                storyboard(
                    SIGN_START + (SIGN_END - SIGN_START) * i as f32 / 100.0,
                    false,
                )
            })
            .map(|board| board.glyph_scale)
            .fold(0.0_f32, f32::max);
        assert!(overshoot > 1.0 && overshoot < 1.06, "overshoot={overshoot}");
        let sign_end = storyboard(SIGN_END, false);
        assert!((sign_end.glyph_scale - 1.0).abs() < 1e-4);
        assert!((sign_end.glyph_alpha - 1.0).abs() < 1e-4);
        let title_start = storyboard(TITLE_START, false);
        assert!((title_start.title_shift - TITLE_SHIFT).abs() < 1e-4);
        assert!(title_start.title_alpha < 1e-4);
        let title_end = storyboard(TITLE_START + TITLE_DURATION, false);
        assert!(title_end.title_shift.abs() < 1e-4);
        assert!((title_end.title_alpha - 1.0).abs() < 1e-4);
    }

    #[test]
    fn trail_always_ends_at_the_brush_tip() {
        for step in 0..=72 {
            let time = ARC_START + (ARC_END - ARC_START) * step as f32 / 72.0;
            let board = storyboard(time, false);
            let pose = brush_pose(&board);
            assert!(
                (board.arc_sweep_deg - (pose.tip_angle_deg - TRAIL_START_DEG)).abs() < 1e-3,
                "t={time}: линия не совпадает с кончиком кисти"
            );
            if step < 72 {
                assert!(
                    (pose.tip_radius - 1.0).abs() < 1e-4,
                    "t={time}: кончик кисти должен лежать на дуге"
                );
            }
            // Ручка всегда по касательной к дуге в точке кончика.
            let tangent = pose.tip_angle_deg + 90.0;
            assert!((pose.axis_deg - tangent).abs() < 1e-3);
        }
        // После завершения дуги кисть уходит по касательной от кольца.
        let leaving = storyboard(0.85, false);
        let pose = brush_pose(&leaving);
        assert!(pose.tip_radius > 1.0, "кисть должна покинуть кольцо");
        assert!((pose.tip_angle_deg - TRAIL_END_DEG).abs() < 1e-3);
    }

    #[test]
    fn hold_is_static_and_exit_ends_at_1_65() {
        let hold_a = storyboard(1.05, false);
        let hold_b = storyboard(HOLD_END, false);
        assert_eq!(hold_a.arc_sweep_deg, hold_b.arc_sweep_deg);
        assert_eq!(hold_a.glyph_scale, 1.0);
        assert_eq!(hold_b.glyph_scale, 1.0);
        assert_eq!(hold_a.glyph_alpha, 1.0);
        assert_eq!(hold_b.title_alpha, 1.0);
        assert_eq!(hold_a.title_shift, 0.0);
        assert_eq!(hold_a.brush_alpha, 0.0, "после ухода кисть не видна");
        assert_eq!(hold_b.brush_alpha, 0.0);
        const { assert!(HOLD_END - HOLD_START >= 0.22) };
        assert!((SPLASH_END - 1.65).abs() < 1e-4, "SPLASH_END={SPLASH_END}");
        assert!((HOLD_END - 1.25).abs() < 1e-4);
        assert!((EXIT_DURATION - 0.40).abs() < 1e-4);
    }

    #[test]
    fn skip_and_reduced_motion_durations() {
        assert!((0.15..=0.20).contains(&SKIP_DURATION));
        assert!((0.15..=0.20).contains(&REDUCED_SKIP_DURATION));
        assert!((0.20..=0.25).contains(&REDUCED_CROSSFADE));
        let reduced = storyboard(0.0, true);
        let reduced_later = storyboard(1.0, true);
        assert_eq!(reduced.arc_sweep_deg, TRAIL_SWEEP_DEG, "без движения дуги");
        assert_eq!(reduced.brush_leave, 0.0, "кисть не уезжает");
        assert_eq!(reduced.glyph_scale, 1.0);
        assert_eq!(reduced.title_shift, 0.0);
        assert_eq!(reduced.glyph_alpha, reduced_later.glyph_alpha);
        assert_eq!(reduced.title_alpha, 1.0);
    }

    #[test]
    fn workspace_reveal_is_one_synchronous_fade_and_scale() {
        let mut intro = Intro::new(false);
        // Пока заставка идёт, workspace скрыт.
        assert_eq!(intro.region_progress(0), 0.0);
        assert_eq!(intro.region_progress(3), 0.0);
        assert!((intro.workspace_scale() - 0.99).abs() < 1e-4);

        intro.exiting_at = Some(Instant::now() - Duration::from_millis(200));
        intro.exit_kind = Some(ExitKind::Timeline);
        let progress: Vec<f32> = (0..4).map(|index| intro.region_progress(index)).collect();
        assert!(progress.iter().all(|value| *value > 0.5 && *value < 1.0));
        assert!(
            progress
                .windows(2)
                .all(|pair| (pair[0] - pair[1]).abs() < 1e-3),
            "все области workspace должны проявляться синхронно: {progress:?}"
        );
        let scale = intro.workspace_scale();
        assert!(scale > 0.99 && scale < 1.0, "scale={scale}");

        // Reduced motion: только crossfade, без scale.
        let mut reduced = Intro::new(true);
        reduced.exiting_at = Some(Instant::now() - Duration::from_millis(100));
        reduced.exit_kind = Some(ExitKind::Reduced);
        assert_eq!(reduced.workspace_scale(), 1.0);
        let p = reduced.region_progress(0);
        assert!(p > 0.0 && p < 1.0, "crossfade должен идти: {p}");

        // После завершения — полностью видимый workspace.
        intro.done = true;
        assert_eq!(intro.region_progress(0), 1.0);
        assert_eq!(intro.workspace_scale(), 1.0);
    }

    #[test]
    fn reduced_motion_intro_uses_crossfade_after_short_hold() {
        let mut intro = Intro::new(true);
        let ctx = egui::Context::default();
        crate::ui::install_fonts(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            intro.show(ctx, true, None);
        });
        assert!(intro.exiting_at.is_none() || intro.exit_kind == Some(ExitKind::Reduced));
    }
}
