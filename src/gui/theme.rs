//! Color palette and egui theme setup.

use eframe::egui::{self, Color32, Stroke};

pub(super) const BG: Color32 = Color32::from_rgb(11, 15, 21);
pub(super) const PANEL: Color32 = Color32::from_rgb(17, 23, 32);
pub(super) const SURFACE: Color32 = Color32::from_rgb(26, 35, 48);
pub(super) const SURFACE_HI: Color32 = Color32::from_rgb(36, 47, 63);
pub(super) const TEXT: Color32 = Color32::from_rgb(220, 226, 234);
pub(super) const MUTED: Color32 = Color32::from_rgb(132, 145, 163);
pub(super) const FAINT: Color32 = Color32::from_rgb(74, 86, 102);
pub(super) const AMBER: Color32 = Color32::from_rgb(226, 176, 96);
pub(super) const BLUE: Color32 = Color32::from_rgb(125, 184, 214);
pub(super) const RED: Color32 = Color32::from_rgb(214, 122, 122);
pub(super) const GREEN: Color32 = Color32::from_rgb(126, 196, 148);

pub(super) fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = PANEL;
    visuals.code_bg_color = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = Color32::from_rgb(67, 55, 39);
    visuals.selection.stroke = Stroke::new(1.0_f32, AMBER);
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, SURFACE);
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, PANEL);
    visuals.widgets.hovered.bg_fill = SURFACE_HI;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, FAINT);
    visuals.widgets.active.bg_fill = Color32::from_rgb(67, 55, 39);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, AMBER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, AMBER);
    visuals.window_stroke = Stroke::new(1.0_f32, SURFACE);
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    ctx.set_style(style);
}
