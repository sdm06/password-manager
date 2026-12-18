//! Native desktop interface for the vault.

mod actions;
mod dialogs;
mod form;
mod icon;
mod icons;
mod theme;
mod views;
mod widgets;

use crate::{
    clipboard, generator,
    importers::ImportFormat,
    paths,
    vault::{self, Entry, Vault, VaultMetadata},
};
use eframe::egui::{self, Color32};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};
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
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([900.0, 620.0])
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusKind {
    Info,
    Success,
    Error,
}

/// A short-lived message shown in the status bar or the lock screen.
struct Status {
    text: String,
    kind: StatusKind,
    changed: Option<Instant>,
}

impl Status {
    fn new() -> Self {
        Self {
            text: String::new(),
            kind: StatusKind::Info,
            changed: None,
        }
    }

    fn info(&mut self, text: impl Into<String>) {
        self.set(StatusKind::Info, text);
    }

    fn success(&mut self, text: impl Into<String>) {
        self.set(StatusKind::Success, text);
    }

    fn error(&mut self, text: impl Into<String>) {
        self.set(StatusKind::Error, text);
    }

    fn set(&mut self, kind: StatusKind, text: impl Into<String>) {
        self.text = text.into();
        self.kind = kind;
        self.changed = Some(Instant::now());
    }

    fn clear(&mut self) {
        self.text.clear();
        self.changed = None;
    }

    fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn color(&self) -> Color32 {
        match self.kind {
            StatusKind::Info => theme::muted(),
            StatusKind::Success => theme::green(),
            StatusKind::Error => theme::red(),
        }
    }

    fn expire(&mut self) {
        let Some(changed) = self.changed else {
            return;
        };
        let ttl = match self.kind {
            StatusKind::Error => 14,
            StatusKind::Info | StatusKind::Success => 6,
        };
        if changed.elapsed().as_secs() > ttl {
            self.clear();
        }
    }
}

/// A background unlock job. Argon2id is deliberately expensive, so it must not
/// run on the UI thread; the window keeps painting while the key is derived.
struct UnlockJob {
    path: PathBuf,
    created: bool,
    receiver: Receiver<Result<Vault, String>>,
}

struct PasswordManagerApp {
    vault_path: PathBuf,
    vault: Option<Vault>,
    master_password: Zeroizing<String>,
    confirm_password: Zeroizing<String>,
    show_master_password: bool,
    creating_new: bool,
    unlock_path: String,
    status: Status,
    search: String,
    search_focus: bool,
    focus_password: bool,
    focus_title: bool,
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
    unlock_job: Option<UnlockJob>,
    vault_meta: Option<VaultMetadata>,
    vault_meta_missing: bool,
    meta_path: String,
}

impl PasswordManagerApp {
    fn new(path: PathBuf) -> Self {
        let unlock_path = path.display().to_string();
        let mut app = Self {
            unlock_path: unlock_path.clone(),
            vault_path: path,
            vault: None,
            master_password: Zeroizing::new(String::new()),
            confirm_password: Zeroizing::new(String::new()),
            show_master_password: false,
            creating_new: false,
            status: Status::new(),
            search: String::new(),
            search_focus: false,
            focus_password: true,
            focus_title: false,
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
            unlock_job: None,
            vault_meta: None,
            vault_meta_missing: true,
            meta_path: String::new(),
        };
        app.refresh_vault_meta();
        if app.vault_meta_missing {
            app.creating_new = true;
        }
        app
    }

    fn lock(&mut self) {
        let clipboard_cleared = self.clear_clipboard_if_ours();
        self.vault = None;
        self.master_password.zeroize();
        self.confirm_password.zeroize();
        self.form.clear();
        self.import_password.zeroize();
        self.generated.zeroize();
        self.revealed = false;
        self.reveal_until = None;
        self.show_form_password = false;
        self.show_master_password = false;
        self.selected_id = None;
        self.composing = false;
        self.editing = false;
        self.search.clear();
        self.search_focus = false;
        self.import_open = false;
        self.import_warnings.clear();
        self.import_keyfile.clear();
        self.import_path.clear();
        self.generator_open = false;
        self.confirm_delete = None;
        self.confirm_export = false;
        self.creating_new = false;
        self.unlock_job = None;
        self.focus_password = true;
        self.meta_path.clear();
        self.status.info(if clipboard_cleared {
            "Vault locked; clipboard cleared"
        } else {
            "Vault locked"
        });
    }

    fn save(&mut self) {
        if let Some(data) = self.vault.as_ref() {
            match vault::save(&self.vault_path, data, self.master_password.as_str()) {
                Ok(()) => self.status.success("Saved to disk"),
                Err(error) => self.status.error(format!("Save failed: {error:#}")),
            }
        }
    }

    fn unlock(&mut self, create: bool) {
        if self.unlock_job.is_some() {
            return;
        }
        let path = paths::expand_tilde(&self.unlock_path);
        if create && self.master_password.len() < 12 {
            self.status
                .error("Use a master password of at least 12 bytes");
            self.focus_password = true;
            return;
        }
        if create && self.master_password != self.confirm_password {
            self.status.error("Master passwords do not match");
            self.focus_password = true;
            return;
        }

        let password = Zeroizing::new(self.master_password.to_string());
        let (sender, receiver) = mpsc::channel();
        let thread_path = path.clone();
        std::thread::spawn(move || {
            let result = if create {
                vault::create(&thread_path, password.as_str()).map(|()| Vault::default())
            } else {
                vault::load(&thread_path, password.as_str())
            };
            let _ = sender.send(result.map_err(|error| format!("{error:#}")));
        });

        self.unlock_job = Some(UnlockJob {
            path,
            created: create,
            receiver,
        });
        self.status.info(if create {
            "Creating the vault and deriving the key…"
        } else {
            "Deriving the key…"
        });
    }

    fn poll_unlock(&mut self, ctx: &egui::Context) {
        let Some(job) = self.unlock_job.as_ref() else {
            return;
        };
        match job.receiver.try_recv() {
            Ok(Ok(data)) => {
                let job = self.unlock_job.take().expect("unlock job was present");
                self.vault_path = job.path;
                self.vault = Some(data);
                self.confirm_password.zeroize();
                self.creating_new = false;
                self.focus_password = false;
                self.search_focus = true;
                self.last_input_activity = Instant::now();
                self.meta_path.clear();
                self.refresh_vault_meta();
                self.status.success(if job.created {
                    "New vault created"
                } else {
                    "Vault unlocked"
                });
            }
            Ok(Err(message)) => {
                self.unlock_job = None;
                self.focus_password = true;
                self.status
                    .error(format!("Could not open vault: {message}"));
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
            Err(TryRecvError::Disconnected) => {
                self.unlock_job = None;
                self.focus_password = true;
                self.status.error("The unlock worker stopped unexpectedly");
            }
        }
    }

    fn unlocking(&self) -> bool {
        self.unlock_job.is_some()
    }

    fn refresh_vault_meta(&mut self) {
        if self.meta_path == self.unlock_path {
            return;
        }
        self.meta_path = self.unlock_path.clone();
        let path = paths::expand_tilde(&self.unlock_path);
        match vault::inspect(&path) {
            Ok(metadata) => {
                self.vault_meta = Some(metadata);
                self.vault_meta_missing = false;
            }
            Err(_) => {
                self.vault_meta = None;
                self.vault_meta_missing = !path.exists();
            }
        }
    }

    fn clear_clipboard_if_ours(&mut self) -> bool {
        let Some(hash) = self.clipboard_hash.take() else {
            return false;
        };
        let cleared = clipboard::clear_if_unchanged(hash).unwrap_or(false);
        self.clipboard_clear_at = None;
        self.clipboard_label.clear();
        cleared
    }

    fn select_entry(&mut self, id: String) {
        self.selected_id = Some(id);
        self.composing = false;
        self.editing = false;
        self.revealed = false;
        self.reveal_until = None;
        self.show_form_password = false;
        self.focus_title = false;
    }

    fn start_new_entry(&mut self) {
        self.selected_id = None;
        self.composing = true;
        self.editing = false;
        self.revealed = false;
        self.reveal_until = None;
        self.show_form_password = false;
        self.form.clear();
        self.focus_title = true;
    }

    fn begin_edit(&mut self) {
        if let Some(entry) = self.selected_entry() {
            self.form = EntryForm::from_entry(entry);
            self.editing = true;
            self.composing = false;
            self.revealed = false;
            self.show_form_password = false;
            self.focus_title = true;
        }
    }

    fn selected_entry(&self) -> Option<&Entry> {
        self.vault.as_ref()?.find(self.selected_id.as_deref()?)
    }

    fn add_entry(&mut self) {
        if self.form.name.trim().is_empty() {
            self.status.error("Give the entry a title first");
            self.focus_title = true;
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
        self.focus_title = false;
        self.status.success("Entry added");
        self.save();
    }

    fn save_edit(&mut self) {
        if self.form.name.trim().is_empty() {
            self.status.error("Give the entry a title first");
            self.focus_title = true;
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
        self.focus_title = false;
        self.status.success("Entry updated");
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
        self.status.success("Entry deleted");
        self.save();
    }

    fn open_generator(&mut self) {
        self.close_dialogs();
        self.generator_open = true;
        if self.generated.is_empty() {
            self.generate_password();
        }
    }

    fn open_import(&mut self) {
        self.close_dialogs();
        self.import_open = true;
    }

    fn open_export(&mut self) {
        self.close_dialogs();
        if self.export_path.trim().is_empty() {
            let directory = self
                .vault_path
                .parent()
                .map(|parent| parent.display().to_string())
                .unwrap_or_else(|| ".".to_owned());
            self.export_path = format!("{directory}/pm-export.csv");
        }
        self.confirm_export = true;
    }

    fn close_dialogs(&mut self) {
        self.import_open = false;
        self.generator_open = false;
        self.confirm_export = false;
        self.confirm_delete = None;
        self.import_warnings.clear();
    }

    fn dialog_open(&self) -> bool {
        self.import_open
            || self.generator_open
            || self.confirm_export
            || self.confirm_delete.is_some()
    }

    /// Draw the current status message, or nothing when it has expired.
    fn status_line(&self, ui: &mut egui::Ui) {
        if self.status.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
            ui.painter()
                .circle_filled(rect.center(), 3.0, self.status.color());
            ui.label(
                egui::RichText::new(&self.status.text)
                    .color(self.status.color())
                    .size(11.5),
            );
        });
    }
}

impl eframe::App for PasswordManagerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_unlock(ctx);
        if self.vault.is_some() && self.last_input_activity.elapsed().as_secs() > AUTOLOCK_SECONDS {
            self.lock();
        }
        if ctx.input(|input| {
            input.pointer.any_down()
                || input.pointer.delta() != egui::Vec2::ZERO
                || input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Text(_)
                            | egui::Event::Key { pressed: true, .. }
                            | egui::Event::MouseWheel { .. }
                    )
                })
        }) {
            self.last_input_activity = Instant::now();
        }
        self.handle_shortcuts(ctx);
        self.tick_reveal(ctx);
        self.tick_clipboard(ctx);
        self.status.expire();

        // Keep the idle lock, clipboard countdown, and reveal countdown honest
        // even when nothing else asks for a repaint.
        if self.vault.is_some() || !self.status.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::symmetric(18, 10)),
            )
            .show(ctx, |ui| self.header(ui));

        if self.vault.is_some() {
            egui::TopBottomPanel::bottom("status")
                .frame(
                    egui::Frame::new()
                        .fill(theme::bg())
                        .inner_margin(egui::Margin::symmetric(18, 8)),
                )
                .show(ctx, |ui| self.status_bar(ui));

            egui::SidePanel::left("entries")
                .resizable(true)
                .default_width(330.0)
                .width_range(280.0..=460.0)
                .frame(
                    egui::Frame::new()
                        .fill(theme::panel())
                        .inner_margin(egui::Margin::symmetric(14, 16)),
                )
                .show(ctx, |ui| self.sidebar(ui));

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(theme::bg())
                        .inner_margin(egui::Margin::symmetric(28, 22)),
                )
                .show(ctx, |ui| self.detail_panel(ui));
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(theme::bg()))
                .show(ctx, |ui| self.locked_view(ui));
        }

        if self.dialog_open() {
            dim_backdrop(ctx);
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

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // The clipboard timer cannot outlive the process; clear a copied
        // secret now rather than leaving it on the desktop clipboard.
        self.clear_clipboard_if_ours();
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
            if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::S))) {
                self.save();
            }
            if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::L))) {
                self.lock();
            }
            if !self.dialog_open() {
                if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::N))) {
                    self.start_new_entry();
                }
                if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::G))) {
                    self.open_generator();
                }
            }
        }
        if ctx.input(|input| input.key_pressed(Key::Escape)) {
            if self.confirm_delete.is_some() {
                self.confirm_delete = None;
            } else if self.confirm_export {
                self.confirm_export = false;
            } else if self.import_open {
                self.import_open = false;
                self.import_warnings.clear();
            } else if self.generator_open {
                self.generator_open = false;
            } else if self.editing {
                self.editing = false;
            } else if self.composing {
                self.composing = false;
                self.form.clear();
            } else if self.revealed {
                self.revealed = false;
                self.reveal_until = None;
            } else if self.creating_new && self.vault.is_none() {
                self.creating_new = false;
                self.confirm_password.zeroize();
                self.focus_password = true;
            }
        }
    }

    fn tick_reveal(&mut self, ctx: &egui::Context) {
        if self.revealed
            && self
                .reveal_until
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.revealed = false;
            self.reveal_until = None;
            self.status.info("Password hidden again");
        }
        if let Some(deadline) = self.reveal_until {
            ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
        }
    }
}

/// Dim and block the application behind a modal dialog.
fn dim_backdrop(ctx: &egui::Context) {
    egui::Area::new(egui::Id::new("pm-modal-backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            let (rect, _) = ui
                .allocate_exact_size(ui.ctx().screen_rect().size(), egui::Sense::click_and_drag());
            ui.painter().rect_filled(rect, 0, theme::overlay());
        });
}
