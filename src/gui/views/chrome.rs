//! Top header and bottom status bars.

use super::super::{
    theme::{AMBER, FAINT, MUTED},
    widgets::accent_button,
    PasswordManagerApp,
};
use eframe::egui::{self, RichText};
use std::time::Instant;

impl PasswordManagerApp {
    pub(crate) fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(">_")
                    .color(FAINT)
                    .monospace()
                    .size(22.0)
                    .strong(),
            );
            ui.label(
                RichText::new("pm")
                    .color(AMBER)
                    .monospace()
                    .size(22.0)
                    .strong(),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("local-first vault")
                    .color(MUTED)
                    .monospace()
                    .size(11.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.vault.is_some() {
                    if ui.button("Lock").clicked() {
                        self.lock();
                    }
                    if accent_button(ui, "Save") {
                        self.save();
                    }
                    ui.add_space(12.0);
                }
                if let Some(deadline) = self.clipboard_clear_at {
                    let remaining = deadline.saturating_duration_since(Instant::now()).as_secs();
                    if remaining > 0 {
                        ui.label(
                            RichText::new(format!("clip {remaining}s"))
                                .color(AMBER)
                                .monospace()
                                .size(11.0),
                        );
                    }
                }
                ui.label(
                    RichText::new(self.vault_path.display().to_string())
                        .color(FAINT)
                        .monospace()
                        .size(10.0),
                );
            });
        });
    }

    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.status.is_empty() {
                ui.label(
                    RichText::new("Argon2id + XChaCha20-Poly1305 · vault stays on this device")
                        .color(FAINT)
                        .monospace()
                        .size(10.0),
                );
            } else {
                ui.label(
                    RichText::new(&self.status)
                        .color(MUTED)
                        .monospace()
                        .size(11.0),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(data) = self.vault.as_ref() {
                    ui.label(
                        RichText::new(format!("{} entries", data.entries.len()))
                            .color(FAINT)
                            .monospace()
                            .size(10.0),
                    );
                }
            });
        });
    }
}
