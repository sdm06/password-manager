//! Locked screen: unlock an existing vault or create a new one.

use super::super::{
    icons::{self, Icon},
    theme,
    widgets::{
        accent_button, divider, field_label, ghost_button, hint, notice, section_label,
        status_pill, theme_hint,
    },
    PasswordManagerApp,
};
use eframe::egui::{
    self, Align, CornerRadius, Layout, RichText, Stroke, TextEdit, TextStyle, Vec2,
};
use zeroize::Zeroize;

impl PasswordManagerApp {
    pub(crate) fn locked_view(&mut self, ui: &mut egui::Ui) {
        self.refresh_vault_meta();
        let rect = ui.max_rect();
        theme::paint_backdrop(ui.painter(), rect);
        let wide = rect.width() >= 960.0;
        let max_width: f32 = if wide { 980.0 } else { 540.0 };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space((rect.height() * 0.07).clamp(16.0, 58.0));
                    let width = max_width.min((ui.available_width() - 32.0).max(300.0));
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            if wide {
                                self.wide_card(ui, width);
                            } else {
                                self.narrow_card(ui);
                            }
                        },
                    );
                    ui.add_space(14.0);
                    hint(
                        ui,
                        &format!("{} · GPU · Argon2id + XChaCha20-Poly1305", theme_hint()),
                    );
                    ui.add_space(20.0);
                });
            });
    }

    fn wide_card(&mut self, ui: &mut egui::Ui, width: f32) {
        egui::Frame::new()
            .fill(theme::panel())
            .stroke(Stroke::new(1.0_f32, theme::border()))
            .corner_radius(CornerRadius::same(18))
            .shadow(theme::shadow())
            .show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let left = egui::Frame::new()
                        .fill(theme::mix(theme::panel(), theme::amber(), 0.045))
                        .corner_radius(CornerRadius {
                            nw: 17,
                            ne: 0,
                            sw: 17,
                            se: 0,
                        })
                        .inner_margin(egui::Margin::symmetric(34, 34))
                        .show(ui, |ui| {
                            ui.set_width(340.0);
                            ui.set_min_height(430.0);
                            ui.vertical(|ui| self.brand_column(ui));
                        });
                    ui.painter().vline(
                        left.response.rect.right(),
                        left.response.rect.y_range(),
                        Stroke::new(1.0_f32, theme::border()),
                    );
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(36, 32))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(500.0);
                                ui.set_min_height(430.0);
                                self.unlock_form(ui);
                            });
                        });
                });
            });
    }

    fn narrow_card(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(theme::panel())
            .stroke(Stroke::new(1.0_f32, theme::border()))
            .corner_radius(18)
            .shadow(theme::shadow())
            .inner_margin(egui::Margin::symmetric(26, 24))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    icons::wordmark(ui, 38.0);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("pm").color(theme::text()).size(17.0).strong());
                        hint(ui, "LOCAL-FIRST PASSWORD VAULT");
                    });
                });
                ui.add_space(18.0);
                self.unlock_form(ui);
            });
    }

    fn brand_column(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            icons::wordmark(ui, 44.0);
            ui.add_space(11.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("pm").color(theme::text()).size(18.0).strong());
                hint(ui, "PRIVATE BY DEFAULT");
            });
        });
        ui.add_space(30.0);
        ui.label(
            RichText::new("Your vault never leaves this device.")
                .color(theme::text())
                .size(29.0)
                .strong(),
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new("A local, encrypted password file. No account, no sync, no telemetry.")
                .color(theme::muted())
                .size(12.5),
        );
        ui.add_space(28.0);
        feature(
            ui,
            Icon::Lock,
            "Argon2id key derivation",
            "The master password never leaves this machine.",
        );
        feature(
            ui,
            Icon::Shield,
            "XChaCha20-Poly1305",
            "One authenticated, encrypted vault file.",
        );
        feature(
            ui,
            Icon::Key,
            "No account or sync",
            "Back up the file yourself; nothing is uploaded.",
        );
        ui.add_space(10.0);
        divider(ui);
        ui.add_space(2.0);
        hint(ui, &theme_hint());
    }

    fn unlock_form(&mut self, ui: &mut egui::Ui) {
        let creating = self.creating_new;
        section_label(ui, if creating { "CREATE VAULT" } else { "UNLOCK" });
        ui.add_space(6.0);
        ui.label(
            RichText::new(if creating {
                "Start a new vault"
            } else {
                "Welcome back"
            })
            .color(theme::text())
            .size(24.0)
            .strong(),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(if creating {
                "Choose a master password. It cannot be recovered."
            } else {
                "Enter your master password to decrypt the vault on this device."
            })
            .color(theme::muted())
            .size(12.0),
        );
        ui.add_space(22.0);

        ui.horizontal(|ui| {
            field_label(ui, "VAULT FILE");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.vault_meta_pill(ui);
            });
        });
        ui.add(
            TextEdit::singleline(&mut self.unlock_path)
                .font(TextStyle::Monospace)
                .hint_text("path to a .pm vault")
                .desired_width(f32::INFINITY),
        );
        if self.creating_new && self.vault_meta.is_some() {
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "A vault already exists here. Unlock it, or choose a different path.",
                )
                .color(theme::amber())
                .size(10.5),
            );
        } else if let Some(meta) = &self.vault_meta {
            if meta.permissions_restricted == Some(false) {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("This file is readable by other users. Run chmod 600.")
                        .color(theme::red())
                        .size(10.5),
                );
            }
        }
        ui.add_space(14.0);

        ui.horizontal(|ui| {
            field_label(ui, "MASTER PASSWORD");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon, tooltip) = if self.show_master_password {
                    (Icon::EyeOff, "Hide master password")
                } else {
                    (Icon::Eye, "Show master password")
                };
                if icons::icon_button(ui, icon, tooltip) {
                    self.show_master_password = !self.show_master_password;
                }
            });
        });
        let password = ui.add(
            TextEdit::singleline(&mut *self.master_password)
                .password(!self.show_master_password)
                .hint_text(if creating {
                    "at least 12 characters"
                } else {
                    "master password"
                })
                .font(TextStyle::Monospace)
                .desired_width(f32::INFINITY),
        );
        if self.focus_password {
            password.request_focus();
            self.focus_password = false;
        }

        if creating {
            ui.add_space(14.0);
            field_label(ui, "CONFIRM MASTER PASSWORD");
            ui.add(
                TextEdit::singleline(&mut *self.confirm_password)
                    .password(!self.show_master_password)
                    .hint_text("repeat the master password")
                    .font(TextStyle::Monospace)
                    .desired_width(f32::INFINITY),
            );
        }

        ui.add_space(20.0);
        let mut submit = false;
        if self.unlocking() {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0).color(theme::amber()));
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Deriving the key on this device…")
                        .color(theme::muted())
                        .monospace()
                        .size(11.5),
                );
            });
        } else {
            ui.horizontal(|ui| {
                submit = accent_button(ui, if creating { "Create vault" } else { "Unlock" });
                if creating {
                    ui.add_space(6.0);
                    if ghost_button(ui, "Cancel") {
                        self.creating_new = false;
                        self.confirm_password.zeroize();
                        self.status.clear();
                        self.focus_password = true;
                    }
                } else {
                    ui.add_space(6.0);
                    if ghost_button(ui, "Create a new vault") {
                        self.creating_new = true;
                        self.status.clear();
                        self.focus_password = true;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    hint(ui, "Enter ↵");
                });
            });
        }

        let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
        if (submit || enter) && !self.unlocking() {
            self.unlock(creating);
        }

        if !self.status.is_empty() {
            ui.add_space(12.0);
            self.status_line(ui);
        }

        ui.add_space(18.0);
        divider(ui);
        ui.add_space(6.0);
        notice(
            ui,
            Icon::Shield,
            "Master passwords are not recoverable. Keep an encrypted backup of the vault file.",
            theme::amber(),
        );
    }

    fn vault_meta_pill(&self, ui: &mut egui::Ui) {
        if let Some(meta) = &self.vault_meta {
            let mode = meta
                .unix_mode
                .map(|mode| format!("{mode:03o}"))
                .unwrap_or_else(|| "—".to_owned());
            if self.creating_new {
                // Refuse-to-overwrite is enforced by the vault layer; make it
                // obvious before the user types a password.
                status_pill(ui, &format!("EXISTS · v{}", meta.version), theme::amber());
                return;
            }
            let color = if meta.permissions_restricted == Some(false) {
                theme::red()
            } else {
                theme::green()
            };
            status_pill(ui, &format!("v{} · {mode}", meta.version), color);
        } else if self.vault_meta_missing {
            status_pill(
                ui,
                if self.creating_new {
                    "NEW FILE"
                } else {
                    "MISSING"
                },
                theme::amber(),
            );
        } else {
            status_pill(ui, "UNREADABLE", theme::red());
        }
    }
}

fn feature(ui: &mut egui::Ui, icon: Icon, title: &str, body: &str) {
    ui.horizontal(|ui| {
        icons::badge(ui, icon, 30.0, theme::accent_tint(), theme::amber());
        ui.add_space(2.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(title)
                    .color(theme::text())
                    .size(12.5)
                    .strong(),
            );
            ui.label(RichText::new(body).color(theme::faint()).size(11.0));
        });
    });
    ui.add_space(12.0);
}
