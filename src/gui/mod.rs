//! Native desktop interface for the vault.

mod actions;
mod dialogs;
mod form;
mod icon;
mod theme;
mod views;
mod widgets;

use crate::{
    generator,
    importers::ImportFormat,
    paths,
    vault::{self, Entry, Vault},
};
use eframe::egui;
use std::{path::PathBuf, time::Instant};
use zeroize::{Zeroize, Zeroizing};

use form::EntryForm;
use theme::apply_theme;

const CLIPBOARD_SECONDS: u64 = 30;
const AUTOLOCK_SECONDS: u64 = 300;
const REVEAL_SECONDS: u64 = 20;

fn app_icon() -> egui::IconData {
    crate::gui::icon::app_icon()
}

pub fn run(path: PathBuf) -> anyhow::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("pm — local vault")
            .with_inner_size([1060.0, 740.0])
            .with_min_inner_size([800.0, 560.0])
            .with_icon(app_icon()),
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

struct PasswordManagerApp {
    vault_path: PathBuf,
    vault: Option<Vault>,
    master_password: Zeroizing<String>,
    confirm_password: Zeroizing<String>,
    creating_new: bool,
    unlock_path: String,
    status: String,
    search: String,
    search_focus: bool,
    selected_id: Option<String>,
    composing: bool,
    editing: bool,
    revealed: bool,
    reveal_until: Option<Instant>,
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
            search_focus: false,
            selected_id: None,
            composing: false,
            editing: false,
            revealed: false,
            reveal_until: None,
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
        self.reveal_until = None;
        self.show_form_password = false;
        self.selected_id = None;
        self.composing = false;
        self.editing = false;
        self.search.clear();
        self.search_focus = false;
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
        self.composing = false;
        self.editing = false;
        self.revealed = false;
        self.reveal_until = None;
        self.show_form_password = false;
    }

    fn start_new_entry(&mut self) {
        self.selected_id = None;
        self.composing = true;
        self.editing = false;
        self.revealed = false;
        self.reveal_until = None;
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
        self.vault.as_ref()?.find(self.selected_id.as_deref()?)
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
        self.composing = false;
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
        let Some(entry) = data.find_mut(&id) else {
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
            data.remove(&id);
        }
        self.selected_id = None;
        self.composing = false;
        self.editing = false;
        self.form.clear();
        self.status = "Entry deleted".to_owned();
        self.save();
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
        self.handle_shortcuts(ctx);
        if self.revealed
            && self
                .reveal_until
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.revealed = false;
            self.reveal_until = None;
            self.status = "Password hidden again".to_owned();
        }
        if let Some(deadline) = self.reveal_until {
            ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
        }
        self.tick_clipboard(ctx);

        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::symmetric(18, 11)),
            )
            .show(ctx, |ui| self.header(ui));

        if self.vault.is_some() {
            egui::SidePanel::left("entries")
                .resizable(true)
                .default_width(340.0)
                .width_range(270.0..=480.0)
                .frame(
                    egui::Frame::new()
                        .fill(theme::panel())
                        .inner_margin(egui::Margin::symmetric(14, 14)),
                )
                .show(ctx, |ui| self.sidebar(ui));

            egui::TopBottomPanel::bottom("status")
                .frame(
                    egui::Frame::new()
                        .fill(theme::bg())
                        .inner_margin(egui::Margin::symmetric(18, 8)),
                )
                .show(ctx, |ui| self.status_bar(ui));

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(theme::bg())
                        .inner_margin(egui::Margin::symmetric(26, 20)),
                )
                .show(ctx, |ui| self.detail_panel(ui));
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(theme::bg()))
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
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let shortcut = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        if self.vault.is_some() {
            if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::F))) {
                self.search_focus = true;
            }
            if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::N))) {
                self.start_new_entry();
            }
            if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::S))) {
                self.save();
            }
            if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::L))) {
                self.lock();
                self.status = "Vault locked".to_owned();
            }
        }
        if ctx.input(|input| input.key_pressed(Key::Escape)) {
            if self.confirm_delete.is_some() {
                self.confirm_delete = None;
            } else if self.import_open {
                self.import_open = false;
            } else if self.generator_open {
                self.generator_open = false;
            } else if self.editing {
                self.editing = false;
            } else if self.composing {
                self.composing = false;
            } else if self.revealed {
                self.revealed = false;
                self.reveal_until = None;
            }
        }
    }
}
