//! Per-user app settings: `$XDG_CONFIG_HOME/worksy/settings.toml`, never the database: the UI
//! zoom, the colour theme and reduced motion.

use std::path::{Path, PathBuf};

use crate::db::Result;

/// The UI zoom range and step, in percent.
pub const ZOOM_MIN: u16 = 50;
pub const ZOOM_MAX: u16 = 300;
pub const ZOOM_STEP: u16 = 10;

/// A Catppuccin flavour. The app's `theme` module holds its colours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Theme {
    #[default]
    Mocha,
    Macchiato,
    Frappe,
    Latte,
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Mocha, Theme::Macchiato, Theme::Frappe, Theme::Latte];

    /// The name settings.toml uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Theme::Mocha => "mocha",
            Theme::Macchiato => "macchiato",
            Theme::Frappe => "frappe",
            Theme::Latte => "latte",
        }
    }

    /// A settings.toml name; anything else is Mocha.
    pub fn parse(name: &str) -> Theme {
        Theme::ALL
            .into_iter()
            .find(|t| t.as_str() == name)
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// UI zoom in percent: `ZOOM_MIN..=ZOOM_MAX`, a multiple of `ZOOM_STEP`.
    pub zoom: u16,
    pub theme: Theme,
    /// Follow the desktop's light/dark preference (`theme = "system"`) instead of `theme`.
    pub system_theme: bool,
    /// Animations jump to their end, whatever the desktop asks for.
    pub reduced_motion: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            zoom: 100,
            theme: Theme::Mocha,
            system_theme: false,
            reduced_motion: false,
        }
    }
}

/// `pct` in range and on a step.
fn snap_zoom(pct: i64) -> u16 {
    let step = i64::from(ZOOM_STEP);
    let snapped = (pct + step / 2).div_euclid(step) * step;
    snapped.clamp(ZOOM_MIN.into(), ZOOM_MAX.into()) as u16
}

impl Settings {
    /// The flavour to draw with: `theme`, or with `system_theme` Latte on a light desktop and
    /// Mocha on a dark one.
    pub fn flavour(&self, system_dark: bool) -> Theme {
        match (self.system_theme, system_dark) {
            (false, _) => self.theme,
            (true, true) => Theme::Mocha,
            (true, false) => Theme::Latte,
        }
    }

    /// Reads `path`. A missing or unreadable file, or a bad value, gives the default.
    pub fn load(path: &Path) -> Settings {
        let mut s = Settings::default();
        let Ok(text) = std::fs::read_to_string(path) else {
            return s;
        };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "zoom" => {
                    if let Ok(pct) = value.parse::<i64>() {
                        s.zoom = snap_zoom(pct);
                    }
                }
                "theme" => {
                    let name = value.trim_matches('"');
                    s.system_theme = name == "system";
                    s.theme = Theme::parse(name);
                }
                "reduced_motion" => s.reduced_motion = value == "true",
                _ => {}
            }
        }
        s
    }

    /// Writes `path`, creating its folder on demand.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::write_atomic(
            path,
            format!(
                "# Worksy settings. UI zoom in percent, {ZOOM_MIN} to {ZOOM_MAX}; theme is mocha,\n\
                 # macchiato, frappe, latte or system (follow the desktop); reduced_motion is true or false.\n\
                 zoom = {}\ntheme = \"{}\"\nreduced_motion = {}\n",
                self.zoom,
                if self.system_theme {
                    "system"
                } else {
                    self.theme.as_str()
                },
                self.reduced_motion
            )
            .as_bytes(),
        )?;
        Ok(())
    }

    /// Steps the zoom by `steps` × `ZOOM_STEP`, staying in range. False when it didn't change.
    pub fn step_zoom(&mut self, steps: i64) -> bool {
        self.set_zoom(i64::from(self.zoom) + steps * i64::from(ZOOM_STEP))
    }

    /// Sets the zoom to `pct`, snapped into range. False when it didn't change.
    pub fn set_zoom(&mut self, pct: i64) -> bool {
        let old = self.zoom;
        self.zoom = snap_zoom(pct);
        self.zoom != old
    }
}

/// Where the settings live: `$XDG_CONFIG_HOME/worksy/settings.toml`, else
/// `~/.config/worksy/settings.toml`. `None` without either.
pub fn settings_file() -> Option<PathBuf> {
    let env = |k| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    resolve_settings_file(env("XDG_CONFIG_HOME"), env("HOME"))
}

fn resolve_settings_file(xdg: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    xdg.filter(|p| p.is_absolute())
        .or_else(|| home.map(|h| h.join(".config")))
        .map(|dir| dir.join("worksy/settings.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_file_follows_xdg() {
        let p = |s: &str| Some(PathBuf::from(s));
        assert_eq!(
            resolve_settings_file(p("/x/cfg"), p("/home/a")),
            p("/x/cfg/worksy/settings.toml")
        );
        // A relative XDG path is ignored, as the spec says.
        assert_eq!(
            resolve_settings_file(p("cfg"), p("/home/a")),
            p("/home/a/.config/worksy/settings.toml")
        );
        assert_eq!(resolve_settings_file(None, None), None);
    }

    #[test]
    fn theme_round_trips_and_falls_back_to_mocha() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        for theme in Theme::ALL {
            for reduced_motion in [false, true] {
                let s = Settings {
                    zoom: 120,
                    theme,
                    system_theme: false,
                    reduced_motion,
                };
                s.save(&path).unwrap();
                assert_eq!(Settings::load(&path), s);
            }
        }
        std::fs::write(&path, "zoom = 90\ntheme = \"solarized\"\n").unwrap();
        assert_eq!(Settings::load(&path).theme, Theme::Mocha);
        std::fs::write(&path, "theme = frappe\n").unwrap();
        assert_eq!(Settings::load(&path).theme, Theme::Frappe);
        // Anything but true leaves motion on.
        std::fs::write(&path, "reduced_motion = yes\n").unwrap();
        assert!(!Settings::load(&path).reduced_motion);
    }
}
