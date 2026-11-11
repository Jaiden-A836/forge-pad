//! User settings loaded from `config.toml` in the platform config directory.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ratatui::style::Color;
use serde::{Deserialize, Serialize};

pub use crate::theme::Palette;

/// Editing preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Editor {
    /// Soft-wrap long lines at word boundaries.
    pub wrap: bool,
    pub line_numbers: bool,
    /// Display width of a tab character.
    pub tab_width: usize,
    /// Capture the mouse for clicking and dragging. Off leaves selection to the terminal.
    pub mouse: bool,
    /// Live markdown preview / syntect syntax highlighting when on.
    pub rich: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            wrap: true,
            line_numbers: true,
            tab_width: 4,
            mouse: true,
            rich: true,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub editor: Editor,
    pub theme: Palette,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct RawConfig {
    editor: Editor,
    #[serde(skip_serializing_if = "RawTheme::is_empty")]
    theme: RawTheme,
}

/// Color names (`cyan`, `darkgray`, `lightblue`, …) or `#rrggbb`; unset keeps the default.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct RawTheme {
    #[serde(skip_serializing_if = "Option::is_none")]
    background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    surface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    surface_raised: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    border: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_primary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    muted: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rust: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    err: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ok: Option<String>,
}

fn color(raw: &Option<String>, fallback: Color) -> Result<Color> {
    match raw {
        Some(s) => s
            .parse::<Color>()
            .map_err(|_| anyhow::anyhow!("invalid theme color {s:?}")),
        None => Ok(fallback),
    }
}

impl RawTheme {
    fn is_empty(&self) -> bool {
        [
            &self.background,
            &self.surface,
            &self.surface_raised,
            &self.border,
            &self.text_primary,
            &self.muted,
            &self.accent,
            &self.rust,
            &self.warn,
            &self.err,
            &self.ok,
        ]
        .iter()
        .all(|c| c.is_none())
    }

    fn palette(&self) -> Result<Palette> {
        let d = Palette::default();
        Ok(Palette {
            background: color(&self.background, d.background)?,
            surface: color(&self.surface, d.surface)?,
            surface_raised: color(&self.surface_raised, d.surface_raised)?,
            border: color(&self.border, d.border)?,
            text_primary: color(&self.text_primary, d.text_primary)?,
            muted: color(&self.muted, d.muted)?,
            accent: color(&self.accent, d.accent)?,
            accent2: color(&self.rust, d.accent2)?,
            warn: color(&self.warn, d.warn)?,
            err: color(&self.err, d.err)?,
            ok: color(&self.ok, d.ok)?,
            code: d.code,
            tag: d.tag,
            link: d.link,
            exec: d.exec,
        })
    }
}

pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("forge-pad").join("config.toml"))
}

fn read_raw(path: &Path) -> Result<RawConfig> {
    match std::fs::read_to_string(path) {
        Ok(s) => toml::from_str(&s).with_context(|| format!("invalid config {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(RawConfig::default()),
        Err(e) => Err(e).with_context(|| format!("reading config {}", path.display())),
    }
}

/// Loads the config file; a missing file yields defaults.
pub fn load() -> Result<Config> {
    let raw = match config_path() {
        Some(p) => read_raw(&p)?,
        None => RawConfig::default(),
    };
    let mut editor = raw.editor;
    editor.tab_width = editor.tab_width.clamp(1, 16);
    Ok(Config {
        editor,
        theme: raw.theme.palette()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_config_uses_defaults() {
        let raw: RawConfig = toml::from_str("").unwrap();
        assert_eq!(raw.editor, Editor::default());
        assert!(raw.theme.palette().is_ok());
    }

    #[test]
    fn partial_config_and_theme_parse() {
        let raw: RawConfig =
            toml::from_str("[editor]\nwrap = false\n[theme]\naccent = \"#ff0000\"").unwrap();
        assert!(!raw.editor.wrap);
        assert!(raw.editor.line_numbers);
        assert_eq!(raw.theme.palette().unwrap().accent, Color::Rgb(255, 0, 0));
    }

    #[test]
    fn invalid_theme_color_is_an_error() {
        let raw: RawConfig = toml::from_str("[theme]\naccent = \"nope\"").unwrap();
        assert!(raw.theme.palette().is_err());
    }
}
