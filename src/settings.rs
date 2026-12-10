//! User settings, persisted as a small JSON file.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::rules::{Rule, RuleSet};

/// Everything the user can configure, except auto-start which lives in the
/// Windows registry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Master switch.
    pub enabled: bool,
    /// Enabled replacement rules.
    pub rules: Vec<Rule>,
    /// Pressing Backspace right after a replacement restores the typed keys.
    pub undo_with_backspace: bool,
    /// Executable names (e.g. `code.exe`) where replacement is disabled.
    pub excluded_apps: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true,
            rules: Rule::ALL.to_vec(),
            undo_with_backspace: true,
            excluded_apps: Vec::new(),
        }
    }
}

impl Settings {
    pub fn rule_set(&self) -> RuleSet {
        self.rules.iter().copied().collect()
    }

    pub fn set_rule(&mut self, rule: Rule, enabled: bool) {
        let mut set = self.rule_set();
        set.set(rule, enabled);
        self.rules = set.iter().collect();
    }

    /// Adds an executable to the exclusion list. Returns `false` if the name
    /// is empty or already present.
    pub fn add_excluded_app(&mut self, name: &str) -> bool {
        let name = normalize_app_name(name);
        if name.is_empty() || self.excluded_apps.contains(&name) {
            return false;
        }
        self.excluded_apps.push(name);
        self.excluded_apps.sort();
        true
    }

    /// Loads settings from `path`.
    ///
    /// Returns `Ok(None)` if the file does not exist yet (first run). A file
    /// that cannot be parsed falls back to defaults rather than failing, so a
    /// corrupted file never prevents the program from starting.
    pub fn load(path: &Path) -> io::Result<Option<Settings>> {
        match fs::read_to_string(path) {
            Ok(text) => {
                let mut settings: Settings = serde_json::from_str(&text).unwrap_or_default();
                settings.sanitize();
                Ok(Some(settings))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Writes settings to `path` atomically (write to a temp file, then rename).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)
    }

    fn sanitize(&mut self) {
        self.rules = self.rule_set().iter().collect();
        let apps = std::mem::take(&mut self.excluded_apps);
        for app in apps {
            self.add_excluded_app(&app);
        }
    }
}

/// Lowercases an executable name and strips any directory part, so `C:\X\Code.EXE`
/// and `code.exe` compare equal.
pub fn normalize_app_name(name: &str) -> String {
    let name = name.trim();
    let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
    file.to_lowercase()
}

/// The default settings file location: `%APPDATA%\UzbekKeyboardHelper\settings.json`
/// on Windows, `$XDG_CONFIG_HOME` or `~/.config` elsewhere.
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("UzbekKeyboardHelper").join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ukh-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn missing_file_is_first_run() {
        assert_eq!(Settings::load(&temp_path("missing")).unwrap(), None);
    }

    #[test]
    fn save_and_load_round_trip() {
        let path = temp_path("roundtrip");
        let mut s = Settings {
            enabled: false,
            ..Settings::default()
        };
        s.set_rule(Rule::Ch, false);
        s.add_excluded_app("C:\\Program Files\\App\\Code.EXE");
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), Some(s));
    }

    #[test]
    fn corrupted_file_falls_back_to_defaults() {
        let path = temp_path("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(Settings::load(&path).unwrap(), Some(Settings::default()));
    }

    #[test]
    fn partial_file_keeps_defaults_for_missing_fields() {
        let path = temp_path("partial");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"enabled": false, "rules": ["sh", "sh"], "excluded_apps": ["A.exe", "a.exe", " "]}"#).unwrap();
        let s = Settings::load(&path).unwrap().unwrap();
        assert!(!s.enabled);
        assert!(s.undo_with_backspace);
        assert_eq!(s.rules, vec![Rule::Sh]);
        assert_eq!(s.excluded_apps, vec!["a.exe".to_string()]);
    }

    #[test]
    fn normalizes_app_names() {
        assert_eq!(normalize_app_name("  C:\\x\\Telegram.exe "), "telegram.exe");
        assert_eq!(normalize_app_name("WORD.EXE"), "word.exe");
        let mut s = Settings::default();
        assert!(s.add_excluded_app("word.exe"));
        assert!(!s.add_excluded_app("WORD.EXE"));
        assert!(!s.add_excluded_app("   "));
    }
}
