//! Language packs in `lang/*.ini` — plain `key=value`, no sections, `` `n ```
//! in values becomes a newline (same format the AHK version reads).
//! `GetText(key)` falls back to the key itself when missing.

use std::collections::HashMap;
use std::path::Path;

/// Shown when no language pack could be read at all. The pack cannot
/// provide its own wording in that case, so only the file to restore is
/// named here; every other message comes from `lang/*.ini`.
pub const LANG_LOAD_FAIL_HINT: &str = "[lang]";

#[derive(Debug, Default)]
pub struct Lang {
    entries: HashMap<String, String>,
    /// True when no language pack could be loaded at all.
    pub failed: bool,
    /// The language code the user asked for, when it was not available and
    /// the fallback pack had to be used instead.
    pub fallback_from: Option<String>,
}

impl Lang {
    /// Load the pack for `code`, falling back to `zh-TW` when the
    /// requested pack is missing or empty.
    pub fn load(lang_dir: &Path, code: &str) -> Lang {
        let mut l = Lang::default();
        for (index, c) in [code, "zh-TW"].iter().enumerate() {
            let path = lang_dir.join(format!("{c}.ini"));
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let entries = parse(&text);
            if entries.is_empty() {
                continue;
            }
            l.entries = entries;
            if index == 1 {
                l.fallback_from = Some(code.to_string());
            }
            break;
        }
        l.failed = l.entries.is_empty();
        l
    }

    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.entries.get(key).map(String::as_str).unwrap_or(key)
    }

    pub fn version(&self) -> &str {
        self.get("version")
    }
}

fn parse(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().replace("`n", "\n"));
        }
    }
    map
}

/// One entry per `*.ini` in the language directory. The display name comes
/// from the pack's `language_name` key, falling back to the file name.
pub fn list(lang_dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let Ok(entries) = std::fs::read_dir(lang_dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) != Some("ini") {
            continue;
        }
        let Some(code) = p.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let name = std::fs::read_to_string(&p)
            .ok()
            .and_then(|t| parse(&t).remove("language_name"))
            .unwrap_or_else(|| code.to_string());
        out.push((code.to_string(), name));
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("bd2-lang-test-{}-{}", name, std::process::id()));
        p
    }

    #[test]
    fn missing_pack_is_reported_as_failed() {
        let dir = scratch("missing");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let l = Lang::load(&dir, "en-US");
        assert!(l.failed, "missing pack must be reported");
        assert!(l.fallback_from.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn fallback_pack_is_reported_with_the_requested_code() {
        let dir = scratch("fallback");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("zh-TW.ini"),
            "title=測試\nlanguage_name=繁體中文\n",
        )
        .unwrap();
        let l = Lang::load(&dir, "en-US");
        assert!(!l.failed, "fallback pack must not count as failure");
        assert_eq!(l.fallback_from.as_deref(), Some("en-US"));
        assert_eq!(l.get("title"), "測試");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn empty_pack_falls_back_to_the_default_one() {
        let dir = scratch("empty");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("en-US.ini"), "; only a comment\n").unwrap();
        std::fs::write(dir.join("zh-TW.ini"), "title=測試\n").unwrap();
        let l = Lang::load(&dir, "en-US");
        assert!(!l.failed);
        assert_eq!(l.fallback_from.as_deref(), Some("en-US"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
