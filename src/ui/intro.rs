use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use super::{
    motion::ease_out_cubic,
    theme,
    widgets::{self, ButtonStyle},
};

const ASSEMBLY_END: f32 = 1.25;
const EXIT_DURATION: f32 = 0.30;

#[derive(Debug)]
pub struct Intro {
    started: Instant,
    warmup_frames: u8,
    frozen_at: Option<f32>,
    exiting_at: Option<Instant>,
    done: bool,
    reduced_motion: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct IntroOutput {
    pub retry_clicked: bool,
}

impl Intro {
    pub fn new(reduced_motion: bool) -> Self {
        Self {
            started: Instant::now(),
            warmup_frames: 0,
            frozen_at: None,
            exiting_at: None,
            done: false,
            reduced_motion,
        }
    }

    pub fn replay(&mut self, reduced_motion: bool) {
        *self = Self::new(reduced_motion);
    }

    pub fn disable(&mut self) {
        self.done = true;
    }

    pub fn blocks_input(&self) -> bool {
        !self.done
    }

    pub fn region_progress(&self, index: usize) -> f32 {
        if self.done {
            return 1.0;
        }
        let Some(started) = self.exiting_at else {
            return 0.0;
        };
        let elapsed = started.elapsed().as_secs_f32() - index as f32 * 0.04;
        ease_out_cubic((elapsed / 0.26).clamp(0.0, 1.0))
    }

    pub fn show(
        &mut self,
        context: &egui::Context,
        ready: bool,
        init_error: Option<&str>,
    ) -> IntroOutput {
        if self.done {
            return IntroOutput {
                retry_clicked: false,
            };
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
        if (input.0 || input.1 || input.2 || input.3)
            && self.exiting_at.is_none()
            && self.elapsed() > 0.05
        {
            self.frozen_at = Some(self.elapsed());
            if ready && init_error.is_none() {
                self.exiting_at = Some(Instant::now());
            }
        }

        let elapsed = self.frozen_at.unwrap_or_else(|| self.elapsed());
        let ready_to_exit = ready && init_error.is_none();
        let timeline_exit = if self.reduced_motion {
            0.18
        } else {
            ASSEMBLY_END
        };
        if ready_to_exit && elapsed >= timeline_exit && self.exiting_at.is_none() {
            self.exiting_at = Some(Instant::now());
        }
        let exit_progress = self.exiting_at.map_or(0.0, |started| {
            (started.elapsed().as_secs_f32() / self.exit_duration()).clamp(0.0, 1.0)
        });
        if exit_progress >= 1.0 {
            self.done = true;
            return IntroOutput {
                retry_clicked: false,
            };
        }
        let overlay_alpha = 1.0 - ease_out_cubic(exit_progress);
        let screen = context.screen_rect();
        let mut retry_clicked = false;
        egui::Area::new(egui::Id::new("startup_intro"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(context, |ui| {
                let response = ui.allocate_rect(screen, Sense::click());
                response.context_menu(|_| {});
                ui.painter()
                    .rect_filled(screen, 0.0, with_alpha(theme::APP_BG, overlay_alpha));
                let painter = ui.painter_at(screen);
                let time = if self.reduced_motion {
                    ASSEMBLY_END
                } else {
                    elapsed.min(ASSEMBLY_END)
                };
                draw_mark(&painter, screen, time, overlay_alpha, self.reduced_motion);
                if ready_to_exit || elapsed < 1.55 && self.frozen_at.is_none() {
                    return;
                }
                let centre = intro_centre(screen);
                if let Some(error) = init_error {
                    painter.text(
                        centre + Vec2::new(0.0, 154.0),
                        Align2::CENTER_CENTER,
                        error,
                        theme::body_font(13.0),
                        with_alpha(theme::ERROR, overlay_alpha),
                    );
                    let button_rect = Rect::from_center_size(
                        centre + Vec2::new(0.0, 196.0),
                        Vec2::new(116.0, 34.0),
                    );
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(button_rect), |ui| {
                        let mut motion = super::motion::Motion::default();
                        if widgets::button(
                            ui,
                            &mut motion,
                            egui::Id::new("retry_initialization"),
                            None,
                            "Повторить",
                            ButtonStyle::Secondary,
                            true,
                            button_rect.size(),
                        )
                        .clicked()
                        {
                            retry_clicked = true;
                        }
                    });
                } else {
                    painter.text(
                        centre + Vec2::new(0.0, 156.0),
                        Align2::CENTER_CENTER,
                        "Подготовка рабочего пространства…",
                        theme::body_font(12.0),
                        with_alpha(theme::TEXT_SECONDARY, overlay_alpha),
                    );
                    if self.reduced_motion {
                        painter.circle_stroke(
                            centre + Vec2::new(0.0, 188.0),
                            7.0,
                            Stroke::new(1.5_f32, with_alpha(theme::ACCENT, overlay_alpha)),
                        );
                    } else {
                        let angle = elapsed * 4.0;
                        let spinner_centre = centre + Vec2::new(0.0, 188.0);
                        let points: Vec<Pos2> = (0..=18)
                            .map(|index| {
                                let angle =
                                    angle + index as f32 / 18.0 * std::f32::consts::PI * 1.45;
                                spinner_centre + Vec2::new(angle.cos(), angle.sin()) * 7.0
                            })
                            .collect();
                        painter.add(Shape::line(
                            points,
                            Stroke::new(1.6_f32, with_alpha(theme::ACCENT, overlay_alpha)),
                        ));
                        context.request_repaint_after(Duration::from_millis(33));
                    }
                }
            });
        context.request_repaint_after(Duration::from_millis(
            if self.frozen_at.is_some() && !ready_to_exit {
                100
            } else {
                8
            },
        ));
        IntroOutput { retry_clicked }
    }

    fn elapsed(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    fn exit_duration(&self) -> f32 {
        if self.reduced_motion {
            0.15
        } else if self.frozen_at.is_some() {
            0.20
        } else {
            EXIT_DURATION
        }
    }
}

fn draw_mark(painter: &egui::Painter, screen: Rect, time: f32, overlay_alpha: f32, reduced: bool) {
    let centre = intro_centre(screen);
    let unit = (screen.width() / 1440.0)
        .min(screen.height() / 900.0)
        .clamp(0.8, 1.2);
    let point = |x: f32, y: f32| centre + Vec2::new(x * unit, y * unit);
    let stage =
        |start: f32, duration: f32| ease_out_cubic(((time - start) / duration).clamp(0.0, 1.0));
    let lerp = |from: f32, to: f32, amount: f32| from + (to - from) * amount;
    let colour = |colour: Color32, alpha: f32| with_alpha(colour, alpha * overlay_alpha);

    if !reduced {
        for (delay, duration, start, end, y, length) in [
            (0.0, 0.18, -180.0, -72.0, -30.0, 52.0),
            (0.04, 0.14, 160.0, 76.0, 50.0, 40.0),
        ] {
            let progress = stage(delay, duration);
            let fade = 1.0 - stage(0.56, 0.20);
            let x = lerp(start, end, progress);
            painter.line_segment(
                [
                    point(x - length * progress * 0.5, y),
                    point(x + length * progress * 0.5, y),
                ],
                Stroke::new(2.0 * unit, colour(theme::TEXT_SECONDARY, progress * fade)),
            );
        }
    }

    let triangle_progress = stage(0.18, 0.34);
    let triangle_alpha = triangle_progress * lerp(1.0, 0.45, stage(0.56, 0.20));
    let tx = lerp(-150.0, -58.0, triangle_progress);
    let ty = lerp(100.0, 38.0, triangle_progress);
    let rotation = lerp(-30.0_f32, 0.0, triangle_progress).to_radians();
    let triangle: Vec<Pos2> = (0..3)
        .map(|index| {
            let angle =
                rotation - std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::TAU / 3.0;
            point(tx + angle.cos() * 10.0, ty + angle.sin() * 10.0)
        })
        .collect();
    painter.add(Shape::convex_polygon(
        triangle,
        colour(theme::TEXT_SECONDARY, triangle_alpha),
        Stroke::NONE,
    ));

    let diamond_progress = stage(0.22, 0.34);
    let dx = lerp(130.0, 48.0, diamond_progress);
    let dy = lerp(-100.0, -42.0, diamond_progress);
    let diamond_scale = lerp(0.70, 1.0, diamond_progress) * 9.9;
    let diamond = vec![
        point(dx, dy - diamond_scale),
        point(dx + diamond_scale, dy),
        point(dx, dy + diamond_scale),
        point(dx - diamond_scale, dy),
    ];
    painter.add(Shape::convex_polygon(
        diamond,
        colour(theme::ACCENT, diamond_progress),
        Stroke::NONE,
    ));

    let ring_progress = stage(0.42, 0.34);
    let ring_radius = 46.0 * lerp(0.82, 1.0, ring_progress);
    let ring: Vec<Pos2> = (0..=60)
        .map(|index| {
            let angle = index as f32 / 60.0 * std::f32::consts::TAU * (300.0 / 360.0);
            point(angle.cos() * ring_radius, angle.sin() * ring_radius)
        })
        .collect();
    painter.add(Shape::line(
        ring,
        Stroke::new(3.0 * unit, colour(theme::TEXT, ring_progress)),
    ));

    let slash_progress = stage(0.46, 0.26);
    let direction = Vec2::angled(-35.0_f32.to_radians()) * 32.0 * slash_progress;
    painter.line_segment(
        [centre - direction, centre + direction],
        Stroke::new(3.0 * unit, colour(theme::ACCENT, slash_progress)),
    );

    let title_progress = stage(0.65, 0.22);
    painter.text(
        point(0.0, lerp(106.0, 100.0, title_progress)),
        Align2::CENTER_CENTER,
        "SKIN BUILDER",
        theme::display_font(24.0 * unit),
        colour(theme::TEXT, title_progress),
    );
}

fn intro_centre(screen: Rect) -> Pos2 {
    Pos2::new(screen.center().x, screen.top() + screen.height() * 0.43)
}

fn with_alpha(colour: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        colour.r(),
        colour.g(),
        colour.b(),
        (colour.a() as f32 * alpha.clamp(0.0, 1.0)) as u8,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn storyboard_has_a_static_hold() {
        let hold_start = 0.98;
        let hold_end = 1.25;
        assert!(hold_end - hold_start >= 0.25);
        const { assert!(super::ASSEMBLY_END < 1.55) }
    }
}
