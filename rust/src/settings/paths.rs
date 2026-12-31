//! Where the files of the tool live.
//!
//! The settings file belongs to the user, not to the repository: it goes
//! into the local application data of the machine. The legacy ini file of
//! the AHK build stays next to the executable (the layout of the release
//! zip), so a dev build never rewrites the file that is tracked in the
//! repository.

use std::path::PathBuf;

/// The directory of the tool in the local application data.
pub fn local_app_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("BrownDust2-Beat-Helper")
}

/// The settings file: the source of truth.
pub fn settings_file() -> PathBuf {
    match std::env::var_os("BD2_TOML_PATH") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => local_app_dir().join("settings.toml"),
    }
}

/// The directory of the log files.
pub fn log_dir() -> PathBuf {
    local_app_dir().join("logs")
}

/// The directories the executable may live in.
fn exe_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.to_path_buf());
            if let Some(p) = dir.parent() {
                dirs.push(p.to_path_buf());
            }
        }
    }
    dirs
}

/// The legacy ini file of the AHK build.
///
/// `BD2_SETTINGS_PATH` overrides the location entirely.
pub fn legacy_ini_file() -> PathBuf {
    let ini_name = "BrownDust2_Settings.ini";
    match std::env::var_os("BD2_SETTINGS_PATH") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => {
            let dirs = exe_dirs();
            dirs.iter()
                .map(|d| d.join(ini_name))
                .find(|p| p.exists())
                .or_else(|| dirs.first().map(|d| d.join(ini_name)))
                .unwrap_or_else(|| PathBuf::from(ini_name))
        }
    }
}

/// The directory of the language packs.
///
/// The packs are looked up in the source tree as well, because a dev build
/// has no `lang/` next to its executable.
pub fn lang_dir() -> PathBuf {
    let mut dirs = exe_dirs();
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dirs.push(manifest.clone());
    if let Some(root) = manifest.parent() {
        dirs.push(root.to_path_buf());
    }
    dirs.iter()
        .map(|d| d.join("lang"))
        .find(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("lang"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_file_lives_in_the_local_application_data() {
        let path = settings_file();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name, "settings.toml");
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        assert!(
            !path.starts_with(&repo),
            "the settings file must not be written into the repository"
        );
    }

    #[test]
    fn the_log_directory_lives_next_to_the_settings_file() {
        let dir = log_dir();
        assert!(dir.ends_with("logs"));
        assert!(dir.starts_with(local_app_dir()));
    }
}
