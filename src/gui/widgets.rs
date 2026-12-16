//! Small reusable egui widgets shared by the main views and dialogs.

use super::theme::{
    accent_tint, amber, bg, blue, faint, green, mix, muted, red, selection_fill, surface,
    surface_hi, text, theme_name,
};
use crate::generator;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use std::hash::{DefaultHasher, Hash, Hasher};

/// A card in the entry list, with a monogram, title, subtitle, and kind badge.
pub(super) fn entry_card(
    ui: &mut egui::Ui,
    selected: bool,
    name: &str,
    subtitle: &str,
    kind: &str,
) -> egui::Response {
    let fill = if selected {
        selection_fill()
    } else {
        surface()
    };
    let stroke = if selected {
        Stroke::new(1.0_f32, mix(amber(), surface_hi(), 0.35))
    } else {
        Stroke::new(1.0_f32, Color32::TRANSPARENT)
    };
    let response = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(9)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                monogram(ui, name);
                ui.add_space(3.0);
                ui.vertical(|ui| {
                    ui.add_space(1.0);
                    ui.label(
                        RichText::new(if name.trim().is_empty() {
                            "Untitled entry"
                        } else {
                            name
                        })
                        .color(text())
                        .size(14.0)
                        .strong(),
                    );
                    ui.label(
                        RichText::new(subtitle)
                            .color(muted())
                            .monospace()
                            .size(10.0),
                    );
                });
                if !kind.trim().is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        kind_chip(ui, kind);
                    });
                }
            });
        })
        .response;
    if selected {
        let rect = egui::Rect::from_min_size(
            response.rect.left_top() + egui::vec2(0.0, 8.0),
            egui::vec2(3.0, (response.rect.height() - 16.0).max(8.0)),
        );
        ui.painter().rect_filled(rect, 2, amber());
    }
    ui.add_space(5.0);
    response.interact(Sense::click())
}

fn monogram(ui: &mut egui::Ui, name: &str) {
    let size = Vec2::splat(30.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let color = monogram_color(name);
    ui.painter().circle_filled(rect.center(), 15.0, color);
    let initial = name
        .chars()
        .find(|character| !character.is_whitespace())
        .map(|character| character.to_uppercase().to_string())
        .unwrap_or_else(|| "•".to_owned());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        FontId::proportional(14.0),
        bg(),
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

fn kind_chip(ui: &mut egui::Ui, kind: &str) {
    egui::Frame::new()
        .fill(accent_tint())
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(short_kind(kind))
                    .color(muted())
                    .monospace()
                    .size(9.0),
            );
        });
}

fn short_kind(kind: &str) -> String {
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

/// A labeled field in a rounded card, with a copy action.
pub(super) fn detail_field(ui: &mut egui::Ui, label: &str, value: &str, copy: impl FnOnce()) {
    if value.is_empty() {
        return;
    }
    egui::Frame::new()
        .fill(surface())
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            field_label(ui, label);
            ui.horizontal(|ui| {
                ui.label(RichText::new(value).color(text()).monospace());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Copy").clicked() {
                        copy();
                    }
                });
            });
        });
    ui.add_space(6.0);
}

pub(super) fn field_label(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).color(muted()).monospace().size(10.0));
}

pub(super) fn section_label(ui: &mut egui::Ui, label: &str) {
    ui.label(
        RichText::new(label)
            .color(amber())
            .monospace()
            .size(11.0)
            .strong(),
    );
}

pub(super) fn strength_meter(ui: &mut egui::Ui, password: &str) {
    let strength = generator::strength(password);
    let color = match strength.score {
        0..=1 => red(),
        2 => amber(),
        3 => blue(),
        _ => green(),
    };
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
            .corner_radius(7),
    )
    .clicked()
}

pub(super) fn quiet_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(text()))
            .fill(surface())
            .corner_radius(7),
    )
    .clicked()
}

pub(super) fn status_pill(ui: &mut egui::Ui, label: &str, color: Color32) {
    egui::Frame::new()
        .fill(mix(surface(), color, 0.12))
        .corner_radius(99)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .color(color)
                    .monospace()
                    .size(9.0)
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

/// A small line of muted helper text.
pub(super) fn hint(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).color(faint()).monospace().size(10.0));
}

/// A small heading that names the active theme when one was detected.
pub(super) fn theme_hint() -> String {
    match theme_name() {
        Some(name) => format!("Omarchy · {name}"),
        None => "local-first vault".to_owned(),
    }
}
