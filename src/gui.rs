use crate::{
    clipboard, generator,
    importers::{self, ImportFormat, ImportRequest},
    paths, proton_csv,
    vault::{self, Entry, Vault},
};
use clap::ValueEnum;
use eframe::egui::{self, Color32, RichText, Stroke};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use zeroize::{Zeroize, Zeroizing};

const BG: Color32 = Color32::from_rgb(11, 15, 21);
const PANEL: Color32 = Color32::from_rgb(17, 23, 32);
const SURFACE: Color32 = Color32::from_rgb(26, 35, 48);
const SURFACE_HI: Color32 = Color32::from_rgb(36, 47, 63);
const TEXT: Color32 = Color32::from_rgb(220, 226, 234);
const MUTED: Color32 = Color32::from_rgb(132, 145, 163);
const FAINT: Color32 = Color32::from_rgb(74, 86, 102);
const AMBER: Color32 = Color32::from_rgb(226, 176, 96);
const BLUE: Color32 = Color32::from_rgb(125, 184, 214);
const RED: Color32 = Color32::from_rgb(214, 122, 122);

const CLIPBOARD_SECONDS: u64 = 30;
const AUTOLOCK_SECONDS: u64 = 300;

pub fn run(path: PathBuf) -> anyhow::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("pm — local vault")
            .with_inner_size([1040.0, 720.0])
            .with_min_inner_size([780.0, 540.0]),
        ..Default::default()
    };
    eframe::run_native(
        "pm — local vault",
        options,
        Box::new(move |creation| {
            apply_theme(&creation.egui_ctx);
            Ok(Box::new(PasswordManagerApp::new(path)))
        }),
    )
    .map_err(|error| anyhow::anyhow!("desktop window failed: {error:?}"))?;
    Ok(())
}

#[derive(Default)]
struct EntryForm {
    kind: String,
    name: String,
    url: String,
    username: String,
    email: String,
    password: Zeroizing<String>,
    note: String,
    totp: String,
}

impl EntryForm {
    fn from_entry(entry: &Entry) -> Self {
        Self {
            kind: entry.kind.clone(),
            name: entry.name.clone(),
            url: entry.url.clone(),
            username: entry.username.clone(),
            email: entry.email.clone(),
            password: Zeroizing::new(entry.password.clone()),
            note: entry.note.clone(),
            totp: entry.totp.clone(),
        }
    }

    fn clear(&mut self) {
        self.kind.zeroize();
        self.name.zeroize();
        self.url.zeroize();
        self.username.zeroize();
        self.email.zeroize();
        self.password.zeroize();
        self.note.zeroize();
        self.totp.zeroize();
    }

    fn into_entry(self) -> Entry {
        let mut entry = Entry::new_login(
            self.name.trim().to_owned(),
            self.url.trim().to_owned(),
            self.username.trim().to_owned(),
            self.password.to_string(),
        );
        entry.kind = if self.kind.trim().is_empty() {
            "login".to_owned()
        } else {
            self.kind.trim().to_owned()
        };
        entry.email = self.email.trim().to_owned();
        entry.note = self.note.clone();
        entry.totp = self.totp.trim().to_owned();
        entry
    }

    fn apply_to(&self, entry: &mut Entry) {
        entry.kind = if self.kind.trim().is_empty() {
            "login".to_owned()
        } else {
            self.kind.trim().to_owned()
        };
        entry.name = self.name.trim().to_owned();
        entry.url = self.url.trim().to_owned();
        entry.username = self.username.trim().to_owned();
        entry.email = self.email.trim().to_owned();
        entry.password = self.password.to_string();
        entry.note = self.note.clone();
        entry.totp = self.totp.trim().to_owned();
        entry.touch();
    }
}

impl Drop for EntryForm {
    fn drop(&mut self) {
        self.clear();
    }
}

struct PasswordManagerApp {
    vault_path: PathBuf,
    vault: Option<Vault>,
    master_password: Zeroizing<String>,
    confirm_password: Zeroizing<String>,
    creating_new: bool,
    unlock_path: String,
    status: String,
    search: String,
    selected_id: Option<String>,
    editing: bool,
    revealed: bool,
    form: EntryForm,
    show_form_password: bool,
    import_open: bool,
    import_path: String,
    import_format: ImportFormat,
    import_keyfile: String,
    import_password: Zeroizing<String>,
    import_warnings: Vec<String>,
    export_path: String,
    confirm_export: bool,
    confirm_delete: Option<(String, String)>,
    generator_open: bool,
    generator_options: generator::GeneratorOptions,
    generated: Zeroizing<String>,
    clipboard_hash: Option<u64>,
    clipboard_clear_at: Option<Instant>,
    clipboard_label: String,
    last_input_activity: Instant,
}

impl PasswordManagerApp {
    fn new(path: PathBuf) -> Self {
        Self {
            unlock_path: path.display().to_string(),
            vault_path: path,
            vault: None,
            master_password: Zeroizing::new(String::new()),
            confirm_password: Zeroizing::new(String::new()),
            creating_new: false,
            status: String::new(),
            search: String::new(),
            selected_id: None,
            editing: false,
            revealed: false,
            form: EntryForm::default(),
            show_form_password: false,
            import_open: false,
            import_path: String::new(),
            import_format: ImportFormat::Auto,
            import_keyfile: String::new(),
            import_password: Zeroizing::new(String::new()),
            import_warnings: Vec::new(),
            export_path: String::new(),
            confirm_export: false,
            confirm_delete: None,
            generator_open: false,
            generator_options: generator::GeneratorOptions::default(),
            generated: Zeroizing::new(String::new()),
            clipboard_hash: None,
            clipboard_clear_at: None,
            clipboard_label: String::new(),
            last_input_activity: Instant::now(),
        }
    }

    fn lock(&mut self) {
        self.vault = None;
        self.master_password.zeroize();
        self.confirm_password.zeroize();
        self.form.clear();
        self.import_password.zeroize();
        self.generated.zeroize();
        self.revealed = false;
        self.show_form_password = false;
        self.selected_id = None;
        self.editing = false;
        self.import_open = false;
        self.import_warnings.clear();
        self.generator_open = false;
        self.confirm_delete = None;
        self.confirm_export = false;
    }

    fn save(&mut self) {
        if let Some(data) = self.vault.as_ref() {
            match vault::save(&self.vault_path, data, self.master_password.as_str()) {
                Ok(()) => self.status = "Vault saved to disk".to_owned(),
                Err(error) => self.status = format!("Save failed: {error:#}"),
            }
        }
    }

    fn unlock(&mut self, create: bool) {
        let path = paths::expand_tilde(&self.unlock_path);
        if self.master_password.len() < 12 && create {
            self.status = "Use a master password of at least 12 bytes".to_owned();
            return;
        }
        if create && self.master_password != self.confirm_password {
            self.status = "Master passwords do not match".to_owned();
            return;
        }
        let result = if create {
            vault::create(&path, self.master_password.as_str()).map(|()| Vault::default())
        } else {
            vault::load(&path, self.master_password.as_str())
        };
        match result {
            Ok(data) => {
                self.vault_path = path;
                self.vault = Some(data);
                self.status = if create {
                    "New vault created".to_owned()
                } else {
                    "Vault unlocked".to_owned()
                };
                self.confirm_password.zeroize();
                self.creating_new = false;
                self.last_input_activity = Instant::now();
            }
            Err(error) => self.status = format!("Could not open vault: {error:#}"),
        }
    }

    fn select_entry(&mut self, id: String) {
        self.selected_id = Some(id);
        self.editing = false;
        self.revealed = false;
        self.show_form_password = false;
    }

    fn start_new_entry(&mut self) {
        self.selected_id = None;
        self.editing = false;
        self.revealed = false;
        self.show_form_password = false;
        self.form.clear();
    }

    fn begin_edit(&mut self) {
        if let Some(entry) = self.selected_entry() {
            self.form = EntryForm::from_entry(entry);
            self.editing = true;
            self.revealed = false;
            self.show_form_password = false;
        }
    }

    fn selected_entry(&self) -> Option<&Entry> {
        let id = self.selected_id.as_deref()?;
        self.vault
            .as_ref()?
            .entries
            .iter()
            .find(|entry| entry.id == id)
    }

    fn add_entry(&mut self) {
        if self.form.name.trim().is_empty() {
            self.status = "Give the entry a title first".to_owned();
            return;
        }
        let entry = std::mem::take(&mut self.form).into_entry();
        let id = entry.id.clone();
        if let Some(data) = self.vault.as_mut() {
            data.entries.push(entry);
        }
        self.form.clear();
        self.selected_id = Some(id);
        self.editing = false;
        self.status = "Entry added".to_owned();
        self.save();
    }

    fn save_edit(&mut self) {
        if self.form.name.trim().is_empty() {
            self.status = "Give the entry a title first".to_owned();
            return;
        }
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let Some(data) = self.vault.as_mut() else {
            return;
        };
        let Some(entry) = data.entries.iter_mut().find(|entry| entry.id == id) else {
            self.selected_id = None;
            self.editing = false;
            return;
        };
        self.form.apply_to(entry);
        self.editing = false;
        self.status = "Entry updated".to_owned();
        self.save();
    }

    fn request_delete(&mut self) {
        if let Some(entry) = self.selected_entry() {
            self.confirm_delete = Some((entry.id.clone(), entry.name.clone()));
        }
    }

    fn perform_delete(&mut self) {
        let Some((id, _name)) = self.confirm_delete.take() else {
            return;
        };
        if let Some(data) = self.vault.as_mut() {
            data.entries.retain(|entry| entry.id != id);
        }
        self.selected_id = None;
        self.editing = false;
        self.form.clear();
        self.status = "Entry deleted".to_owned();
        self.save();
    }

    fn copy_value(&mut self, value: &str, label: &str) {
        if value.is_empty() {
            self.status = format!("Entry has no {label}");
            return;
        }
        match clipboard::copy_text(value) {
            Ok(()) => {
                self.clipboard_hash = Some(clipboard::hash_text(value));
                self.clipboard_clear_at =
                    Some(Instant::now() + Duration::from_secs(CLIPBOARD_SECONDS));
                self.clipboard_label = label.to_owned();
                self.status = format!("Copied {label}; clipboard clears in {CLIPBOARD_SECONDS}s");
            }
            Err(error) => self.status = format!("Clipboard error: {error:#}"),
        }
    }

    fn tick_clipboard(&mut self, ctx: &egui::Context) {
        let (Some(hash), Some(deadline)) = (self.clipboard_hash, self.clipboard_clear_at) else {
            return;
        };
        let now = Instant::now();
        if now >= deadline {
            match clipboard::clear_if_unchanged(hash) {
                Ok(true) => {
                    self.status = format!("Cleared {} from the clipboard", self.clipboard_label)
                }
                Ok(false) => self.status = "Clipboard changed elsewhere; left untouched".to_owned(),
                Err(error) => self.status = format!("Could not clear clipboard: {error:#}"),
            }
            self.clipboard_hash = None;
            self.clipboard_clear_at = None;
            self.clipboard_label.clear();
        } else {
            ctx.request_repaint_after(deadline - now);
        }
    }

    fn generate_password(&mut self) {
        match generator::generate(&self.generator_options) {
            Ok(secret) => self.generated = secret,
            Err(error) => self.status = format!("Generator error: {error:#}"),
        }
    }

    fn import(&mut self) {
        let keyfile = if self.import_keyfile.trim().is_empty() {
            None
        } else {
            Some(paths::expand_tilde(&self.import_keyfile))
        };
        let source_password = if self.import_password.is_empty() {
            None
        } else {
            Some(self.import_password.as_str())
        };
        let import_path = paths::expand_tilde(&self.import_path);
        let result = importers::import(ImportRequest {
            path: &import_path,
            format: self.import_format,
            password: source_password,
            keyfile: keyfile.as_deref(),
        });
        match result {
            Ok(summary) => {
                let count = summary.entries.len();
                self.import_warnings = summary.warnings;
                if let Some(data) = self.vault.as_mut() {
                    data.entries.extend(summary.entries);
                }
                self.status = format!("Imported {count} entries as {}", summary.format.label());
                self.import_password.zeroize();
                if self.import_warnings.is_empty() {
                    self.import_open = false;
                }
                self.save();
            }
            Err(error) => self.status = format!("Import failed: {error:#}"),
        }
    }

    fn export(&mut self) {
        let export_path = paths::expand_tilde(&self.export_path);
        let result = proton_csv::export_proton_csv(
            &export_path,
            self.vault.as_ref().expect("export requires unlocked vault"),
        );
        self.confirm_export = false;
        self.status = match result {
            Ok(()) => "Plaintext CSV exported — store securely, then delete it".to_owned(),
            Err(error) => format!("Export failed: {error:#}"),
        };
    }
}

impl eframe::App for PasswordManagerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.vault.is_some() && self.last_input_activity.elapsed().as_secs() > AUTOLOCK_SECONDS {
            self.lock();
            self.status = "Locked after 5 minutes without input".to_owned();
        }
        if ctx.input(|input| {
            input.pointer.any_pressed()
                || input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Text(_) | egui::Event::Key { pressed: true, .. }
                    )
                })
        }) {
            self.last_input_activity = Instant::now();
        }
        self.tick_clipboard(ctx);

        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(18, 12)),
            )
            .show(ctx, |ui| self.header(ui));

        if self.vault.is_some() {
            egui::SidePanel::left("entries")
                .resizable(true)
                .default_width(330.0)
                .width_range(260.0..=470.0)
                .frame(
                    egui::Frame::new()
                        .fill(PANEL)
                        .inner_margin(egui::Margin::symmetric(14, 14)),
                )
                .show(ctx, |ui| self.sidebar(ui));

            egui::TopBottomPanel::bottom("status")
                .frame(
                    egui::Frame::new()
                        .fill(BG)
                        .inner_margin(egui::Margin::symmetric(18, 8)),
                )
                .show(ctx, |ui| self.status_bar(ui));

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(BG)
                        .inner_margin(egui::Margin::symmetric(24, 18)),
                )
                .show(ctx, |ui| self.detail_panel(ui));
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(BG))
                .show(ctx, |ui| self.locked_view(ui));
        }

        if self.confirm_export {
            self.export_dialog(ctx);
        }
        if self.import_open {
            self.import_dialog(ctx);
        }
        if self.generator_open {
            self.generator_dialog(ctx);
        }
        if self.confirm_delete.is_some() {
            self.delete_dialog(ctx);
        }
    }
}

impl PasswordManagerApp {
    fn header(&mut self, ui: &mut egui::Ui) {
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

    fn status_bar(&mut self, ui: &mut egui::Ui) {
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

    fn locked_view(&mut self, ui: &mut egui::Ui) {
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
                            if self.creating_new {
                                self.unlock(true);
                            } else {
                                self.unlock(false);
                            }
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

    fn sidebar(&mut self, ui: &mut egui::Ui) {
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

        let needle = self.search.trim().to_ascii_lowercase();
        let entries: Vec<(String, String, String, String)> = self
            .vault
            .as_ref()
            .map(|data| {
                data.entries
                    .iter()
                    .filter(|entry| {
                        needle.is_empty()
                            || entry.name.to_ascii_lowercase().contains(&needle)
                            || entry.username.to_ascii_lowercase().contains(&needle)
                            || entry.url.to_ascii_lowercase().contains(&needle)
                            || entry.email.to_ascii_lowercase().contains(&needle)
                    })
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
                        kind.clone()
                    } else {
                        format!("{username}  ·  {kind}")
                    };
                    let response = entry_card(ui, selected, &name, &subtitle);
                    if response.clicked() {
                        self.select_entry(id);
                    }
                }
            });

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            if ui
                .add(egui::Button::new(
                    RichText::new("Import / Export").color(TEXT).size(12.0),
                ))
                .clicked()
            {
                self.import_open = true;
            }
        });
    }

    fn detail_panel(&mut self, ui: &mut egui::Ui) {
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

    fn export_dialog(&mut self, ctx: &egui::Context) {
        egui::Window::new("Plaintext export")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new("This CSV contains unencrypted passwords and notes.").color(RED),
                );
                ui.label(
                    RichText::new("Write it only to a trusted location and delete it afterward.")
                        .color(MUTED),
                );
                ui.label(
                    RichText::new(
                        "Spreadsheet apps may execute cells beginning with =, +, -, or @.",
                    )
                    .color(AMBER),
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

    fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some((_, name)) = self.confirm_delete.clone() else {
            return;
        };
        egui::Window::new("Delete entry")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(RichText::new(format!("Delete {name:?} permanently?")).color(TEXT));
                ui.label(
                    RichText::new(
                        "This removes the entry from the encrypted vault and cannot be undone.",
                    )
                    .color(MUTED),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Delete permanently").color(BG).strong(),
                            )
                            .fill(RED),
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

    fn import_dialog(&mut self, ctx: &egui::Context) {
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
                            .color(FAINT)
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
                        ui.label(RichText::new(format!("warning: {warning}")).color(AMBER));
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
                    .color(FAINT)
                    .size(10.0),
                );
            });
    }

    fn generator_dialog(&mut self, ctx: &egui::Context) {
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

fn entry_card(ui: &mut egui::Ui, selected: bool, name: &str, subtitle: &str) -> egui::Response {
    let fill = if selected { SURFACE_HI } else { SURFACE };
    let stroke = if selected {
        Stroke::new(1.0_f32, AMBER)
    } else {
        Stroke::new(1.0_f32, Color32::TRANSPARENT)
    };
    let response = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(name).color(TEXT).size(14.0));
            ui.label(RichText::new(subtitle).color(MUTED).monospace().size(10.0));
        })
        .response;
    ui.add_space(4.0);
    response.interact(egui::Sense::click())
}

fn detail_field(ui: &mut egui::Ui, label: &str, value: &str, copy: impl FnOnce()) {
    if value.is_empty() {
        return;
    }
    ui.add_space(12.0);
    field_label(ui, label);
    ui.horizontal(|ui| {
        ui.label(RichText::new(value).color(TEXT).monospace());
        if ui.small_button("Copy").clicked() {
            copy();
        }
    });
}

fn field_label(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).color(MUTED).monospace().size(10.0));
}

fn strength_meter(ui: &mut egui::Ui, password: &str) {
    let strength = generator::strength(password);
    let color = match strength.score {
        0..=1 => RED,
        2 => AMBER,
        3 => BLUE,
        _ => Color32::from_rgb(126, 196, 148),
    };
    ui.label(
        RichText::new(format!("{} · ~{} bits", strength.label, strength.bits))
            .color(color)
            .monospace()
            .size(10.0),
    );
}

fn accent_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(label).color(BG).strong()).fill(AMBER))
        .clicked()
}

fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

fn short_value(value: &str) -> String {
    if value.chars().count() > 46 {
        let prefix: String = value.chars().take(43).collect();
        format!("{prefix}…")
    } else {
        value.to_owned()
    }
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = PANEL;
    visuals.code_bg_color = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = Color32::from_rgb(67, 55, 39);
    visuals.selection.stroke = Stroke::new(1.0_f32, AMBER);
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, SURFACE);
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, PANEL);
    visuals.widgets.hovered.bg_fill = SURFACE_HI;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, FAINT);
    visuals.widgets.active.bg_fill = Color32::from_rgb(67, 55, 39);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, AMBER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, AMBER);
    visuals.window_stroke = Stroke::new(1.0_f32, SURFACE);
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    ctx.set_style(style);
}
