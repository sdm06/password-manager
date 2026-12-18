//! Reusable egui widgets shared by the main views and dialogs.

use super::{
    icons::{self, Icon},
    theme::{
        accent_tint, amber, bg, blue, border, danger_tint, faint, green, hover_fill, mix, muted,
        red, selection_fill, success_tint, surface, surface_hi, text, theme_name,
    },
};
use crate::generator;
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, UiBuilder, Vec2,
};
use std::hash::{DefaultHasher, Hash, Hasher};

/// A card in the entry list, with a monogram, title, subtitle, and kind badge.
pub(super) fn entry_card(
    ui: &mut egui::Ui,
    selected: bool,
    name: &str,
    subtitle: &str,
    kind: &str,
) -> egui::Response {
    let height = 60.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    let hovered = response.hovered();
    let fill = if selected {
        selection_fill()
    } else if hovered {
        hover_fill()
    } else {
        surface()
    };
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 10, fill);
    if selected {
        painter.rect_stroke(
            rect,
            10,
            Stroke::new(1.0_f32, mix(amber(), surface_hi(), 0.45)),
            egui::StrokeKind::Inside,
        );
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 1.0, rect.top() + 12.0),
            Vec2::new(3.0, rect.height() - 24.0),
        );
        painter.rect_filled(bar, 2, amber());
    }

    let chip_label = short_kind(kind);
    let chip_width = if chip_label.is_empty() {
        0.0
    } else {
        (chip_label.chars().count() as f32 * 6.2 + 16.0).clamp(42.0, 74.0)
    };
    let inner = rect.shrink2(Vec2::new(12.0, 8.0));
    let text_rect = Rect::from_min_max(
        inner.min,
        Pos2::new(inner.right() - chip_width - 8.0, inner.bottom()),
    );
    let mut content = ui.new_child(
        UiBuilder::new()
            .max_rect(text_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    content.set_clip_rect(rect);
    monogram(&mut content, name, 34.0);
    content.add_space(10.0);
    content.vertical(|ui| {
        ui.add(
            egui::Label::new(
                RichText::new(if name.trim().is_empty() {
                    "Untitled entry"
                } else {
                    name
                })
                .color(text())
                .size(14.0)
                .strong(),
            )
            .truncate(),
        );
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(subtitle)
                    .color(muted())
                    .monospace()
                    .size(10.0),
            )
            .truncate(),
        );
    });

    if !chip_label.is_empty() {
        let chip_rect = Rect::from_center_size(
            Pos2::new(rect.right() - chip_width / 2.0 - 12.0, rect.center().y),
            Vec2::new(chip_width, 20.0),
        );
        painter.rect_filled(chip_rect, 99, accent_tint());
        painter.text(
            chip_rect.center(),
            Align2::CENTER_CENTER,
            &chip_label,
            FontId::monospace(9.5),
            muted(),
        );
    }

    if hovered && !selected {
        icons::draw_in(
            &painter,
            Rect::from_center_size(
                Pos2::new(rect.right() - 16.0, rect.center().y),
                Vec2::splat(14.0),
            ),
            Icon::ChevronRight,
            faint(),
        );
    }

    ui.add_space(6.0);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A circular monogram badge derived from the entry title.
pub(super) fn monogram(ui: &mut egui::Ui, name: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let color = monogram_color(name);
    ui.painter()
        .rect_filled(rect, (size * 0.30) as u8, mix(surface(), color, 0.18));
    let initial = name
        .chars()
        .find(|character| !character.is_whitespace())
        .map(|character| character.to_uppercase().to_string())
        .unwrap_or_else(|| "•".to_owned());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        FontId::proportional(size * 0.42),
        color,
    );
}

fn monogram_color(name: &str) -> Color32 {
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    match hasher.finish() % 4 {
        0 => amber(),
        1 => blue(),
        2 => green(),
        _ => red(),
    }
}

/// A labeled, copyable field card.
pub(super) fn field_card(ui: &mut egui::Ui, label: &str, value: &str, copy: impl FnOnce()) {
    if value.is_empty() {
        return;
    }
    let mut copied = false;
    super::theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            field_label(ui, label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                copied = icons::icon_button(ui, Icon::Copy, &format!("Copy {label}"));
            });
        });
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(RichText::new(value).color(text()).monospace().size(12.5))
                .selectable(true),
        );
    });
    if copied {
        copy();
    }
    ui.add_space(7.0);
}

pub(super) fn field_label(ui: &mut egui::Ui, label: &str) {
    ui.label(
        RichText::new(label)
            .color(muted())
            .monospace()
            .size(10.0)
            .strong(),
    );
}

pub(super) fn section_label(ui: &mut egui::Ui, label: &str) {
    ui.label(
        RichText::new(label)
            .color(amber())
            .monospace()
            .size(10.5)
            .strong(),
    );
}

pub(super) fn hint(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).color(faint()).monospace().size(10.0));
}

pub(super) fn divider(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, border()),
    );
    ui.add_space(6.0);
}

/// A rough strength meter with four segments and an estimate.
pub(super) fn strength_meter(ui: &mut egui::Ui, password: &str) {
    if password.is_empty() {
        return;
    }
    let strength = generator::strength(password);
    let color = match strength.score {
        0..=1 => red(),
        2 => amber(),
        3 => blue(),
        _ => green(),
    };
    let width = ui.available_width().min(230.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 5.0), Sense::hover());
    let gap = 3.0;
    let segment = (rect.width() - gap * 3.0) / 4.0;
    for index in 0..4 {
        let x = rect.left() + index as f32 * (segment + gap);
        let segment_rect =
            Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(segment, rect.height()));
        let fill = if index < strength.score as usize {
            color
        } else {
            surface_hi()
        };
        ui.painter().rect_filled(segment_rect, 2, fill);
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new(format!("{} · ~{} bits", strength.label, strength.bits))
            .color(color)
            .monospace()
            .size(10.0),
    );
}

pub(super) fn accent_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(bg()).strong())
            .fill(amber())
            .stroke(Stroke::NONE)
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 32.0)),
    )
    .clicked()
}

pub(super) fn quiet_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(text()))
            .fill(surface())
            .stroke(Stroke::new(1.0_f32, border()))
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 32.0)),
    )
    .clicked()
}

pub(super) fn ghost_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(muted()).size(13.0))
            .frame(false)
            .min_size(Vec2::new(0.0, 28.0)),
    )
    .clicked()
}

pub(super) fn danger_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(red()).strong())
            .fill(danger_tint())
            .stroke(Stroke::new(1.0_f32, mix(surface(), red(), 0.30)))
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 32.0)),
    )
    .clicked()
}

pub(super) fn status_pill(ui: &mut egui::Ui, label: &str, color: Color32) {
    egui::Frame::new()
        .fill(mix(surface(), color, 0.16))
        .corner_radius(99)
        .inner_margin(egui::Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .color(color)
                    .monospace()
                    .size(9.5)
                    .strong(),
            );
        });
}

pub(super) fn success_pill(ui: &mut egui::Ui, label: &str) {
    egui::Frame::new()
        .fill(success_tint())
        .corner_radius(99)
        .inner_margin(egui::Margin::symmetric(9, 3))
        .show(ui, |ui| {
            icons::icon(ui, Icon::Check, 10.0, green());
            ui.label(
                RichText::new(label)
                    .color(green())
                    .monospace()
                    .size(9.5)
                    .strong(),
            );
        });
}

pub(super) fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

pub(super) fn short_value(value: &str) -> String {
    if value.chars().count() > 46 {
        let prefix: String = value.chars().take(43).collect();
        format!("{prefix}…")
    } else {
        value.to_owned()
    }
}

/// Render an entry timestamp for display. Vault timestamps are Unix seconds,
/// but imported vaults may carry free-form strings, which pass through.
pub(super) fn timestamp(value: &str) -> String {
    let value = value.trim();
    let Ok(seconds) = value.parse::<i64>() else {
        return value.to_owned();
    };
    if seconds < 0 {
        return value.to_owned();
    }
    let (year, month, day) = civil_date(seconds.div_euclid(86_400));
    format!("{year:04}-{month:02}-{day:02}")
}

/// Convert days since the Unix epoch into a calendar date (UTC).
fn civil_date(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// A small heading that names the active theme when one was detected.
pub(super) fn theme_hint() -> String {
    match theme_name() {
        Some(name) => format!("Omarchy · {name}"),
        None => "local-first vault".to_owned(),
    }
}

/// A centered empty state with an icon badge.
pub(super) fn empty_state(ui: &mut egui::Ui, icon: Icon, title: &str, body: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(36.0);
        icons::badge(ui, icon, 58.0, accent_tint(), amber());
        ui.add_space(16.0);
        ui.label(RichText::new(title).color(text()).size(20.0).strong());
        ui.add_space(6.0);
        ui.label(RichText::new(body).color(muted()).size(12.5));
    });
}

/// A framed, muted notice used by dialogs and the lock screen.
pub(super) fn notice(ui: &mut egui::Ui, icon: Icon, message: &str, color: Color32) {
    egui::Frame::new()
        .fill(mix(surface(), color, 0.10))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                icons::icon(ui, icon, 14.0, color);
                ui.label(
                    RichText::new(message)
                        .color(mix(text(), color, 0.20))
                        .size(11.5),
                );
            });
        });
}

pub(super) fn short_kind(kind: &str) -> String {
    let kind = kind.trim().to_lowercase();
    match kind.as_str() {
        "login" => "login".to_owned(),
        "note" => "note".to_owned(),
        "creditcard" | "credit_card" | "card" => "card".to_owned(),
        "identity" => "identity".to_owned(),
        "" => String::new(),
        other => other.chars().take(9).collect(),
    }
}
