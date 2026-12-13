//! Locked screen: unlock an existing vault or create a new one.

use super::super::{
    theme::{AMBER, MUTED, PANEL, SURFACE, TEXT},
    widgets::{accent_button, field_label},
    PasswordManagerApp,
};
use eframe::egui::{self, RichText, Stroke};
use zeroize::Zeroize;

impl PasswordManagerApp {
    pub(crate) fn locked_view(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(70.0);
            ui.label(
                RichText::new(">_  PRIVATE BY DEFAULT")
                    .color(AMBER)
                    .monospace()
                    .size(13.0),
            );
            ui.add_space(10.0);
            ui.label(
                RichText::new("Your vault never leaves this device.")
                    .color(TEXT)
                    .size(24.0),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Unlock with your master password to continue.")
                    .color(MUTED)
                    .size(13.0),
            );
            ui.add_space(34.0);
        });

        ui.vertical_centered(|ui| {
            egui::Frame::new()
                .fill(PANEL)
                .stroke(Stroke::new(1.0_f32, SURFACE))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(26, 22))
                .show(ui, |ui| {
                    ui.set_width(470.0);
                    field_label(ui, "VAULT FILE");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.unlock_path)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(14.0);
                    field_label(ui, "MASTER PASSWORD");
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut *self.master_password)
                            .password(true)
                            .hint_text(if self.creating_new {
                                "choose a strong master password"
                            } else {
                                "master password"
                            })
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                    if self.creating_new {
                        ui.add_space(14.0);
                        field_label(ui, "CONFIRM MASTER PASSWORD");
                        ui.add(
                            egui::TextEdit::singleline(&mut *self.confirm_password)
                                .password(true)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    }
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        let submit = if self.creating_new {
                            accent_button(ui, "Create vault")
                        } else {
                            accent_button(ui, "Unlock")
                        };
                        if submit
                            || (response.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                        {
                            self.unlock(self.creating_new);
                        }
                        if self.creating_new {
                            if ui.button("Cancel").clicked() {
                                self.creating_new = false;
                                self.confirm_password.zeroize();
                            }
                        } else if ui.button("Create new vault").clicked() {
                            self.creating_new = true;
                            self.status.clear();
                        }
                    });
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(
                            "Master passwords are not recoverable. Keep an encrypted backup.",
                        )
                        .color(MUTED)
                        .size(11.0),
                    );
                });
        });
    }
}
