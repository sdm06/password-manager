//! Shared vault, interchange, CLI, and desktop application modules.

pub mod cli;
pub mod clipboard;
mod file_io;
pub mod generator;
#[cfg(feature = "gui")]
pub mod gui;
pub mod importers;
pub mod paths;
pub mod vault;
