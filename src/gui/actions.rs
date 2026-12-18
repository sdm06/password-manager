//! User actions that mutate app state or talk to the operating system.

use super::{PasswordManagerApp, CLIPBOARD_SECONDS};
use crate::{
    clipboard, generator,
    importers::{self, proton_csv, ImportRequest},
    paths,
};
use eframe::egui;
use std::time::{Duration, Instant};
use zeroize::Zeroize;

impl PasswordManagerApp {
    pub(super) fn copy_value(&mut self, value: &str, label: &str) {
        if value.is_empty() {
            self.status.info(format!("Entry has no {label}"));
            return;
        }
        match clipboard::copy_text(value) {
            Ok(()) => {
                self.clipboard_hash = Some(clipboard::hash_text(value));
                self.clipboard_clear_at =
                    Some(Instant::now() + Duration::from_secs(CLIPBOARD_SECONDS));
                self.clipboard_label = label.to_owned();
                self.status.success(format!(
                    "Copied {label}; clipboard clears in {CLIPBOARD_SECONDS}s"
                ));
            }
            Err(error) => self.status.error(format!("Clipboard error: {error:#}")),
        }
    }

    pub(super) fn tick_clipboard(&mut self, ctx: &egui::Context) {
        let (Some(hash), Some(deadline)) = (self.clipboard_hash, self.clipboard_clear_at) else {
            return;
        };
        let now = Instant::now();
        if now >= deadline {
            match clipboard::clear_if_unchanged(hash) {
                Ok(true) => self.status.info(format!(
                    "Cleared {} from the clipboard",
                    self.clipboard_label
                )),
                Ok(false) => self
                    .status
                    .info("Clipboard changed elsewhere; left untouched"),
                Err(error) => self
                    .status
                    .error(format!("Could not clear clipboard: {error:#}")),
            }
            self.clipboard_hash = None;
            self.clipboard_clear_at = None;
            self.clipboard_label.clear();
        } else {
            ctx.request_repaint_after(deadline - now);
        }
    }

    pub(super) fn generate_password(&mut self) {
        match generator::generate(&self.generator_options) {
            Ok(secret) => self.generated = secret,
            Err(error) => self.status.error(format!("Generator error: {error:#}")),
        }
    }

    /// Put the generated password into the entry form, opening a form first if
    /// one is not already on screen.
    pub(super) fn use_generated_password(&mut self) {
        if self.generated.is_empty() {
            return;
        }
        if !self.composing && !self.editing {
            if self.selected_entry().is_some() {
                self.begin_edit();
            } else {
                self.start_new_entry();
            }
        }
        self.form.password = self.generated.clone();
        self.show_form_password = true;
        self.generator_open = false;
        self.status
            .success("Generated password placed in the entry form");
    }

    pub(super) fn import(&mut self) {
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
                    data.extend(summary.entries);
                }
                self.status.success(format!(
                    "Imported {count} entries as {}",
                    summary.format.label()
                ));
                self.import_password.zeroize();
                if self.import_warnings.is_empty() {
                    self.import_open = false;
                }
                self.save();
            }
            Err(error) => self.status.error(format!("Import failed: {error:#}")),
        }
    }

    pub(super) fn export(&mut self) {
        let export_path = paths::expand_tilde(&self.export_path);
        let result = match self.vault.as_ref() {
            Some(data) => proton_csv::export_proton_csv(&export_path, data),
            None => Err(anyhow::anyhow!("unlock the vault before exporting")),
        };
        self.confirm_export = false;
        match result {
            Ok(()) => self
                .status
                .info("Plaintext CSV exported — store securely, then delete it"),
            Err(error) => self.status.error(format!("Export failed: {error:#}")),
        }
    }
}
