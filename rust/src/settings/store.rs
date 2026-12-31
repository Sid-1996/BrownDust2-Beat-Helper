//! Reading and writing the settings file.
//!
//! The file is TOML: a table per section, typed values and a version at
//! the top. It stays hand editable, so writing it back keeps the comments
//! and the keys the tool does not know.

use std::path::Path;

use toml_edit::{DocumentMut, Item, Table};

use crate::error::SettingsError;
use crate::settings::model::Settings;

/// Read the settings file.
pub fn load(path: &Path) -> Result<Settings, SettingsError> {
    let text = std::fs::read_to_string(path).map_err(|e| SettingsError::Io(e.to_string()))?;
    let settings: Settings =
        toml::from_str(&text).map_err(|e| SettingsError::Parse(e.to_string()))?;
    if settings.schema_version > crate::settings::model::SCHEMA_VERSION {
        // The file was written by a newer build of the tool: this build
        // must not write it back.
        return Err(SettingsError::SchemaTooNew(
            settings.schema_version.to_string(),
        ));
    }
    Ok(settings)
}

/// Write the settings file.
///
/// The comments and the keys the tool does not know survive: the new
/// values are merged into the document that is already there.
pub fn save(path: &Path, settings: &Settings) -> Result<(), SettingsError> {
    // The new values are written as a readable document: one table per
    // section, so the user can find and change a value by hand.
    let text = toml::to_string_pretty(settings).map_err(|e| SettingsError::Parse(e.to_string()))?;
    let new_doc: DocumentMut = text.parse().unwrap_or_default();
    let mut doc = match std::fs::read_to_string(path) {
        Ok(text) => text.parse::<DocumentMut>().unwrap_or_default(),
        Err(_) => DocumentMut::new(),
    };
    merge(doc.as_table_mut(), new_doc.as_table());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| SettingsError::Io(e.to_string()))?;
    }
    std::fs::write(path, doc.to_string()).map_err(|e| SettingsError::Io(e.to_string()))
}

/// Copy the values of `src` into `dst`, keeping the comments of `dst`.
fn merge(dst: &mut Table, src: &Table) {
    for (key, item) in src.iter() {
        match item {
            Item::Table(src_table) => {
                // A table that was an inline table before becomes a table
                // of its own, so the file stays readable.
                if !matches!(dst.get(key), Some(Item::Table(_))) {
                    dst.insert(key, Item::Table(Table::new()));
                }
                if let Some(Item::Table(dst_table)) = dst.get_mut(key) {
                    merge(dst_table, src_table);
                }
            }
            Item::Value(value) => {
                // The comment of the old value belongs to the key, not to
                // the value, so it is carried over.
                let decor = match dst.get(key) {
                    Some(Item::Value(old)) => Some(old.decor().clone()),
                    _ => None,
                };
                let mut new_value = value.clone();
                if let Some(decor) = decor {
                    *new_value.decor_mut() = decor;
                }
                dst.insert(key, Item::Value(new_value));
            }
            Item::ArrayOfTables(tables) => {
                dst.insert(key, Item::ArrayOfTables(tables.clone()));
            }
            Item::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("bd2-store-test-{}-{}", name, std::process::id()));
        p
    }

    #[test]
    fn a_file_survives_the_round_trip() {
        let path = scratch("roundtrip");
        let _ = std::fs::remove_file(&path);

        let mut settings = Settings::default();
        settings.active_mut().unwrap().regions.left.x1 = 0.125;
        settings.active_mut().unwrap().colors.tolerance = 17;
        settings.global.language = "en-US".to_string();
        settings.hotkeys.get_mut("toggle_overlay").unwrap().enabled = false;
        save(&path, &settings).unwrap();

        let back = load(&path).unwrap();
        assert_eq!(back, settings);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn the_comments_of_a_hand_edited_file_survive() {
        let path = scratch("comments");
        std::fs::write(
            &path,
            "# my own notes\nlanguage = \"zh-TW\"\nunknown_key = 42\n",
        )
        .unwrap();

        let mut settings = Settings::default();
        settings.global.language = "en-US".to_string();
        save(&path, &settings).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# my own notes"), "the comment was dropped");
        assert!(
            text.contains("unknown_key = 42"),
            "the unknown key was dropped"
        );
        assert!(text.contains("en-US"), "the value was not written");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn the_file_holds_the_expected_tables() {
        let path = scratch("structure");
        let _ = std::fs::remove_file(&path);
        save(&path, &Settings::default()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        println!("{text}");
        for expected in [
            "schema_version",
            "[global]",
            "[profiles.brown-dust-2]",
            "[profiles.brown-dust-2.regions.left]",
            "[profiles.brown-dust-2.colors]",
            "[profiles.brown-dust-2.keys]",
            "[profiles.brown-dust-2.timings]",
            "[hotkeys.toggle_overlay]",
        ] {
            assert!(text.contains(expected), "the file lacks {expected}: {text}");
        }
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_broken_file_is_reported_and_not_panicked_on() {
        let path = scratch("broken");
        std::fs::write(&path, "this is not toml = = =").unwrap();
        let result = load(&path);
        assert!(result.is_err(), "a broken file must be reported");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_missing_file_is_reported_as_an_io_error() {
        let path = scratch("missing");
        let _ = std::fs::remove_file(&path);
        assert!(load(&path).is_err());
    }
}
