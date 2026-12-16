//! Entry list, detail view, and create/edit forms.

use super::super::{
    theme,
    widgets::{
        accent_button, detail_field, entry_card, field_label, hint, quiet_button, section_label,
        short_id, short_value, status_pill, strength_meter,
    },
    PasswordManagerApp, REVEAL_SECONDS,
};
use eframe::egui::{self, RichText};
use std::time::{Duration, Instant};

impl PasswordManagerApp {
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            section_label(ui, "VAULT");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if accent_button(ui, "+ New") {
                    self.start_new_entry();
                }
            });
        });
        ui.add_space(6.0);
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .id_salt("vault-search")
                .hint_text("filter title, username, URL")
                .desired_width(f32::INFINITY),
        );
        if self.search_focus {
            search.request_focus();
            self.search_focus = false;
        }
        ui.add_space(8.0);

        let total = self
            .vault
            .as_ref()
            .map(|data| data.entries.len())
            .unwrap_or(0);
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
                .color(theme::faint())
                .monospace()
                .size(11.0),
            );
        } else if !self.search.trim().is_empty() {
            hint(ui, &format!("{} of {total} entries", entries.len()));
        } else {
            hint(ui, &format!("{total} entries"));
        }

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 54.0).max(80.0))
            .show(ui, |ui| {
                for (id, name, username, kind) in entries {
                    let selected = self.selected_id.as_deref() == Some(id.as_str());
                    let subtitle = if username.is_empty() {
                        kind.clone()
                    } else {
                        format!("{username}  ·  {kind}")
                    };
                    if entry_card(ui, selected, &name, &subtitle, &kind).clicked() {
                        self.select_entry(id);
                    }
                }
            });

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                if quiet_button(ui, "Import / Export") {
                    self.import_open = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    hint(ui, "Ctrl+F");
                });
            });
        });
    }

    pub(crate) fn detail_panel(&mut self, ui: &mut egui::Ui) {
        if self.composing {
            self.new_entry_form(ui);
        } else if self.editing {
            self.edit_form(ui);
        } else if self.selected_id.is_some() {
            self.entry_detail(ui);
        } else {
            self.welcome(ui);
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        let count = self
            .vault
            .as_ref()
            .map(|data| data.entries.len())
            .unwrap_or(0);
        ui.add_space(44.0);
        ui.vertical_centered(|ui| {
            egui::Frame::new()
                .fill(theme::surface())
                .corner_radius(14)
                .inner_margin(egui::Margin::symmetric(18, 10))
                .show(ui, |ui| {
                    ui.set_width(30.0);
                    ui.label(
                        RichText::new("pm")
                            .color(theme::amber())
                            .monospace()
                            .size(24.0)
                            .strong(),
                    );
                });
            ui.add_space(14.0);
            ui.label(
                RichText::new("Your vault is unlocked")
                    .color(theme::text())
                    .size(24.0)
                    .strong(),
            );
            ui.add_space(4.0);
            hint(
                ui,
                if count == 0 {
                    "Start with a new entry, or import an existing export."
                } else {
                    "Choose an entry on the left, or add a new one."
                },
            );
            ui.add_space(24.0);
            ui.horizontal(|ui| {
                let width = ui.available_width();
                ui.add_space((width * 0.5 - 190.0).max(0.0));
                if accent_button(ui, "+ New entry") {
                    self.start_new_entry();
                }
                if quiet_button(ui, "Open generator") {
                    self.generator_open = true;
                }
                if quiet_button(ui, "Import / Export") {
                    self.import_open = true;
                }
            });
            ui.add_space(26.0);
            status_pill(ui, &format!("{count} ENTRIES"), theme::blue());
            ui.add_space(20.0);
            hint(
                ui,
                "Ctrl+N new  ·  Ctrl+F search  ·  Ctrl+S save  ·  Ctrl+L lock",
            );
        });
    }

    fn new_entry_form(&mut self, ui: &mut egui::Ui) {
        section_label(ui, "NEW ENTRY");
        hint(ui, "Stored encrypted in your local vault.");
        ui.add_space(14.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.form_fields(ui, true);
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Add to vault") {
                        self.add_entry();
                    }
                    if ui.button("Cancel").clicked() {
                        self.composing = false;
                        self.form.clear();
                    }
                });
            });
    }

    fn edit_form(&mut self, ui: &mut egui::Ui) {
        section_label(ui, "EDIT ENTRY");
        ui.add_space(12.0);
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
                    if ui
                        .button(RichText::new("Delete").color(theme::red()))
                        .clicked()
                    {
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
                ui.label(
                    RichText::new(if name.trim().is_empty() {
                        "Untitled entry"
                    } else {
                        &name
                    })
                    .color(theme::text())
                    .size(27.0)
                    .strong(),
                );
                ui.label(
                    RichText::new(format!("{}  ·  {}  ·  {}", kind, vault_name, short_id(&id)))
                        .color(theme::faint())
                        .monospace()
                        .size(10.0),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if accent_button(ui, "Copy password") {
                    self.copy_value(&password, "password");
                }
                if ui.button("Edit").clicked() {
                    self.begin_edit();
                }
                if ui.button("Lock").clicked() {
                    self.lock();
                    self.status = "Vault locked".to_owned();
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

                ui.add_space(8.0);
                egui::Frame::new()
                    .fill(theme::surface())
                    .corner_radius(9)
                    .inner_margin(egui::Margin::symmetric(14, 11))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            field_label(ui, "PASSWORD");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Copy").clicked() {
                                        self.copy_value(&password, "password");
                                    }
                                    if ui
                                        .small_button(if self.revealed { "Hide" } else { "Reveal" })
                                        .clicked()
                                    {
                                        self.revealed = !self.revealed;
                                        self.reveal_until = self.revealed.then(|| {
                                            Instant::now() + Duration::from_secs(REVEAL_SECONDS)
                                        });
                                    }
                                },
                            );
                        });
                        if self.revealed {
                            ui.label(
                                RichText::new(if password.is_empty() {
                                    "—"
                                } else {
                                    &password
                                })
                                .color(theme::blue())
                                .monospace()
                                .size(17.0),
                            );
                        } else {
                            ui.label(
                                RichText::new(if password.is_empty() {
                                    "no password stored"
                                } else {
                                    "••••••••••••••••••••"
                                })
                                .color(theme::blue())
                                .monospace()
                                .size(if password.is_empty() { 11.0 } else { 15.0 }),
                            );
                        }
                        if !password.is_empty() {
                            strength_meter(ui, &password);
                        }
                        if self.revealed {
                            hint(ui, &format!("hidden again after {REVEAL_SECONDS}s"));
                        }
                    });

                if !totp.is_empty() {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(theme::surface())
                        .corner_radius(9)
                        .inner_margin(egui::Margin::symmetric(14, 11))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                field_label(ui, "TOTP");
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Copy").clicked() {
                                            self.copy_value(&totp, "TOTP");
                                        }
                                    },
                                );
                            });
                            ui.label(
                                RichText::new(short_value(&totp))
                                    .color(theme::text())
                                    .monospace(),
                            );
                        });
                }

                if !note.is_empty() {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(theme::surface())
                        .corner_radius(9)
                        .inner_margin(egui::Margin::symmetric(14, 11))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                field_label(ui, "NOTE");
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Copy").clicked() {
                                            self.copy_value(&note, "note");
                                        }
                                    },
                                );
                            });
                            ui.label(RichText::new(&note).color(theme::text()));
                        });
                }

                ui.add_space(22.0);
                ui.separator();
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(
                            RichText::new("Delete entry").color(theme::red()),
                        ))
                        .clicked()
                    {
                        self.request_delete();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !modified.is_empty() {
                            hint(ui, &format!("modified {modified}"));
                        }
                    });
                });
            });
    }
}
