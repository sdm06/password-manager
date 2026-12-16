//! Palette, Omarchy theme discovery, and egui setup.
//!
//! On Omarchy the GUI follows the current desktop theme by reading the
//! generated `colors.toml`. Set `PM_THEME=builtin` to keep the project's
//! charcoal-and-amber palette, or point `PM_THEME` at another `colors.toml`.

use eframe::egui::{self, Color32, Stroke};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub(super) struct Palette {
    pub(super) bg: Color32,
    pub(super) panel: Color32,
    pub(super) surface: Color32,
    pub(super) surface_hi: Color32,
    pub(super) text: Color32,
    pub(super) muted: Color32,
    pub(super) faint: Color32,
    pub(super) amber: Color32,
    pub(super) blue: Color32,
    pub(super) red: Color32,
    pub(super) green: Color32,
    pub(super) theme_name: Option<String>,
}

const BUILTIN: Palette = Palette {
    bg: Color32::from_rgb(11, 15, 21),
    panel: Color32::from_rgb(17, 23, 32),
    surface: Color32::from_rgb(26, 35, 48),
    surface_hi: Color32::from_rgb(36, 47, 63),
    text: Color32::from_rgb(220, 226, 234),
    muted: Color32::from_rgb(132, 145, 163),
    faint: Color32::from_rgb(74, 86, 102),
    amber: Color32::from_rgb(226, 176, 96),
    blue: Color32::from_rgb(125, 184, 214),
    red: Color32::from_rgb(214, 122, 122),
    green: Color32::from_rgb(126, 196, 148),
    theme_name: None,
};

static PALETTE: OnceLock<Palette> = OnceLock::new();

pub(super) fn palette() -> &'static Palette {
    PALETTE.get_or_init(load_palette)
}

pub(super) fn bg() -> Color32 {
    palette().bg
}
pub(super) fn panel() -> Color32 {
    palette().panel
}
pub(super) fn surface() -> Color32 {
    palette().surface
}
pub(super) fn surface_hi() -> Color32 {
    palette().surface_hi
}
pub(super) fn text() -> Color32 {
    palette().text
}
pub(super) fn muted() -> Color32 {
    palette().muted
}
pub(super) fn faint() -> Color32 {
    palette().faint
}
pub(super) fn amber() -> Color32 {
    palette().amber
}
pub(super) fn blue() -> Color32 {
    palette().blue
}
pub(super) fn red() -> Color32 {
    palette().red
}
pub(super) fn green() -> Color32 {
    palette().green
}

/// The active Omarchy/detected theme name, if one was loaded.
pub(super) fn theme_name() -> Option<&'static str> {
    palette().theme_name.as_deref()
}

/// Accent-washed fill used for selections and active controls.
pub(super) fn selection_fill() -> Color32 {
    mix(surface_hi(), amber(), 0.35)
}

/// A low-contrast accent tint for cards and badges.
pub(super) fn accent_tint() -> Color32 {
    mix(panel(), amber(), 0.14)
}

pub(super) fn apply_theme(ctx: &egui::Context) {
    let p = palette();
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.panel;
    visuals.extreme_bg_color = p.bg;
    visuals.faint_bg_color = p.panel;
    visuals.code_bg_color = p.surface;
    visuals.override_text_color = Some(p.text);
    visuals.selection.bg_fill = selection_fill();
    visuals.selection.stroke = Stroke::new(1.0_f32, p.amber);
    visuals.widgets.noninteractive.bg_fill = p.panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.surface);
    visuals.widgets.inactive.bg_fill = p.surface;
    visuals.widgets.inactive.weak_bg_fill = p.surface;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.panel);
    visuals.widgets.hovered.bg_fill = p.surface_hi;
    visuals.widgets.hovered.weak_bg_fill = p.surface_hi;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.faint);
    visuals.widgets.active.bg_fill = mix(p.surface_hi, p.amber, 0.25);
    visuals.widgets.active.weak_bg_fill = mix(p.surface_hi, p.amber, 0.25);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.amber);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.amber);
    visuals.window_stroke = Stroke::new(1.0_f32, p.surface);
    visuals.window_corner_radius = egui::CornerRadius::same(12);
    visuals.menu_corner_radius = egui::CornerRadius::same(10);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(11.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(11.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(13.0));
    ctx.set_style(style);
}

fn load_palette() -> Palette {
    if std::env::var("PM_THEME").is_ok_and(|value| {
        value.eq_ignore_ascii_case("builtin") || value.eq_ignore_ascii_case("none")
    }) {
        return builtin();
    }

    let path = match std::env::var_os("PM_THEME") {
        Some(path) => PathBuf::from(path),
        None => match omarchy_theme_path() {
            Some(path) => path,
            None => return builtin(),
        },
    };

    match palette_from_file(&path) {
        Ok(mut palette) => {
            palette.theme_name = read_theme_name(path.parent());
            palette
        }
        Err(_) => builtin(),
    }
}

fn builtin() -> Palette {
    Palette {
        bg: BUILTIN.bg,
        panel: BUILTIN.panel,
        surface: BUILTIN.surface,
        surface_hi: BUILTIN.surface_hi,
        text: BUILTIN.text,
        muted: BUILTIN.muted,
        faint: BUILTIN.faint,
        amber: BUILTIN.amber,
        blue: BUILTIN.blue,
        red: BUILTIN.red,
        green: BUILTIN.green,
        theme_name: None,
    }
}

fn omarchy_theme_path() -> Option<PathBuf> {
    let home = directories::BaseDirs::new()?.home_dir().to_path_buf();
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/state"));
    let state_path = state.join("omarchy/current/theme/colors.toml");
    if state_path.is_file() {
        return Some(state_path);
    }
    let config_path = home.join(".config/omarchy/current/theme/colors.toml");
    config_path.is_file().then_some(config_path)
}

fn palette_from_file(path: &Path) -> anyhow::Result<Palette> {
    let text = fs::read_to_string(path)?;
    let colors = parse_colors(&text);
    let get = |key: &str| colors.get(key).copied();
    let bg = get("background").unwrap_or(BUILTIN.bg);
    let panel = get("dark_background")
        .or_else(|| get("darker_background"))
        .unwrap_or(BUILTIN.panel);
    let surface = get("lighter_background").unwrap_or(BUILTIN.surface);
    let surface_hi = get("selection").unwrap_or_else(|| mix(surface, BUILTIN.text, 0.08));
    let text = get("bright_foreground")
        .or_else(|| get("foreground"))
        .unwrap_or(BUILTIN.text);
    let muted = get("foreground").unwrap_or(BUILTIN.muted);
    let faint = get("dark_foreground").unwrap_or(BUILTIN.faint);
    let amber = get("accent").unwrap_or(BUILTIN.amber);
    let blue = get("bright_blue")
        .or_else(|| get("blue"))
        .unwrap_or(BUILTIN.blue);
    let red = get("bright_red")
        .or_else(|| get("red"))
        .unwrap_or(BUILTIN.red);
    let green = get("bright_green")
        .or_else(|| get("green"))
        .unwrap_or(BUILTIN.green);
    Ok(Palette {
        bg,
        panel,
        surface,
        surface_hi,
        text,
        muted: if muted == text { BUILTIN.muted } else { muted },
        faint: if faint == text { BUILTIN.faint } else { faint },
        amber,
        blue,
        red,
        green,
        theme_name: None,
    })
}

fn parse_colors(text: &str) -> HashMap<String, Color32> {
    let mut colors = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().trim_matches('"');
        if let Some(color) = parse_hex(value) {
            colors.insert(key.to_owned(), color);
        }
    }
    colors
}

fn parse_hex(value: &str) -> Option<Color32> {
    let start = value.find('#')?;
    let digits: String = value[start + 1..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    let (red, green, blue) = match digits.len() {
        6 | 8 => (&digits[0..2], &digits[2..4], &digits[4..6]),
        _ => return None,
    };
    Some(Color32::from_rgb(
        u8::from_str_radix(red, 16).ok()?,
        u8::from_str_radix(green, 16).ok()?,
        u8::from_str_radix(blue, 16).ok()?,
    ))
}

fn read_theme_name(theme_directory: Option<&Path>) -> Option<String> {
    let directory = theme_directory?;
    let state = directory.parent()?;
    let name = fs::read_to_string(state.join("theme.name")).ok()?;
    let name = name.trim();
    if name.is_empty() {
        None
    } else {
        Some(title_case(name))
    }
}

fn title_case(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut characters = part.chars();
            match characters.next() {
                Some(first) => first.to_uppercase().chain(characters).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn mix(left: Color32, right: Color32, amount: f32) -> Color32 {
    let amount = amount.clamp(0.0, 1.0);
    let channel = |left: u8, right: u8| {
        (f32::from(left) + (f32::from(right) - f32::from(left)) * amount).round() as u8
    };
    Color32::from_rgb(
        channel(left.r(), right.r()),
        channel(left.g(), right.g()),
        channel(left.b(), right.b()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_toml_colors_and_ignores_comments() {
        let colors = parse_colors(
            r##"
            # comment
            mode = "dark"
            background = "#1a1b26"
            accent = "#7aa2f7" # trailing
            "##,
        );
        assert_eq!(
            colors.get("background"),
            Some(&Color32::from_rgb(0x1a, 0x1b, 0x26))
        );
        assert_eq!(
            colors.get("accent"),
            Some(&Color32::from_rgb(0x7a, 0xa2, 0xf7))
        );
    }

    #[test]
    fn title_cases_theme_slugs() {
        assert_eq!(title_case("tokyo-night"), "Tokyo Night");
        assert_eq!(title_case("catppuccin_macchiato"), "Catppuccin Macchiato");
    }
}
