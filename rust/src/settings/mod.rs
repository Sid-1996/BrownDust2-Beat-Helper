//! The settings layer.
//!
//! One file is involved:
//!
//! * `settings.toml` in `%LOCALAPPDATA%\BrownDust2-Beat-Helper` is the
//!   source of truth. It is typed, versioned and hand editable.
//!
//! The ini file of the old AHK build is gone: the decision of 2027-01-01
//! retires the AHK build, so the tool reads and writes the TOML file and
//! nothing else. The values of the old file were carried over into the
//! TOML file once, by hand.
//!
//! `lang/*.ini` holds the texts and stays where it is.

pub mod model;
pub mod paths;
pub mod service;
pub mod store;

use std::path::Path;

pub use model::*;

/// What the loader did.
pub struct LoadOutcome {
    /// The settings to work with.
    pub settings: Settings,
    /// Why the settings file could not be used, if it could not.
    pub error: Option<String>,
}

/// Load the settings, writing the defaults when there is no file yet.
///
/// The TOML file is the source of truth. When it exists it is loaded; a
/// file that cannot be read is reported and the tool starts with the
/// defaults. When it does not exist, the defaults are written, so the
/// user finds a file with the values in it.
pub fn load_or_default(toml_path: &Path) -> LoadOutcome {
    if toml_path.exists() {
        return match store::load(toml_path) {
            Ok(settings) => LoadOutcome {
                settings: settings.sanitized(),
                error: None,
            },
            Err(e) => LoadOutcome {
                settings: Settings::default().sanitized(),
                error: Some(e.to_string()),
            },
        };
    }
    // There is no file yet: the defaults are written.
    let settings = Settings::default().sanitized();
    let error = store::save(toml_path, &settings)
        .err()
        .map(|e| e.to_string());
    LoadOutcome { settings, error }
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

    #[test]
    fn the_defaults_are_written_when_there_is_no_file_yet() {
        let dir = scratch("new");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let toml = dir.join("settings.toml");

        let outcome = load_or_default(&toml);
        assert!(outcome.error.is_none(), "the file must be written");
        assert!(toml.exists(), "the settings file must be written");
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
        assert!(
            !std::fs::read_to_string(&toml)
                .unwrap()
                .contains("legacy_import"),
            "the file must not know the old AHK build any more"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_existing_file_is_loaded_and_left_alone() {
        let dir = scratch("existing");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let toml = dir.join("settings.toml");
        let mut settings = Settings::default();
        settings.active_mut().unwrap().colors.tolerance = 33;
        store::save(&toml, &settings).unwrap();
        let before = std::fs::read_to_string(&toml).unwrap();

        let outcome = load_or_default(&toml);
        assert!(outcome.error.is_none(), "the file must be read");
        assert_eq!(
            outcome.settings.active().unwrap().colors.tolerance,
            33,
            "the values of the file must be used"
        );
        assert_eq!(
            std::fs::read_to_string(&toml).unwrap(),
            before,
            "a file that is there must not be written"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_broken_file_is_reported_and_the_defaults_are_used() {
        let dir = scratch("broken");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let toml = dir.join("settings.toml");
        std::fs::write(&toml, "this is not toml = = =").unwrap();

        let outcome = load_or_default(&toml);
        assert!(outcome.error.is_some(), "a broken file must be reported");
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
