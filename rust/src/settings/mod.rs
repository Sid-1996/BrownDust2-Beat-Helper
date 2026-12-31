//! The settings layer.
//!
//! Three files are involved:
//!
//! * `settings.toml` in `%LOCALAPPDATA%\BrownDust2-Beat-Helper` is the
//!   source of truth. It is typed, versioned and hand editable.
//! * `Brown_Dust2_Settings.ini` is the file of the old AHK build. It is
//!   imported **once** — when the TOML file does not exist yet — and the
//!   import never writes it. Afterwards it is kept in sync as a
//!   compatibility mirror.
//! * `lang/*.ini` holds the texts and stays where it is.

pub mod legacy_ini;
pub mod model;
pub mod paths;
pub mod service;
pub mod store;

use std::path::Path;

pub use model::*;

use crate::display::Display;

/// What the loader did.
pub struct LoadOutcome {
    /// The settings to work with.
    pub settings: Settings,
    /// The items that came from the legacy ini file. Empty when there was
    /// no import, because the TOML file already existed.
    pub imported: Vec<String>,
    /// Why the settings file could not be used, if it could not.
    pub error: Option<String>,
}

/// Load the settings, importing the legacy ini file once.
///
/// The TOML file is the source of truth: when it exists it is loaded and
/// the legacy file is left alone. When it does not exist and a legacy ini
/// file does, the legacy file is imported once and the TOML file is
/// written; from then on the import never happens again.
pub fn load_or_import(toml_path: &Path, ini_path: &Path, display: &Display) -> LoadOutcome {
    if toml_path.exists() {
        return match store::load(toml_path) {
            Ok(settings) => LoadOutcome {
                settings: settings.sanitized(),
                imported: Vec::new(),
                error: None,
            },
            Err(e) => LoadOutcome {
                settings: Settings::default().sanitized(),
                imported: Vec::new(),
                error: Some(e.to_string()),
            },
        };
    }
    let mut imported = Vec::new();
    let mut settings = Settings::default();
    if ini_path.exists() {
        let legacy = legacy_ini::LegacySettings::load(ini_path);
        let (from_legacy, items) = legacy_ini::import(&legacy, display);
        settings = from_legacy;
        imported = items;
    }
    // The TOML file is written; the legacy file is not touched by the
    // import, so the old settings survive it unchanged.
    let error = store::save(toml_path, &settings)
        .err()
        .map(|e| e.to_string());
    LoadOutcome {
        settings: settings.sanitized(),
        imported,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "bd2-settings-mod-test-{}-{}",
            name,
            std::process::id()
        ));
        p
    }

    fn display() -> Display {
        Display {
            width: 1920,
            height: 1080,
            dpi: 96,
        }
    }

    #[test]
    fn the_legacy_file_is_imported_once() {
        let dir = scratch("once");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ini = dir.join("Brown_Dust2_Settings.ini");
        let toml = dir.join("settings.toml");
        std::fs::write(&ini, legacy_ini::SAMPLE_INI).unwrap();

        let first = load_or_import(&toml, &ini, &display());
        assert!(!first.imported.is_empty(), "the first start imports");
        assert!(toml.exists(), "the settings file must be written");
        assert_eq!(
            first
                .settings
                .active()
                .unwrap()
                .regions
                .left
                .to_pixels(1920, 1080),
            crate::core::profile::DEFAULT_LEFT
        );

        // The second start finds the settings file and does not import.
        std::fs::write(&ini, "[LeftButton]\r\nx1=1\r\ny1=2\r\nx2=3\r\ny2=4\r\n").unwrap();
        let second = load_or_import(&toml, &ini, &display());
        assert!(
            second.imported.is_empty(),
            "the import must not happen twice"
        );
        assert_eq!(
            second
                .settings
                .active()
                .unwrap()
                .regions
                .left
                .to_pixels(1920, 1080),
            crate::core::profile::DEFAULT_LEFT,
            "the values of the settings file must not be overwritten"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_import_leaves_the_legacy_file_untouched() {
        let dir = scratch("untouched");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ini = dir.join("Brown_Dust2_Settings.ini");
        let toml = dir.join("settings.toml");
        let original = legacy_ini::SAMPLE_INI.as_bytes();
        std::fs::write(&ini, original).unwrap();

        let _ = load_or_import(&toml, &ini, &display());
        assert_eq!(std::fs::read(&ini).unwrap(), original);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn without_a_legacy_file_the_defaults_are_used() {
        let dir = scratch("defaults");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ini = dir.join("Brown_Dust2_Settings.ini");
        let toml = dir.join("settings.toml");

        let outcome = load_or_import(&toml, &ini, &display());
        assert!(outcome.imported.is_empty());
        assert_eq!(
            outcome
                .settings
                .active()
                .unwrap()
                .regions
                .left
                .to_pixels(1920, 1080),
            crate::core::profile::DEFAULT_LEFT
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
