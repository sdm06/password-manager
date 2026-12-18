//! Modal dialogs for import/export, deletion, and password generation.

use super::{
    icons::{self, Icon},
    theme,
    widgets::{
        accent_button, danger_button, divider, field_label, hint, notice, quiet_button,
        strength_meter,
    },
    PasswordManagerApp,
};
use crate::{
    generator,
    importers::{self, ImportFormat},
    paths,
};
use clap::ValueEnum;
use eframe::egui::{self, Align, Layout, RichText};

impl PasswordManagerApp {
    pub(super) fn export_dialog(&mut self, ctx: &egui::Context) {
        let mut close = false;
        egui::Window::new("export")
            .id(egui::Id::new("pm-export-dialog"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(theme::modal_frame())
            .show(ctx, |ui| {
                ui.set_width(460.0);
                close |= self.dialog_header(ui, Icon::Import, "Export a plaintext CSV");
                ui.add_space(10.0);
                notice(
                    ui,
                    Icon::Shield,
                    "This file contains unencrypted passwords and notes.",
                    theme::red(),
                );
                ui.add_space(8.0);
                notice(
                    ui,
                    Icon::Key,
                    "Spreadsheets may execute cells starting with =, +, -, or @.",
                    theme::amber(),
                );
                ui.add_space(14.0);
                field_label(ui, "DESTINATION");
                ui.add(
                    egui::TextEdit::singleline(&mut self.export_path)
                        .hint_text("path for the new CSV file")
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY),
                );
                hint(ui, "Delete the file as soon as you are done with it.");
                ui.add_space(16.0);
                divider(ui);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Export CSV") {
                        self.export();
                    }
                    if quiet_button(ui, "Cancel") {
                        close = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        hint(ui, "plaintext · unencrypted");
                    });
                });
            });
        if close {
            self.confirm_export = false;
        }
    }

    pub(super) fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some((_, name)) = self.confirm_delete.clone() else {
            return;
        };
        let mut close = false;
        egui::Window::new("delete")
            .id(egui::Id::new("pm-delete-dialog"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(theme::modal_frame())
            .show(ctx, |ui| {
                ui.set_width(420.0);
                close |= self.dialog_header(ui, Icon::Trash, "Delete this entry?");
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!("{name:?}"))
                        .color(theme::text())
                        .size(15.0)
                        .strong(),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "This removes the entry from the encrypted vault and cannot be undone.",
                    )
                    .color(theme::muted())
                    .size(12.0),
                );
                ui.add_space(16.0);
                divider(ui);
                ui.horizontal(|ui| {
                    if danger_button(ui, "Delete permanently") {
                        self.perform_delete();
                    }
                    if quiet_button(ui, "Cancel") {
                        close = true;
                    }
                });
            });
        if close {
            self.confirm_delete = None;
        }
    }

    pub(super) fn import_dialog(&mut self, ctx: &egui::Context) {
        let mut close = false;
        egui::Window::new("import")
            .id(egui::Id::new("pm-import-dialog"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(theme::modal_frame())
            .show(ctx, |ui| {
                ui.set_width(520.0);
                close |= self.dialog_header(ui, Icon::Import, "Import & export");
                ui.add_space(12.0);

                field_label(ui, "SOURCE FILE OR PASS STORE DIRECTORY");
                ui.add(
                    egui::TextEdit::singleline(&mut self.import_path)
                        .hint_text("/path/to/export.csv, .kdbx, .1pux, or ~/.password-store")
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(12.0);

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        field_label(ui, "FORMAT");
                        egui::ComboBox::from_id_salt("import_format")
                            .selected_text(self.import_format.label())
                            .width(220.0)
                            .show_ui(ui, |ui| {
                                for format in ImportFormat::value_variants() {
                                    ui.selectable_value(
                                        &mut self.import_format,
                                        *format,
                                        format.label(),
                                    );
                                }
                            });
                    });
                    ui.add_space(12.0);
                    if self.import_format == ImportFormat::Auto {
                        if let Ok(detected) =
                            importers::detect_format(&paths::expand_tilde(&self.import_path))
                        {
                            if detected != ImportFormat::Auto {
                                ui.vertical(|ui| {
                                    field_label(ui, "DETECTED");
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(detected.label())
                                            .color(theme::green())
                                            .size(12.0),
                                    );
                                });
                            }
                        }
                    }
                });

                let detected = if self.import_format == ImportFormat::Auto {
                    importers::detect_format(&paths::expand_tilde(&self.import_path))
                        .unwrap_or(ImportFormat::Auto)
                } else {
                    self.import_format
                };
                if detected == ImportFormat::KeePass {
                    ui.add_space(12.0);
                    field_label(ui, "KEEPASS DATABASE PASSWORD");
                    ui.add(
                        egui::TextEdit::singleline(&mut *self.import_password)
                            .password(true)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(12.0);
                    field_label(ui, "KEY FILE (OPTIONAL)");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.import_keyfile)
                            .hint_text("path to a .keyx or key file")
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                }

                if !self.import_warnings.is_empty() {
                    ui.add_space(12.0);
                    for warning in &self.import_warnings {
                        notice(ui, Icon::Shield, warning, theme::amber());
                        ui.add_space(4.0);
                    }
                }

                ui.add_space(16.0);
                divider(ui);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Import") {
                        self.import();
                    }
                    if quiet_button(ui, "Export CSV…") {
                        self.open_export();
                    }
                    if quiet_button(ui, "Close") {
                        close = true;
                    }
                });
                ui.add_space(12.0);
                notice(
                    ui,
                    Icon::Import,
                    "Proton Pass, Bitwarden, LastPass, Chrome, 1Password (CSV/1PUX), KeePass (CSV/XML/KDBX), and pass stores (gpg required).",
                    theme::blue(),
                );
            });
        if close {
            self.import_open = false;
            self.import_warnings.clear();
        }
    }

    pub(super) fn generator_dialog(&mut self, ctx: &egui::Context) {
        let mut close = false;
        egui::Window::new("generator")
            .id(egui::Id::new("pm-generator-dialog"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(theme::modal_frame())
            .show(ctx, |ui| {
                ui.set_width(440.0);
                close |= self.dialog_header(ui, Icon::Sparkles, "Password generator");
                ui.add_space(14.0);

                ui.add(
                    egui::Slider::new(
                        &mut self.generator_options.length,
                        generator::MIN_LENGTH..=generator::MAX_LENGTH,
                    )
                    .text("length"),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.generator_options.lowercase, "a-z");
                    ui.checkbox(&mut self.generator_options.uppercase, "A-Z");
                    ui.checkbox(&mut self.generator_options.digits, "0-9");
                    ui.checkbox(&mut self.generator_options.symbols, "symbols");
                });
                ui.checkbox(
                    &mut self.generator_options.avoid_ambiguous,
                    "avoid ambiguous characters (I l 1 O 0)",
                );
                ui.add_space(12.0);

                egui::Frame::new()
                    .fill(theme::bg())
                    .stroke(egui::Stroke::new(1.0_f32, theme::border()))
                    .corner_radius(9)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::TextEdit::singleline(&mut *self.generated)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                        if !self.generated.is_empty() {
                            ui.add_space(6.0);
                            strength_meter(ui, self.generated.as_str());
                        }
                    });

                ui.add_space(16.0);
                divider(ui);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Regenerate") {
                        self.generate_password();
                    }
                    if quiet_button(ui, "Copy") {
                        let value = self.generated.clone();
                        self.copy_value(value.as_str(), "generated password");
                    }
                    if quiet_button(ui, "Use for entry") {
                        self.use_generated_password();
                        close = true;
                    }
                    if quiet_button(ui, "Close") {
                        close = true;
                    }
                });
            });
        if close {
            self.generator_open = false;
        }
    }

    /// Draw a modal title row with a leading icon and a close button.
    /// Returns true when the close button was clicked.
    fn dialog_header(&self, ui: &mut egui::Ui, icon: Icon, title: &str) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            icons::badge(ui, icon, 32.0, theme::accent_tint(), theme::amber());
            ui.add_space(4.0);
            ui.label(
                RichText::new(title)
                    .color(theme::text())
                    .size(17.0)
                    .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = icons::icon_button(ui, Icon::X, "Close");
            });
        });
        close
    }
}
