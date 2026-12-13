//! Small reusable egui widgets shared by the main views and dialogs.

use super::theme::{AMBER, BG, BLUE, GREEN, MUTED, RED, SURFACE, SURFACE_HI, TEXT};
use crate::generator;
use eframe::egui::{self, Color32, RichText, Stroke};

pub(super) fn entry_card(
    ui: &mut egui::Ui,
    selected: bool,
    name: &str,
    subtitle: &str,
) -> egui::Response {
    let fill = if selected { SURFACE_HI } else { SURFACE };
    let stroke = if selected {
        Stroke::new(1.0_f32, AMBER)
    } else {
        Stroke::new(1.0_f32, Color32::TRANSPARENT)
    };
    let response = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(name).color(TEXT).size(14.0));
            ui.label(RichText::new(subtitle).color(MUTED).monospace().size(10.0));
        })
        .response;
    ui.add_space(4.0);
    response.interact(egui::Sense::click())
}

pub(super) fn detail_field(ui: &mut egui::Ui, label: &str, value: &str, copy: impl FnOnce()) {
    if value.is_empty() {
        return;
    }
    ui.add_space(12.0);
    field_label(ui, label);
    ui.horizontal(|ui| {
        ui.label(RichText::new(value).color(TEXT).monospace());
        if ui.small_button("Copy").clicked() {
            copy();
        }
    });
}

pub(super) fn field_label(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).color(MUTED).monospace().size(10.0));
}

pub(super) fn strength_meter(ui: &mut egui::Ui, password: &str) {
    let strength = generator::strength(password);
    let color = match strength.score {
        0..=1 => RED,
        2 => AMBER,
        3 => BLUE,
        _ => GREEN,
    };
    ui.label(
        RichText::new(format!("{} · ~{} bits", strength.label, strength.bits))
            .color(color)
            .monospace()
            .size(10.0),
    );
}

pub(super) fn accent_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(label).color(BG).strong()).fill(AMBER))
        .clicked()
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
