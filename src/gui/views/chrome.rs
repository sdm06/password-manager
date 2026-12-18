//! Top header and bottom status bars.

use super::super::{
    icons::{self, Icon},
    theme,
    widgets::{hint, quiet_button, status_pill, theme_hint},
    PasswordManagerApp,
};
use eframe::egui::{self, Align, Layout, RichText};
use std::time::Instant;

impl PasswordManagerApp {
    pub(crate) fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            icons::wordmark(ui, 36.0);
            ui.add_space(9.0);
            ui.vertical(|ui| {
                let path = self.vault_path.display().to_string();
                ui.label(
                    RichText::new(vault_file_name(&self.vault_path))
                        .color(theme::text())
                        .size(14.5)
                        .strong(),
                )
                .on_hover_text(path);
                if self.vault.is_some() {
                    hint(
                        ui,
                        &format!("{} · {} entries", theme_hint(), self.entry_count()),
                    );
                } else {
                    hint(ui, &theme_hint());
                }
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.vault.is_some() {
                    if quiet_button(ui, "Lock") {
                        self.lock();
                    }
                    status_pill(ui, "UNLOCKED", theme::green());
                    if let Some(deadline) = self.clipboard_clear_at {
                        let remaining =
                            deadline.saturating_duration_since(Instant::now()).as_secs();
                        if remaining > 0 {
                            status_pill(
                                ui,
                                &format!(
                                    "CLIP {} · {remaining}s",
                                    self.clipboard_label.to_uppercase()
                                ),
                                theme::amber(),
                            );
                        }
                    }
                } else {
                    status_pill(ui, "LOCKED", theme::muted());
                }
            });
        });

        let rect = ui.max_rect();
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            egui::Stroke::new(1.0_f32, theme::border()),
        );
    }

    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        ui.horizontal(|ui| {
            if self.status.is_empty() {
                hint(
                    ui,
                    if width > 700.0 {
                        "Ctrl+N new  ·  Ctrl+F search  ·  Ctrl+G generator  ·  Ctrl+L lock"
                    } else {
                        "Ctrl+F search  ·  Ctrl+N new"
                    },
                );
            } else {
                self.status_line(ui);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if width > 900.0 {
                    hint(ui, "changes save automatically");
                }
                if width > 620.0 && self.vault.is_some() {
                    ui.add_space(8.0);
                    status_pill(
                        ui,
                        &format!("{} ENTRIES", self.entry_count()),
                        theme::blue(),
                    );
                }
                if width > 760.0 {
                    ui.add_space(8.0);
                    hint(ui, "Argon2id · XChaCha20-Poly1305");
                }
            });
        });

        let rect = ui.max_rect();
        ui.painter().hline(
            rect.x_range(),
            rect.top(),
            egui::Stroke::new(1.0_f32, theme::border()),
        );
    }

    fn entry_count(&self) -> usize {
        self.vault
            .as_ref()
            .map(|data| data.entries.len())
            .unwrap_or(0)
    }
}

fn vault_file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "vault.pm".to_owned())
}

/// An icon-only lock button used by the detail header.
pub(crate) fn lock_icon_button(ui: &mut egui::Ui) -> bool {
    icons::icon_button(ui, Icon::Lock, "Lock (Ctrl+L)")
}
