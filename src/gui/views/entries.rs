//! Entry list, detail view, and create/edit forms.

use super::super::{
    icons::{self, Icon},
    theme,
    widgets::{
        accent_button, danger_button, divider, empty_state, entry_card, field_card, field_label,
        ghost_button, hint, monogram, quiet_button, section_label, short_id, short_value,
        status_pill, strength_meter, success_pill, timestamp,
    },
    PasswordManagerApp, REVEAL_SECONDS,
};
use super::chrome::lock_icon_button;
use eframe::egui::{self, Align, Label, Layout, RichText, TextEdit, TextStyle, Vec2};
use std::time::{Duration, Instant};

impl PasswordManagerApp {
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            section_label(ui, "VAULT");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, "+ New") {
                    self.start_new_entry();
                }
            });
        });
        ui.add_space(10.0);
        let search = ui.add(
            TextEdit::singleline(&mut self.search)
                .id_salt("vault-search")
                .hint_text("Search title, username, URL…")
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
                        let subtitle = if entry.username.trim().is_empty() {
                            if entry.url.trim().is_empty() {
                                entry.kind.clone()
                            } else {
                                entry.url.clone()
                            }
                        } else if entry.url.trim().is_empty() {
                            entry.username.clone()
                        } else {
                            format!("{}  ·  {}", entry.username, entry.url)
                        };
                        (
                            entry.id.clone(),
                            entry.name.clone(),
                            subtitle,
                            entry.kind.clone(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        ui.horizontal(|ui| {
            if entries.len() == total {
                hint(ui, &format!("{total} entries"));
            } else {
                hint(ui, &format!("{} of {total} entries", entries.len()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.search.is_empty() {
                    hint(ui, "Ctrl+F");
                } else if ghost_button(ui, "Clear") {
                    self.search.clear();
                    self.search_focus = true;
                }
            });
        });
        ui.add_space(6.0);

        let footer_height = 46.0;
        let available = ui.available_height();
        let list_height = (available - footer_height).max(90.0);
        let rect_before = ui.max_rect();
        eprintln!("DBG avail={available:.1} list={list_height:.1} max_rect={rect_before:?} cursor={:?}", ui.next_widget_position());
        let inner = ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), list_height),
            Layout::top_down(Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        eprintln!("DBG scrollclip={:?} max_rect={:?} cursor={:?}", ui.clip_rect(), ui.max_rect(), ui.next_widget_position());
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(egui::pos2(20.0, 470.0), egui::vec2(200.0, 8.0)),
                            0,
                            egui::Color32::RED,
                        );
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(egui::pos2(20.0, 510.0), egui::vec2(200.0, 8.0)),
                            0,
                            egui::Color32::BLUE,
                        );
                        if entries.is_empty() {
                            if self.search.trim().is_empty() {
                                empty_state(
                                    ui,
                                    Icon::Key,
                                    "No entries yet",
                                    "Create one or import an export.",
                                );
                            } else {
                                empty_state(
                                    ui,
                                    Icon::Search,
                                    "No matches",
                                    "Try a different title, user, or URL.",
                                );
                            }
                        } else {
                            for (id, name, subtitle, kind) in entries {
                                let selected = self.selected_id.as_deref() == Some(id.as_str());
                                if entry_card(ui, selected, &name, &subtitle, &kind).clicked() {
                                    self.select_entry(id);
                                }
                            }
                        }
                    });
            },
        );
        eprintln!("DBG child={:?} cursor_after={:?}", inner.response.rect, ui.next_widget_position());

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if quiet_button(ui, "Import / Export") {
                self.open_import();
            }
            if icons::icon_button(ui, Icon::Sparkles, "Password generator (Ctrl+G)") {
                self.open_generator();
            }
        });
    }

    pub(crate) fn detail_panel(&mut self, ui: &mut egui::Ui) {
        if self.composing {
            self.entry_form(ui, false);
        } else if self.editing {
            self.entry_form(ui, true);
        } else if self.selected_entry().is_some() {
            self.entry_detail(ui);
        } else {
            self.selected_id = None;
            self.welcome(ui);
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        let count = self
            .vault
            .as_ref()
            .map(|data| data.entries.len())
            .unwrap_or(0);
        ui.vertical_centered(|ui| {
            ui.add_space(52.0);
            icons::badge(ui, Icon::Key, 64.0, theme::accent_tint(), theme::amber());
            ui.add_space(18.0);
            ui.label(
                RichText::new(if count == 0 {
                    "Your vault is ready"
                } else {
                    "Pick an entry"
                })
                .color(theme::text())
                .size(24.0)
                .strong(),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(if count == 0 {
                    "Add your first password, or import an existing export."
                } else {
                    "Choose an entry on the left, or start a new one."
                })
                .color(theme::muted())
                .size(12.5),
            );
            ui.add_space(22.0);
            ui.horizontal(|ui| {
                if accent_button(ui, "+ New entry") {
                    self.start_new_entry();
                }
                if quiet_button(ui, "Generator") {
                    self.open_generator();
                }
                if quiet_button(ui, "Import / Export") {
                    self.open_import();
                }
            });
            ui.add_space(24.0);
            ui.horizontal(|ui| {
                success_pill(ui, &format!("{count} ENTRIES · ENCRYPTED"));
            });
            ui.add_space(10.0);
            hint(ui, "Ctrl+N new  ·  Ctrl+F search  ·  Ctrl+G generator");
        });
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
        let created = entry.create_time.clone();
        let modified = entry.modify_time.clone();
        let vault_name = entry.vault.clone();

        ui.horizontal(|ui| {
            monogram(ui, &name, 54.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(if name.trim().is_empty() {
                        "Untitled entry"
                    } else {
                        &name
                    })
                    .color(theme::text())
                    .size(26.0)
                    .strong(),
                );
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    if !kind.trim().is_empty() {
                        status_pill(ui, &kind.to_uppercase(), theme::amber());
                    }
                    hint(
                        ui,
                        &format!(
                            "{}  ·  {}  ·  {}",
                            vault_name,
                            short_id(&id),
                            short_kind_hint(&kind)
                        ),
                    );
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, "Copy password") {
                    self.copy_value(&password, "password");
                }
                if quiet_button(ui, "Edit") {
                    self.begin_edit();
                }
                if icons::icon_button(ui, Icon::Trash, "Delete entry") {
                    self.request_delete();
                }
                lock_icon_button(ui);
            });
        });
        ui.add_space(20.0);

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.password_card(ui, &password);
                field_card(ui, "URL", &url, || self.copy_value(&url, "URL"));
                field_card(ui, "USERNAME", &username, || {
                    self.copy_value(&username, "username")
                });
                field_card(ui, "EMAIL", &email, || self.copy_value(&email, "email"));
                if !totp.is_empty() {
                    field_card(ui, "TOTP", &short_value(&totp), || {
                        self.copy_value(&totp, "TOTP")
                    });
                }
                if !note.is_empty() {
                    let mut copy_note = false;
                    theme::card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            field_label(ui, "NOTE");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                copy_note = icons::icon_button(ui, Icon::Copy, "Copy note");
                            });
                        });
                        ui.add_space(4.0);
                        ui.add(
                            Label::new(RichText::new(&note).color(theme::text()).size(12.5))
                                .selectable(true),
                        );
                    });
                    if copy_note {
                        self.copy_value(&note, "note");
                    }
                    ui.add_space(7.0);
                }

                ui.add_space(10.0);
                divider(ui);
                ui.horizontal(|ui| {
                    if danger_button(ui, "Delete entry") {
                        self.request_delete();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !modified.is_empty() {
                            hint(ui, &format!("modified {}", timestamp(&modified)));
                        }
                        if !created.is_empty() {
                            hint(ui, &format!("created {}", timestamp(&created)));
                        }
                    });
                });
            });
    }

    fn password_card(&mut self, ui: &mut egui::Ui, password: &str) {
        let mut copy = false;
        let mut toggle = false;
        egui::Frame::new()
            .fill(theme::surface())
            .stroke(egui::Stroke::new(1.0_f32, theme::border()))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    field_label(ui, "PASSWORD");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::icon_button(ui, Icon::Copy, "Copy password") {
                            copy = true;
                        }
                        let (icon, tooltip) = if self.revealed {
                            (Icon::EyeOff, "Hide password")
                        } else {
                            (Icon::Eye, "Reveal password")
                        };
                        if icons::icon_button(ui, icon, tooltip) {
                            toggle = true;
                        }
                    });
                });
                ui.add_space(6.0);
                if self.revealed {
                    ui.add(
                        Label::new(
                            RichText::new(if password.is_empty() {
                                "No password stored"
                            } else {
                                password
                            })
                            .color(theme::blue())
                            .monospace()
                            .size(18.0),
                        )
                        .selectable(true),
                    );
                } else if password.is_empty() {
                    ui.label(
                        RichText::new("No password stored")
                            .color(theme::faint())
                            .monospace()
                            .size(12.0),
                    );
                } else {
                    ui.label(
                        RichText::new("••••••••••••••••")
                            .color(theme::blue())
                            .monospace()
                            .size(18.0),
                    );
                }
                if !password.is_empty() {
                    ui.add_space(8.0);
                    strength_meter(ui, password);
                }
                if self.revealed {
                    if let Some(deadline) = self.reveal_until {
                        let remaining =
                            deadline.saturating_duration_since(Instant::now()).as_secs();
                        hint(ui, &format!("hidden again in {remaining}s"));
                    }
                }
            });
        if copy {
            self.copy_value(password, "password");
        }
        if toggle {
            self.toggle_reveal();
        }
        ui.add_space(9.0);
    }

    fn toggle_reveal(&mut self) {
        self.revealed = !self.revealed;
        self.reveal_until = self
            .revealed
            .then(|| Instant::now() + Duration::from_secs(REVEAL_SECONDS));
    }

    fn entry_form(&mut self, ui: &mut egui::Ui, editing: bool) {
        section_label(ui, if editing { "EDIT ENTRY" } else { "NEW ENTRY" });
        ui.add_space(6.0);
        ui.label(
            RichText::new(if editing {
                "Edit entry"
            } else {
                "Add an entry"
            })
            .color(theme::text())
            .size(24.0)
            .strong(),
        );
        ui.add_space(4.0);
        hint(ui, "Stored encrypted in your local vault.");
        ui.add_space(18.0);

        let scroll_height = (ui.available_height() - 56.0).max(120.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(scroll_height)
            .show(ui, |ui| {
                self.form_fields(ui);
                ui.add_space(4.0);
            });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if accent_button(
                ui,
                if editing {
                    "Save changes"
                } else {
                    "Add to vault"
                },
            ) {
                if editing {
                    self.save_edit();
                } else {
                    self.add_entry();
                }
            }
            if quiet_button(ui, "Cancel") {
                if editing {
                    self.editing = false;
                } else {
                    self.composing = false;
                }
                self.form.clear();
                self.show_form_password = false;
                self.focus_title = false;
            }
            if editing {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if danger_button(ui, "Delete") {
                        self.request_delete();
                    }
                });
            }
        });
    }

    fn form_fields(&mut self, ui: &mut egui::Ui) {
        field_label(ui, "TITLE");
        let title = ui.add(
            TextEdit::singleline(&mut self.form.name)
                .hint_text("e.g. GitHub")
                .desired_width(f32::INFINITY),
        );
        if self.focus_title {
            title.request_focus();
            self.focus_title = false;
        }
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            let total = ui.available_width();
            let type_width = 170.0;
            ui.allocate_ui_with_layout(
                Vec2::new(type_width, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    field_label(ui, "TYPE");
                    ui.add(
                        TextEdit::singleline(&mut self.form.kind)
                            .hint_text("login")
                            .desired_width(f32::INFINITY),
                    );
                },
            );
            ui.add_space(2.0);
            ui.allocate_ui_with_layout(
                Vec2::new((total - type_width - 14.0).max(120.0), 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    field_label(ui, "URL");
                    ui.add(
                        TextEdit::singleline(&mut self.form.url)
                            .hint_text("https://…")
                            .desired_width(f32::INFINITY),
                    );
                },
            );
        });
        ui.add_space(10.0);

        ui.columns(2, |columns| {
            field_label(&mut columns[0], "USERNAME");
            columns[0]
                .add(TextEdit::singleline(&mut self.form.username).desired_width(f32::INFINITY));
            field_label(&mut columns[1], "EMAIL");
            columns[1].add(TextEdit::singleline(&mut self.form.email).desired_width(f32::INFINITY));
        });
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            field_label(ui, "PASSWORD");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon, tooltip) = if self.show_form_password {
                    (Icon::EyeOff, "Hide password")
                } else {
                    (Icon::Eye, "Show password")
                };
                if icons::icon_button(ui, icon, tooltip) {
                    self.show_form_password = !self.show_form_password;
                }
                if ghost_button(ui, "Generate") {
                    self.open_generator();
                }
            });
        });
        ui.add(
            TextEdit::singleline(&mut *self.form.password)
                .password(!self.show_form_password)
                .font(TextStyle::Monospace)
                .desired_width(f32::INFINITY),
        );
        if !self.form.password.is_empty() {
            strength_meter(ui, self.form.password.as_str());
        }
        ui.add_space(10.0);

        field_label(ui, "TOTP / OTPAUTH");
        ui.add(
            TextEdit::singleline(&mut self.form.totp)
                .hint_text("otpauth://… (optional)")
                .font(TextStyle::Monospace)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);

        field_label(ui, "NOTE");
        ui.add(
            TextEdit::multiline(&mut self.form.note)
                .hint_text("Recovery codes, security answers, or a reminder…")
                .desired_rows(5)
                .desired_width(f32::INFINITY),
        );
    }
}

fn short_kind_hint(kind: &str) -> String {
    let kind = kind.trim();
    if kind.is_empty() {
        "login".to_owned()
    } else {
        kind.to_lowercase()
    }
}
