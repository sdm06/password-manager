//! Entry list, detail view, and create/edit forms.

use super::super::{
    theme::{AMBER, BLUE, FAINT, RED, TEXT},
    widgets::{
        accent_button, detail_field, entry_card, field_label, short_id, short_value, strength_meter,
    },
    PasswordManagerApp,
};
use eframe::egui::{self, RichText};

impl PasswordManagerApp {
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("ENTRIES").color(AMBER).monospace().size(11.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if accent_button(ui, "+ New") {
                    self.start_new_entry();
                }
            });
        });
        ui.add_space(10.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("filter title, username, URL")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);

        let entries: Vec<(String, String, String, String)> = self
            .vault
            .as_ref()
            .map(|data| {
                data.search(&self.search)
                    .map(|entry| {
                        (
                            entry.id.clone(),
                            entry.name.clone(),
                            entry.username.clone(),
                            entry.kind.clone(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        if entries.is_empty() {
            ui.add_space(18.0);
            ui.label(
                RichText::new(if self.search.trim().is_empty() {
                    "Vault is empty.\nUse + New or Import to add entries."
                } else {
                    "No entries match this filter."
                })
                .color(FAINT)
                .monospace()
                .size(11.0),
            );
        }

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 54.0).max(80.0))
            .show(ui, |ui| {
                for (id, name, username, kind) in entries {
                    let selected = self.selected_id.as_deref() == Some(id.as_str());
                    let subtitle = if username.is_empty() {
                        kind
                    } else {
                        format!("{username}  ·  {kind}")
                    };
                    if entry_card(ui, selected, &name, &subtitle).clicked() {
                        self.select_entry(id);
                    }
                }
            });

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let import_export = ui.add(egui::Button::new(
                RichText::new("Import / Export").color(TEXT).size(12.0),
            ));
            if import_export.clicked() {
                self.import_open = true;
            }
        });
    }

    pub(crate) fn detail_panel(&mut self, ui: &mut egui::Ui) {
        if self.selected_id.is_none() {
            self.new_entry_form(ui);
        } else if self.editing {
            self.edit_form(ui);
        } else {
            self.entry_detail(ui);
        }
    }

    fn new_entry_form(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("NEW ENTRY")
                .color(AMBER)
                .monospace()
                .size(12.0),
        );
        ui.label(
            RichText::new("Stored encrypted in your local vault.")
                .color(FAINT)
                .monospace()
                .size(10.0),
        );
        ui.add_space(16.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.form_fields(ui, true);
                ui.add_space(18.0);
                if accent_button(ui, "Add to vault") {
                    self.add_entry();
                }
            });
    }

    fn edit_form(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("EDIT ENTRY")
                .color(AMBER)
                .monospace()
                .size(12.0),
        );
        ui.add_space(14.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.form_fields(ui, true);
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Save changes") {
                        self.save_edit();
                    }
                    if ui.button("Cancel").clicked() {
                        self.editing = false;
                        self.show_form_password = false;
                    }
                    if ui.button(RichText::new("Delete").color(RED)).clicked() {
                        self.request_delete();
                    }
                });
            });
    }

    fn form_fields(&mut self, ui: &mut egui::Ui, allow_generate: bool) {
        field_label(ui, "TITLE");
        ui.add(
            egui::TextEdit::singleline(&mut self.form.name)
                .hint_text("e.g. GitHub")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        field_label(ui, "TYPE");
        ui.add(
            egui::TextEdit::singleline(&mut self.form.kind)
                .hint_text("login")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        field_label(ui, "URL");
        ui.add(
            egui::TextEdit::singleline(&mut self.form.url)
                .hint_text("https://…")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        field_label(ui, "USERNAME");
        ui.add(egui::TextEdit::singleline(&mut self.form.username).desired_width(f32::INFINITY));
        ui.add_space(10.0);
        field_label(ui, "EMAIL");
        ui.add(egui::TextEdit::singleline(&mut self.form.email).desired_width(f32::INFINITY));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            field_label(ui, "PASSWORD");
            if allow_generate && ui.small_button("Generate").clicked() {
                self.generator_open = true;
            }
            if ui
                .small_button(if self.show_form_password {
                    "Hide"
                } else {
                    "Show"
                })
                .clicked()
            {
                self.show_form_password = !self.show_form_password;
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut *self.form.password)
                .password(!self.show_form_password)
                .font(egui::TextStyle::Monospace)
                .desired_width(f32::INFINITY),
        );
        if !self.form.password.is_empty() {
            strength_meter(ui, self.form.password.as_str());
        }
        ui.add_space(10.0);
        field_label(ui, "TOTP / OTPAUTH");
        ui.add(
            egui::TextEdit::singleline(&mut self.form.totp)
                .hint_text("otpauth://… (optional)")
                .font(egui::TextStyle::Monospace)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        field_label(ui, "NOTE");
        ui.add(
            egui::TextEdit::multiline(&mut self.form.note)
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
    }

    fn entry_detail(&mut self, ui: &mut egui::Ui) {
        let Some(entry) = self.selected_entry() else {
            self.selected_id = None;
            return;
        };
        let name = entry.name.clone();
        let kind = entry.kind.clone();
        let id = entry.id.clone();
        let url = entry.url.clone();
        let username = entry.username.clone();
        let email = entry.email.clone();
        let password = entry.password.clone();
        let totp = entry.totp.clone();
        let note = entry.note.clone();
        let modified = entry.modify_time.clone();
        let vault_name = entry.vault.clone();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(name).color(TEXT).size(26.0));
                ui.label(
                    RichText::new(format!("{}  ·  {}  ·  {}", kind, vault_name, short_id(&id)))
                        .color(FAINT)
                        .monospace()
                        .size(10.0),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.button("Edit").clicked() {
                    self.begin_edit();
                }
                if ui.button("Lock").clicked() {
                    self.lock();
                }
            });
        });
        ui.add_space(20.0);

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                detail_field(ui, "URL", &url, || self.copy_value(&url, "URL"));
                detail_field(ui, "USERNAME", &username, || {
                    self.copy_value(&username, "username")
                });
                detail_field(ui, "EMAIL", &email, || self.copy_value(&email, "email"));

                ui.add_space(14.0);
                field_label(ui, "PASSWORD");
                ui.horizontal(|ui| {
                    if self.revealed {
                        ui.label(RichText::new(&password).color(BLUE).monospace().size(15.0));
                    } else {
                        ui.label(
                            RichText::new("••••••••••••••••••••")
                                .color(BLUE)
                                .monospace(),
                        );
                    }
                    if ui
                        .small_button(if self.revealed { "Hide" } else { "Reveal" })
                        .clicked()
                    {
                        self.revealed = !self.revealed;
                    }
                    if ui.small_button("Copy").clicked() {
                        self.copy_value(&password, "password");
                    }
                    strength_meter(ui, &password);
                });

                if !totp.is_empty() {
                    ui.add_space(14.0);
                    field_label(ui, "TOTP");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(short_value(&totp)).color(TEXT).monospace());
                        if ui.small_button("Copy").clicked() {
                            self.copy_value(&totp, "TOTP");
                        }
                    });
                }

                if !note.is_empty() {
                    ui.add_space(14.0);
                    field_label(ui, "NOTE");
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new(&note).color(TEXT));
                        if ui.small_button("Copy").clicked() {
                            self.copy_value(&note, "note");
                        }
                    });
                }

                ui.add_space(22.0);
                ui.separator();
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Delete entry").clicked() {
                        self.request_delete();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !modified.is_empty() {
                            ui.label(
                                RichText::new(format!("modified {modified}"))
                                    .color(FAINT)
                                    .monospace()
                                    .size(10.0),
                            );
                        }
                    });
                });
            });
    }
}
