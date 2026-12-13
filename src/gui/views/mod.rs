//! Application views, split by screen area.
//!
//! Each submodule adds inherent methods to `PasswordManagerApp`; the main
//! layout in `gui::mod` decides which view is shown.

mod chrome;
mod entries;
mod locked;
