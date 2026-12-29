use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use osu_skin_builder::core::model::Category;

#[derive(Debug, Clone, Copy)]
pub enum Icon {
    Add,
    Folder,
    Search,
    Close,
    ChevronDown,
    Check,
    Compile,
    Image,
    Audio,
    Play,
    Pause,
    Stop,
    Replay,
    Settings,
    Fit,
    Undo,
    File,
    Empty,
    Info,
    Warning,
    Error,
    Success,
    HitCircle,
    Spinner,
    Cursor,
    Menu,
    SongSelect,
    Results,
    Mods,
    Numbers,
    Taiko,
    Catch,
    Mania,
}

pub fn for_category(category: Category) -> Icon {
    match category {
        Category::Gameplay => Icon::HitCircle,
        Category::Spinner => Icon::Spinner,
        Category::Cursor => Icon::Cursor,
        Category::Hitsounds => Icon::Audio,
        Category::Menu => Icon::Menu,
        Category::SongSelect => Icon::SongSelect,
        Category::Results => Icon::Results,
        Category::PauseFail => Icon::Pause,
        Category::Mods => Icon::Mods,
        Category::Numbers => Icon::Numbers,
        Category::Taiko => Icon::Taiko,
        Category::Catch => Icon::Catch,
        Category::Mania => Icon::Mania,
        Category::SkinIni => Icon::File,
    }
}

pub fn draw(painter: &Painter, icon: Icon, rect: Rect, colour: Color32) {
    let stroke = Stroke::new(
        (rect.width().min(rect.height()) * 0.075).clamp(1.2, 1.7),
        colour,
    );
    let line = |points: Vec<Pos2>| painter.add(Shape::line(points, stroke));
    let outline = |rect: Rect, radius: u8| {
        painter.rect_stroke(rect, radius, stroke, eframe::egui::StrokeKind::Inside)
    };
    match icon {
        Icon::Add => {
            line(vec![rect.center_top(), rect.center_bottom()]);
            line(vec![rect.left_center(), rect.right_center()]);
        }
        Icon::Folder => {
            let points = vec![
                pos(rect, 0.05, 0.28),
                pos(rect, 0.05, 0.82),
                pos(rect, 0.93, 0.82),
                pos(rect, 0.93, 0.35),
                pos(rect, 0.52, 0.35),
                pos(rect, 0.41, 0.24),
                pos(rect, 0.05, 0.24),
                pos(rect, 0.05, 0.28),
            ];
            line(points);
        }
        Icon::Search => {
            painter.circle_stroke(pos(rect, 0.43, 0.43), rect.width() * 0.28, stroke);
            line(vec![pos(rect, 0.64, 0.64), pos(rect, 0.90, 0.90)]);
        }
        Icon::Close => {
            line(vec![pos(rect, 0.20, 0.20), pos(rect, 0.80, 0.80)]);
            line(vec![pos(rect, 0.80, 0.20), pos(rect, 0.20, 0.80)]);
        }
        Icon::ChevronDown => {
            line(vec![
                pos(rect, 0.20, 0.36),
                pos(rect, 0.50, 0.66),
                pos(rect, 0.80, 0.36),
            ]);
        }
        Icon::Check | Icon::Success => {
            if matches!(icon, Icon::Success) {
                painter.circle_stroke(rect.center(), rect.width() * 0.43, stroke);
            }
            line(vec![
                pos(rect, 0.22, 0.53),
                pos(rect, 0.43, 0.72),
                pos(rect, 0.78, 0.30),
            ]);
        }
        Icon::Compile => {
            outline(
                Rect::from_min_max(pos(rect, 0.10, 0.12), pos(rect, 0.90, 0.84)),
                3,
            );
            line(vec![pos(rect, 0.10, 0.34), pos(rect, 0.90, 0.34)]);
            line(vec![pos(rect, 0.50, 0.42), pos(rect, 0.50, 0.72)]);
            line(vec![
                pos(rect, 0.36, 0.60),
                pos(rect, 0.50, 0.74),
                pos(rect, 0.64, 0.60),
            ]);
        }
        Icon::Image => {
            outline(rect.shrink(rect.width() * 0.07), 3);
            painter.circle_stroke(pos(rect, 0.34, 0.34), rect.width() * 0.08, stroke);
            line(vec![
                pos(rect, 0.15, 0.77),
                pos(rect, 0.40, 0.52),
                pos(rect, 0.56, 0.66),
                pos(rect, 0.67, 0.56),
                pos(rect, 0.86, 0.77),
            ]);
        }
        Icon::Audio => {
            for (x, top, bottom) in [
                (0.18, 0.38, 0.62),
                (0.38, 0.22, 0.78),
                (0.58, 0.10, 0.90),
                (0.78, 0.30, 0.70),
            ] {
                line(vec![pos(rect, x, top), pos(rect, x, bottom)]);
            }
        }
        Icon::Play => {
            line(vec![
                pos(rect, 0.30, 0.20),
                pos(rect, 0.80, 0.50),
                pos(rect, 0.30, 0.80),
                pos(rect, 0.30, 0.20),
            ]);
        }
        Icon::Pause => {
            line(vec![pos(rect, 0.34, 0.22), pos(rect, 0.34, 0.78)]);
            line(vec![pos(rect, 0.66, 0.22), pos(rect, 0.66, 0.78)]);
        }
        Icon::Stop => {
            outline(rect.shrink(rect.width() * 0.24), 1);
        }
        Icon::Replay | Icon::Undo => {
            let points: Vec<Pos2> = (0..=24)
                .map(|index| {
                    let angle = -0.25 * std::f32::consts::PI
                        + index as f32 / 24.0 * 1.55 * std::f32::consts::PI;
                    rect.center() + Vec2::new(angle.cos(), angle.sin()) * rect.width() * 0.35
                })
                .collect();
            line(points);
            line(vec![
                pos(rect, 0.12, 0.18),
                pos(rect, 0.12, 0.48),
                pos(rect, 0.39, 0.43),
            ]);
        }
        Icon::Settings => {
            painter.circle_stroke(rect.center(), rect.width() * 0.20, stroke);
            painter.circle_stroke(rect.center(), rect.width() * 0.34, stroke);
            for index in 0..8 {
                let angle = index as f32 * std::f32::consts::TAU / 8.0;
                let direction = Vec2::angled(angle);
                line(vec![
                    rect.center() + direction * rect.width() * 0.35,
                    rect.center() + direction * rect.width() * 0.47,
                ]);
            }
        }
        Icon::Fit => {
            for (x, y, dy) in [
                (0.15, 0.40, -0.25),
                (0.85, 0.40, -0.25),
                (0.15, 0.60, 0.25),
                (0.85, 0.60, 0.25),
            ] {
                line(vec![
                    pos(rect, x, y + dy),
                    pos(rect, x, y),
                    pos(rect, x + if x < 0.5 { 0.25 } else { -0.25 }, y),
                ]);
            }
        }
        Icon::File => {
            outline(rect.shrink(rect.width() * 0.14), 2);
            for y in [0.35, 0.52, 0.69] {
                line(vec![pos(rect, 0.30, y), pos(rect, 0.70, y)]);
            }
        }
        Icon::Empty => {
            for offset in [0.0, 0.10, 0.20] {
                line(vec![
                    pos(rect, 0.18 + offset, 0.30 + offset),
                    pos(rect, 0.52 + offset * 0.4, 0.16 + offset),
                    pos(rect, 0.82 - offset, 0.38 + offset),
                    pos(rect, 0.48 - offset * 0.4, 0.54 + offset),
                    pos(rect, 0.18 + offset, 0.30 + offset),
                ]);
            }
        }
        Icon::Info | Icon::Error => {
            painter.circle_stroke(rect.center(), rect.width() * 0.43, stroke);
            if matches!(icon, Icon::Info) {
                painter.circle_filled(pos(rect, 0.50, 0.28), stroke.width * 0.75, colour);
                line(vec![pos(rect, 0.50, 0.44), pos(rect, 0.50, 0.72)]);
            } else {
                line(vec![pos(rect, 0.50, 0.24), pos(rect, 0.50, 0.57)]);
                painter.circle_filled(pos(rect, 0.50, 0.73), stroke.width * 0.75, colour);
            }
        }
        Icon::Warning => {
            line(vec![
                pos(rect, 0.50, 0.10),
                pos(rect, 0.93, 0.85),
                pos(rect, 0.07, 0.85),
                pos(rect, 0.50, 0.10),
            ]);
            line(vec![pos(rect, 0.50, 0.34), pos(rect, 0.50, 0.59)]);
            painter.circle_filled(pos(rect, 0.50, 0.72), stroke.width * 0.75, colour);
        }
        Icon::HitCircle => {
            painter.circle_stroke(rect.center(), rect.width() * 0.36, stroke);
            painter.circle_stroke(rect.center(), rect.width() * 0.16, stroke);
        }
        Icon::Spinner => {
            painter.circle_stroke(rect.center(), rect.width() * 0.38, stroke);
            let points: Vec<Pos2> = (0..=18)
                .map(|index| {
                    let angle = index as f32 / 18.0 * 1.35 * std::f32::consts::PI;
                    rect.center() + Vec2::angled(angle) * rect.width() * 0.20
                })
                .collect();
            line(points);
        }
        Icon::Cursor => {
            line(vec![
                pos(rect, 0.28, 0.16),
                pos(rect, 0.28, 0.82),
                pos(rect, 0.46, 0.64),
                pos(rect, 0.62, 0.86),
                pos(rect, 0.74, 0.78),
                pos(rect, 0.56, 0.56),
                pos(rect, 0.78, 0.56),
                pos(rect, 0.28, 0.16),
            ]);
        }
        Icon::Menu => {
            for y in [0.28, 0.50, 0.72] {
                line(vec![pos(rect, 0.20, y), pos(rect, 0.80, y)]);
            }
        }
        Icon::SongSelect => {
            outline(
                Rect::from_min_max(pos(rect, 0.16, 0.18), pos(rect, 0.84, 0.82)),
                3,
            );
            line(vec![pos(rect, 0.30, 0.38), pos(rect, 0.70, 0.38)]);
            line(vec![pos(rect, 0.30, 0.54), pos(rect, 0.70, 0.54)]);
            line(vec![pos(rect, 0.30, 0.70), pos(rect, 0.58, 0.70)]);
        }
        Icon::Results => {
            line(vec![
                pos(rect, 0.50, 0.14),
                pos(rect, 0.61, 0.40),
                pos(rect, 0.88, 0.40),
                pos(rect, 0.66, 0.56),
                pos(rect, 0.76, 0.84),
                pos(rect, 0.50, 0.66),
                pos(rect, 0.24, 0.84),
                pos(rect, 0.34, 0.56),
                pos(rect, 0.12, 0.40),
                pos(rect, 0.39, 0.40),
                pos(rect, 0.50, 0.14),
            ]);
        }
        Icon::Mods => {
            line(vec![
                pos(rect, 0.50, 0.12),
                pos(rect, 0.86, 0.50),
                pos(rect, 0.50, 0.88),
                pos(rect, 0.14, 0.50),
                pos(rect, 0.50, 0.12),
            ]);
        }
        Icon::Numbers => {
            line(vec![pos(rect, 0.34, 0.22), pos(rect, 0.34, 0.78)]);
            line(vec![pos(rect, 0.22, 0.34), pos(rect, 0.34, 0.22)]);
            line(vec![pos(rect, 0.52, 0.30), pos(rect, 0.78, 0.30)]);
            line(vec![pos(rect, 0.78, 0.30), pos(rect, 0.52, 0.70)]);
            line(vec![pos(rect, 0.52, 0.70), pos(rect, 0.78, 0.70)]);
        }
        Icon::Taiko => {
            painter.circle_stroke(rect.center(), rect.width() * 0.36, stroke);
            painter.circle_filled(rect.center(), rect.width() * 0.12, colour);
        }
        Icon::Catch => {
            painter.circle_stroke(pos(rect, 0.50, 0.56), rect.width() * 0.26, stroke);
            line(vec![pos(rect, 0.50, 0.18), pos(rect, 0.62, 0.34)]);
        }
        Icon::Mania => {
            for x in [0.24, 0.42, 0.60, 0.78] {
                line(vec![pos(rect, x, 0.18), pos(rect, x, 0.82)]);
            }
        }
    }
}

fn pos(rect: Rect, x: f32, y: f32) -> Pos2 {
    rect.min + Vec2::new(rect.width() * x, rect.height() * y)
}
