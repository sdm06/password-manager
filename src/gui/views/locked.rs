//! Locked screen: unlock an existing vault or create a new one.

use super::super::{
    theme,
    widgets::{accent_button, field_label, hint, theme_hint},
    PasswordManagerApp,
};
use eframe::egui::{self, RichText, Stroke};
use zeroize::Zeroize;

impl PasswordManagerApp {
    pub(crate) fn locked_view(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.12).clamp(40.0, 110.0));
            egui::Frame::new()
                .fill(theme::surface())
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(14, 6))
                .show(ui, |ui| {
                    ui.set_width(26.0);
                    ui.label(
                        RichText::new("pm")
                            .color(theme::amber())
                            .monospace()
                            .size(20.0)
                            .strong(),
                    );
                });
            ui.add_space(14.0);
            ui.label(
                RichText::new("Your vault never leaves this device.")
                    .color(theme::text())
                    .size(26.0)
                    .strong(),
            );
            ui.add_space(6.0);
            hint(ui, &theme_hint());
            ui.add_space(26.0);
        });

        ui.vertical_centered(|ui| {
            egui::Frame::new()
                .fill(theme::panel())
                .stroke(Stroke::new(1.0_f32, theme::surface()))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(28, 24))
                .show(ui, |ui| {
                    ui.set_width(480.0);
                    field_label(ui, "VAULT FILE");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.unlock_path)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(16.0);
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
                        ui.add_space(16.0);
                        field_label(ui, "CONFIRM MASTER PASSWORD");
                        ui.add(
                            egui::TextEdit::singleline(&mut *self.confirm_password)
                                .password(true)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    }
                    ui.add_space(22.0);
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
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            hint(ui, "Enter to unlock");
                        });
                    });
                    if !self.status.is_empty() {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(&self.status)
                                .color(theme::amber())
                                .monospace()
                                .size(11.0),
                        );
                    }
                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(
                            "Master passwords are not recoverable. Keep an encrypted backup.",
                        )
                        .color(theme::muted())
                        .size(11.0),
                    );
                });
        });
    }
}
