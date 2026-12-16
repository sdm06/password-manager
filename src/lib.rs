//! Shared vault, interchange, CLI, and desktop application modules.

#[cfg(unix)]
pub mod agent;
pub mod cli;
pub mod clipboard;
pub mod field;
mod file_io;
pub mod generator;
#[cfg(feature = "gui")]
pub mod gui;
pub mod importers;
pub mod paths;
pub mod vault;
