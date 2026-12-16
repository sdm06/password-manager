//! Top header and bottom status bars.

use super::super::{
    theme,
    widgets::{accent_button, hint, status_pill, theme_hint},
    PasswordManagerApp,
};
use eframe::egui::{self, RichText};
use std::time::Instant;

impl PasswordManagerApp {
    pub(crate) fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            egui::Frame::new()
                .fill(theme::surface())
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(9, 3))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("pm")
                            .color(theme::amber())
                            .monospace()
                            .size(18.0)
                            .strong(),
                    );
                });
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("PRIVATE BY DEFAULT")
                        .color(theme::text())
                        .monospace()
                        .size(10.0)
                        .strong(),
                );
                hint(ui, &theme_hint());
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.vault.is_some() {
                    if ui.button("Lock").clicked() {
                        self.lock();
                        self.status = "Vault locked".to_owned();
                    }
                    if accent_button(ui, "Save") {
                        self.save();
                    }
                    ui.add_space(4.0);
                    status_pill(ui, "UNLOCKED", theme::green());
                } else {
                    status_pill(ui, "LOCKED", theme::muted());
                }
                if let Some(deadline) = self.clipboard_clear_at {
                    let remaining = deadline.saturating_duration_since(Instant::now()).as_secs();
                    if remaining > 0 {
                        status_pill(
                            ui,
                            &format!("clip {} {remaining}s", self.clipboard_label),
                            theme::amber(),
                        );
                    }
                }
                let path = self.vault_path.display().to_string();
                ui.label(
                    RichText::new(short_path(&path))
                        .color(theme::faint())
                        .monospace()
                        .size(10.0),
                )
                .on_hover_text(path);
            });
        });
        let rect = ui.max_rect();
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            egui::Stroke::new(1.0_f32, theme::surface()),
        );
    }

    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.status.is_empty() {
                hint(
                    ui,
                    "Ctrl+N new  ·  Ctrl+F search  ·  Ctrl+S save  ·  Ctrl+L lock",
                );
            } else {
                ui.label(
                    RichText::new(&self.status)
                        .color(theme::muted())
                        .monospace()
                        .size(11.0),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                hint(ui, "Argon2id + XChaCha20-Poly1305");
                if let Some(data) = self.vault.as_ref() {
                    ui.add_space(10.0);
                    status_pill(
                        ui,
                        &format!("{} ENTRIES", data.entries.len()),
                        theme::blue(),
                    );
                }
            });
        });
    }
}

fn short_path(path: &str) -> String {
    let path = std::path::Path::new(path);
    let Some(name) = path.file_name() else {
        return path.display().to_string();
    };
    let parent = path
        .parent()
        .and_then(|parent| parent.file_name())
        .map(|parent| parent.to_string_lossy().into_owned());
    match parent {
        Some(parent) => format!("{parent}/{}", name.to_string_lossy()),
        None => name.to_string_lossy().into_owned(),
    }
}
