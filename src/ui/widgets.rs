use eframe::egui::{
    self, AboveOrBelow, Align2, Color32, Id, Key, PopupCloseBehavior, Rect, Response, RichText,
    Sense, Shape, Stroke, TextStyle, TextWrapMode, Ui, Vec2, WidgetText,
};

use super::{
    icons::{self, Icon},
    motion::{Easing, Motion, timing},
    theme,
};

#[derive(Debug, Clone, Copy)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Ghost,
    AccentSurface,
}

#[allow(clippy::too_many_arguments)]
pub fn button(
    ui: &mut Ui,
    motion: &mut Motion,
    id: Id,
    icon: Option<Icon>,
    text: impl Into<WidgetText>,
    style: ButtonStyle,
    enabled: bool,
    minimum_size: Vec2,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, _) = ui.allocate_exact_size(minimum_size, Sense::hover());
        let response = ui.interact(rect, id, Sense::click());
        let hover = motion.value(
            ui.ctx(),
            Id::new((id, "hover")),
            flag(response.hovered()),
            timing::MICRO,
            Easing::EaseOutCubic,
        );
        let press = motion.value(
            ui.ctx(),
            Id::new((id, "press")),
            flag(response.is_pointer_button_down_on()),
            timing::PRESS,
            Easing::EaseOutCubic,
        );
        let (base, hovered, text_colour) = match style {
            ButtonStyle::Primary => (theme::ACCENT_DEEP, theme::ACCENT_HOVER, theme::ON_ACCENT),
            ButtonStyle::Secondary => {
                (theme::SURFACE_SECONDARY, theme::SURFACE_RAISED, theme::TEXT)
            }
            ButtonStyle::Ghost => (
                Color32::TRANSPARENT,
                theme::SURFACE_SECONDARY,
                theme::TEXT_SECONDARY,
            ),
            ButtonStyle::AccentSurface => (
                theme::ACCENT_SURFACE,
                theme::ACCENT_SURFACE_HOVER,
                theme::ACCENT,
            ),
        };
        let enabled_colour = if ui.is_enabled() {
            text_colour
        } else {
            theme::TEXT_TERTIARY
        };
        let background = if ui.is_enabled() {
            theme::mix(base, hovered, hover)
        } else {
            theme::SURFACE
        };
        let paint_rect = scale_rect(rect, 1.0 - press * 0.02).translate(Vec2::new(0.0, press));
        if matches!(style, ButtonStyle::Primary) {
            let shear = 9.0;
            ui.painter().add(Shape::convex_polygon(
                vec![
                    paint_rect.left_top() + Vec2::new(shear, 0.0),
                    paint_rect.right_top(),
                    paint_rect.right_bottom() - Vec2::new(shear, 0.0),
                    paint_rect.left_bottom(),
                ],
                background,
                Stroke::NONE,
            ));
        } else {
            ui.painter()
                .rect_filled(paint_rect, theme::size::RADIUS_CONTROL, background);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(2.0),
                theme::size::RADIUS_CONTROL,
                Stroke::new(1.0_f32, theme::ACCENT),
                egui::StrokeKind::Inside,
            );
        }

        let text = text.into();
        let icon_width = if icon.is_some() { 21.0 } else { 0.0 };
        let text_width = (rect.width() - 22.0 - icon_width).max(0.0);
        let galley = text.into_galley(
            ui,
            Some(TextWrapMode::Truncate),
            text_width,
            TextStyle::Button,
        );
        let content_width = galley.size().x + icon_width;
        let content_left = rect.center().x - content_width * 0.5;
        let baseline = rect.center().y;
        if let Some(icon) = icon {
            icons::draw(
                ui.painter(),
                icon,
                Rect::from_center_size(egui::pos2(content_left + 7.0, baseline), Vec2::splat(15.0)),
                enabled_colour,
            );
        }
        ui.painter().galley(
            egui::pos2(content_left + icon_width, baseline - galley.size().y * 0.5),
            galley,
            enabled_colour,
        );
        response
    })
    .inner
}

pub fn nav_row(
    ui: &mut Ui,
    motion: &mut Motion,
    id: Id,
    label: &str,
    count: &str,
    selected: bool,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), theme::size::NAV_ROW),
        Sense::hover(),
    );
    let response = ui.interact(rect, id, Sense::click());
    let hover = motion.value(
        ui.ctx(),
        Id::new((id, "hover")),
        flag(response.hovered()),
        timing::MICRO,
        Easing::EaseOutCubic,
    );
    let base = if selected {
        theme::ACCENT_SURFACE
    } else {
        Color32::TRANSPARENT
    };
    let hovered = if selected {
        theme::ACCENT_SURFACE_HOVER
    } else {
        theme::SURFACE_SECONDARY
    };
    ui.painter()
        .rect_filled(rect, 7, theme::mix(base, hovered, hover));
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            7,
            Stroke::new(1.0_f32, theme::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    let text_colour = if selected {
        theme::TEXT
    } else {
        theme::TEXT_SECONDARY
    };
    ui.painter().text(
        rect.left_center() + Vec2::new(13.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        theme::body_font(theme::type_scale::BODY),
        text_colour,
    );
    ui.painter().text(
        rect.right_center() - Vec2::new(11.0, 0.0),
        Align2::RIGHT_CENTER,
        count,
        theme::mono_font(theme::type_scale::MONO),
        if selected {
            theme::ACCENT
        } else {
            theme::TEXT_TERTIARY
        },
    );
    response
}

pub fn nav_compact(
    ui: &mut Ui,
    motion: &mut Motion,
    id: Id,
    label: &str,
    selected: bool,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), theme::size::NAV_ROW),
        Sense::hover(),
    );
    let response = ui.interact(rect, id, Sense::click());
    let hover = motion.value(
        ui.ctx(),
        Id::new((id, "hover")),
        flag(response.hovered()),
        timing::MICRO,
        Easing::EaseOutCubic,
    );
    let base = if selected {
        theme::ACCENT_SURFACE
    } else {
        Color32::TRANSPARENT
    };
    ui.painter()
        .rect_filled(rect, 7, theme::mix(base, theme::SURFACE_SECONDARY, hover));
    let initial = label.chars().next().unwrap_or('?').to_string();
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        theme::display_font(15.0),
        if selected {
            theme::ACCENT
        } else {
            theme::TEXT_SECONDARY
        },
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            7,
            Stroke::new(1.0_f32, theme::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    response.on_hover_text(label)
}

pub fn moving_marker(
    ui: &Ui,
    motion: &mut Motion,
    id: Id,
    target: Rect,
    vertical: bool,
    clip: Option<Rect>,
    snap: bool,
) {
    if snap {
        for channel in ["x", "y", "w", "h"] {
            motion.reset(Id::new((id, channel)));
        }
    }
    let x = motion.value(
        ui.ctx(),
        Id::new((id, "x")),
        target.min.x,
        timing::CONTROL,
        Easing::EaseInOutCubic,
    );
    let y = motion.value(
        ui.ctx(),
        Id::new((id, "y")),
        target.min.y,
        timing::CONTROL,
        Easing::EaseInOutCubic,
    );
    let width = motion.value(
        ui.ctx(),
        Id::new((id, "w")),
        target.width(),
        timing::CONTROL,
        Easing::EaseInOutCubic,
    );
    let height = motion.value(
        ui.ctx(),
        Id::new((id, "h")),
        target.height(),
        timing::CONTROL,
        Easing::EaseInOutCubic,
    );
    let rect = Rect::from_min_size(egui::pos2(x, y), Vec2::new(width, height));
    let painter = clip.map_or_else(
        || ui.painter().clone(),
        |clip| ui.painter().with_clip_rect(clip),
    );
    painter.rect_filled(rect, if vertical { 2 } else { 1 }, theme::ACCENT);
}

pub fn tab_bar(
    ui: &mut Ui,
    motion: &mut Motion,
    id: Id,
    labels: &[&str],
    active: usize,
) -> Option<usize> {
    let mut clicked = None;
    let mut active_rect = Rect::NOTHING;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (index, label) in labels.iter().enumerate() {
            let tab_id = Id::new((id, index));
            let font = theme::body_font(11.0);
            let text_width = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x;
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(text_width + 14.0, 35.0), Sense::hover());
            let response = ui.interact(rect, tab_id, Sense::click());
            let hover = motion.value(
                ui.ctx(),
                Id::new((tab_id, "hover")),
                flag(response.hovered()),
                timing::MICRO,
                Easing::EaseOutCubic,
            );
            ui.painter().rect_filled(
                rect,
                6,
                theme::mix(Color32::TRANSPARENT, theme::SURFACE_SECONDARY, hover),
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                *label,
                font,
                if active == index {
                    theme::TEXT
                } else {
                    theme::mix(theme::TEXT_TERTIARY, theme::TEXT, hover)
                },
            );
            if response.has_focus() {
                ui.painter().rect_stroke(
                    rect,
                    6,
                    Stroke::new(1.0_f32, theme::ACCENT),
                    egui::StrokeKind::Inside,
                );
            }
            if response.clicked() {
                clicked = Some(index);
            }
            if active == index {
                active_rect = rect;
            }
        }
    });
    if active_rect != Rect::NOTHING {
        let target = Rect::from_min_size(
            active_rect.left_bottom() - Vec2::new(6.0, 3.0),
            Vec2::new((active_rect.width() - 12.0).max(8.0), 2.0),
        );
        moving_marker(
            ui,
            motion,
            Id::new((id, "indicator")),
            target,
            false,
            None,
            false,
        );
    }
    clicked
}

pub fn segmented(
    ui: &mut Ui,
    motion: &mut Motion,
    id: Id,
    labels: &[&str],
    active: usize,
) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (index, label) in labels.iter().enumerate() {
            let selected = index == active;
            let font = theme::body_font(11.5);
            let text_width = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), theme::TEXT)
                .size()
                .x;
            let response = button(
                ui,
                motion,
                Id::new((id, index)),
                None,
                RichText::new(*label).font(font),
                if selected {
                    ButtonStyle::AccentSurface
                } else {
                    ButtonStyle::Ghost
                },
                true,
                Vec2::new(text_width + 22.0, 30.0),
            );
            if response.clicked() {
                clicked = Some(index);
            }
        }
    });
    clicked
}

pub fn toggle(ui: &mut Ui, motion: &mut Motion, id: Id, checked: bool, label: &str) -> Response {
    let width = 34.0;
    let height = 20.0;
    let label_width = ui
        .painter()
        .layout_no_wrap(
            label.to_owned(),
            theme::body_font(theme::type_scale::BODY),
            theme::TEXT,
        )
        .size()
        .x;
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(width + 8.0 + label_width, 28.0), Sense::hover());
    let track = Rect::from_center_size(
        rect.left_center() + Vec2::new(width * 0.5, 0.0),
        Vec2::new(width, height),
    );
    let response = ui.interact(rect, id, Sense::click());
    let amount = motion.value(
        ui.ctx(),
        Id::new((id, "checked")),
        flag(checked),
        timing::CONTROL,
        Easing::EaseInOutCubic,
    );
    ui.painter().rect_filled(
        track,
        10,
        theme::mix(theme::SURFACE_RAISED, theme::ACCENT, amount),
    );
    let knob_x = track.left() + 10.0 + amount * (track.width() - 20.0);
    ui.painter().circle_filled(
        egui::pos2(knob_x, track.center().y),
        7.0,
        theme::mix(theme::TEXT_SECONDARY, theme::ON_ACCENT, amount),
    );
    ui.painter().text(
        track.right_center() + Vec2::new(8.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        theme::body_font(theme::type_scale::BODY),
        theme::TEXT_SECONDARY,
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            track.expand(2.0),
            10,
            Stroke::new(1.0_f32, theme::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    response
}

pub fn slider(
    ui: &mut Ui,
    motion: &mut Motion,
    id: Id,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    let width = ui.available_width().max(100.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let min = *range.start();
    let max = *range.end();
    let mut changed = false;
    if (response.clicked() || response.dragged())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let track = track_rect(rect);
        let next = min + ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0) * (max - min);
        let next = (next * 10.0).round() / 10.0;
        if (*value - next).abs() > f32::EPSILON {
            *value = next;
            changed = true;
        }
    }
    if response.has_focus() {
        let step = if ui.input(|input| input.key_pressed(Key::ArrowRight)) {
            0.1
        } else if ui.input(|input| input.key_pressed(Key::ArrowLeft)) {
            -0.1
        } else {
            0.0
        };
        if step != 0.0 {
            *value = (*value + step).clamp(min, max);
            changed = true;
        }
    }
    let visual = motion.value(
        ui.ctx(),
        Id::new((id, "value")),
        *value,
        timing::MICRO,
        Easing::EaseOutCubic,
    );
    let fraction = |number: f32| ((number - min) / (max - min)).clamp(0.0, 1.0);
    let track = track_rect(rect);
    ui.painter().rect_filled(track, 2, theme::SURFACE_RAISED);
    let filled = Rect::from_min_max(
        track.min,
        egui::pos2(
            track.left() + track.width() * fraction(visual),
            track.bottom(),
        ),
    );
    ui.painter().rect_filled(filled, 2, theme::ACCENT);
    let thumb = egui::pos2(
        track.left() + track.width() * fraction(visual),
        track.center().y,
    );
    ui.painter().circle_filled(thumb, 5.5, theme::ACCENT);
    if response.has_focus() {
        ui.painter()
            .circle_stroke(thumb, 8.0, Stroke::new(1.0_f32, theme::ACCENT));
    }
    ui.painter().text(
        rect.right_center() - Vec2::new(0.0, 18.0),
        Align2::RIGHT_CENTER,
        format!("{value:.1}"),
        theme::mono_font(theme::type_scale::MONO),
        theme::TEXT_SECONDARY,
    );
    changed
}

pub fn progress_bar(ui: &mut Ui, motion: &mut Motion, id: Id, target: f32, width: f32) {
    let amount = motion.value(
        ui.ctx(),
        id,
        target.clamp(0.0, 1.0),
        timing::CONTROL,
        Easing::EaseOutCubic,
    );
    let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(width, 3.0));
    ui.allocate_rect(rect, Sense::hover());
    ui.painter().rect_filled(rect, 2, theme::SURFACE_RAISED);
    ui.painter().rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(rect.width() * amount, rect.height())),
        2,
        theme::ACCENT,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn dropdown(
    ui: &mut Ui,
    motion: &mut Motion,
    id: Id,
    selected_text: impl Into<WidgetText>,
    marker: Option<Color32>,
    width: f32,
    enabled: bool,
    menu: impl FnOnce(&mut Ui, &mut Motion),
) -> Response {
    let popup_id = Id::new((id, "popup"));
    let is_open = ui.memory(|memory| memory.is_popup_open(popup_id));
    let openness = motion.value(
        ui.ctx(),
        Id::new((id, "openness")),
        flag(is_open),
        timing::CONTROL,
        Easing::EaseOutCubic,
    );
    let selected_text = selected_text.into();
    let response = button(
        ui,
        motion,
        id,
        None,
        "",
        ButtonStyle::Secondary,
        enabled,
        Vec2::new(width, theme::size::CONTROL),
    );
    let button_rect = response.rect;
    let text_colour = if enabled {
        theme::TEXT
    } else {
        theme::TEXT_TERTIARY
    };
    let galley = selected_text.into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        (button_rect.width() - 56.0).max(20.0),
        TextStyle::Body,
    );
    ui.painter().galley(
        button_rect.left_center() + Vec2::new(23.0, -galley.size().y * 0.5),
        galley,
        text_colour,
    );
    if let Some(marker) = marker {
        let colour = motion.colour(ui.ctx(), Id::new((id, "marker")), marker, timing::CONTROL);
        source_marker(
            ui.painter(),
            Rect::from_center_size(
                button_rect.left_center() + Vec2::new(11.0, 0.0),
                Vec2::new(5.0, 13.0),
            ),
            colour,
        );
    }
    icons::draw(
        ui.painter(),
        Icon::ChevronDown,
        Rect::from_center_size(
            button_rect.right_center() - Vec2::new(14.0, 0.0),
            Vec2::splat(14.0),
        ),
        text_colour,
    );
    if response.clicked() {
        ui.memory_mut(|memory| memory.toggle_popup(popup_id));
    }
    let popup_height = 260.0;
    let direction = if button_rect.bottom() + popup_height < ui.ctx().screen_rect().bottom() {
        AboveOrBelow::Below
    } else {
        AboveOrBelow::Above
    };
    egui::popup::popup_above_or_below_widget(
        ui,
        popup_id,
        &response,
        direction,
        PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_opacity(openness);
            ui.set_min_width(width.max(238.0));
            egui::Frame::new()
                .fill(theme::SURFACE_SECONDARY)
                .stroke(Stroke::new(1.0_f32, theme::DIVIDER_STRONG))
                .corner_radius(8)
                .inner_margin(5.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(popup_height * openness)
                        .show(ui, |ui| menu(ui, motion));
                });
        },
    );
    response
}

pub fn menu_item(
    ui: &mut Ui,
    motion: &mut Motion,
    id: Id,
    text: &str,
    selected: bool,
    available: bool,
    marker: Option<Color32>,
) -> Response {
    ui.add_enabled_ui(available, |ui| {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 31.0), Sense::hover());
        let response = ui.interact(rect, id, Sense::click());
        let hover = motion.value(
            ui.ctx(),
            Id::new((id, "hover")),
            flag(response.hovered()),
            timing::MICRO,
            Easing::EaseOutCubic,
        );
        ui.painter().rect_filled(
            rect,
            5,
            theme::mix(Color32::TRANSPARENT, theme::SURFACE_RAISED, hover),
        );
        if let Some(marker) = marker {
            source_marker(
                ui.painter(),
                Rect::from_center_size(
                    rect.left_center() + Vec2::new(10.0, 0.0),
                    Vec2::new(4.0, 11.0),
                ),
                if available {
                    marker
                } else {
                    theme::TEXT_TERTIARY
                },
            );
        }
        let galley = WidgetText::from(RichText::new(text).color(if available {
            theme::TEXT
        } else {
            theme::TEXT_TERTIARY
        }))
        .into_galley(
            ui,
            Some(TextWrapMode::Truncate),
            rect.width() - 50.0,
            TextStyle::Body,
        );
        ui.painter().galley(
            rect.left_center() + Vec2::new(22.0, -galley.size().y * 0.5),
            galley,
            if available {
                theme::TEXT
            } else {
                theme::TEXT_TERTIARY
            },
        );
        if selected {
            icons::draw(
                ui.painter(),
                Icon::Check,
                Rect::from_center_size(
                    rect.right_center() - Vec2::new(13.0, 0.0),
                    Vec2::splat(14.0),
                ),
                theme::ACCENT,
            );
        }
        response.on_hover_text(text)
    })
    .inner
}

pub fn source_marker(painter: &eframe::egui::Painter, rect: Rect, colour: Color32) {
    let slant = rect.width() * 0.65;
    painter.add(Shape::convex_polygon(
        vec![
            rect.left_top() + Vec2::new(slant, 0.0),
            rect.right_top(),
            rect.right_bottom() - Vec2::new(slant, 0.0),
            rect.left_bottom(),
        ],
        colour,
        Stroke::NONE,
    ));
}

pub fn separator(ui: &Ui) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0_f32, theme::DIVIDER),
    );
}

fn flag(value: bool) -> f32 {
    if value { 1.0 } else { 0.0 }
}

fn scale_rect(rect: Rect, scale: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * scale)
}

fn track_rect(rect: Rect) -> Rect {
    Rect::from_center_size(
        rect.center(),
        Vec2::new((rect.width() - 44.0).max(40.0), 3.0),
    )
}
