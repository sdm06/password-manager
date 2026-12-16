//! Modal dialogs for import/export, deletion, and password generation.

use super::{
    theme,
    widgets::{accent_button, field_label, strength_meter},
    PasswordManagerApp,
};
use crate::{
    generator,
    importers::{self, ImportFormat},
    paths,
};
use clap::ValueEnum;
use eframe::egui::{self, RichText};

impl PasswordManagerApp {
    pub(super) fn export_dialog(&mut self, ctx: &egui::Context) {
        egui::Window::new("Plaintext export")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new("This CSV contains unencrypted passwords and notes.")
                        .color(theme::red()),
                );
                ui.label(
                    RichText::new("Write it only to a trusted location and delete it afterward.")
                        .color(theme::muted()),
                );
                ui.label(
                    RichText::new(
                        "Spreadsheet apps may execute cells beginning with =, +, -, or @.",
                    )
                    .color(theme::amber()),
                );
                ui.add_space(12.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.export_path)
                        .hint_text("path for the new CSV file")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Export CSV") {
                        self.export();
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_export = false;
                    }
                });
            });
    }

    pub(super) fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some((_, name)) = self.confirm_delete.clone() else {
            return;
        };
        egui::Window::new("Delete entry")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new(format!("Delete {name:?} permanently?")).color(theme::text()),
                );
                ui.label(
                    RichText::new(
                        "This removes the entry from the encrypted vault and cannot be undone.",
                    )
                    .color(theme::muted()),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Delete permanently")
                                    .color(theme::bg())
                                    .strong(),
                            )
                            .fill(theme::red()),
                        )
                        .clicked()
                    {
                        self.perform_delete();
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_delete = None;
                    }
                });
            });
    }

    pub(super) fn import_dialog(&mut self, ctx: &egui::Context) {
        egui::Window::new("Import & export")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(500.0);
                field_label(ui, "SOURCE FILE OR PASS STORE DIRECTORY");
                ui.add(
                    egui::TextEdit::singleline(&mut self.import_path)
                        .hint_text("/path/to/export.csv, .kdbx, .1pux, or ~/.password-store")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(10.0);
                field_label(ui, "FORMAT");
                egui::ComboBox::from_id_salt("import_format")
                    .selected_text(self.import_format.label())
                    .width(300.0)
                    .show_ui(ui, |ui| {
                        for format in ImportFormat::value_variants() {
                            ui.selectable_value(&mut self.import_format, *format, format.label());
                        }
                    });
                let detected = if self.import_format == ImportFormat::Auto {
                    importers::detect_format(&paths::expand_tilde(&self.import_path))
                        .unwrap_or(ImportFormat::Auto)
                } else {
                    self.import_format
                };
                if detected != ImportFormat::Auto {
                    ui.label(
                        RichText::new(format!("detected: {}", detected.label()))
                            .color(theme::faint())
                            .monospace()
                            .size(10.0),
                    );
                }
                if detected == ImportFormat::KeePass {
                    ui.add_space(10.0);
                    field_label(ui, "KEEPASS DATABASE PASSWORD");
                    ui.add(
                        egui::TextEdit::singleline(&mut *self.import_password)
                            .password(true)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(10.0);
                    field_label(ui, "KEY FILE (OPTIONAL)");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.import_keyfile)
                            .desired_width(f32::INFINITY),
                    );
                }
                if !self.import_warnings.is_empty() {
                    ui.add_space(12.0);
                    for warning in &self.import_warnings {
                        ui.label(RichText::new(format!("warning: {warning}")).color(theme::amber()));
                    }
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Import") {
                        self.import();
                    }
                    if ui.button("Export CSV…").clicked() {
                        self.import_open = false;
                        self.confirm_export = true;
                    }
                    if ui.button("Close").clicked() {
                        self.import_open = false;
                        self.import_warnings.clear();
                    }
                });
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Supported: Proton Pass CSV, Bitwarden, LastPass, Chrome, 1Password CSV, KeePass CSV/XML/KDBX, 1Password 1PUX, and pass stores (gpg required).",
                    )
                    .color(theme::faint())
                    .size(10.0),
                );
            });
    }

    pub(super) fn generator_dialog(&mut self, ctx: &egui::Context) {
        egui::Window::new("Password generator")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(430.0);
                ui.add(
                    egui::Slider::new(
                        &mut self.generator_options.length,
                        generator::MIN_LENGTH..=generator::MAX_LENGTH,
                    )
                    .text("length"),
                );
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
                ui.add_space(10.0);
                ui.add(
                    egui::TextEdit::singleline(&mut *self.generated)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY),
                );
                if !self.generated.is_empty() {
                    strength_meter(ui, self.generated.as_str());
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Generate") {
                        self.generate_password();
                    }
                    if ui.button("Copy").clicked() {
                        let value = self.generated.clone();
                        self.copy_value(value.as_str(), "generated password");
                    }
                    if ui.button("Use for entry").clicked() {
                        self.form.password = self.generated.clone();
                        self.show_form_password = true;
                        self.generator_open = false;
                        if self.selected_id.is_some() && !self.editing {
                            self.editing = true;
                        }
                    }
                    if ui.button("Close").clicked() {
                        self.generator_open = false;
                    }
                });
            });
    }
}
