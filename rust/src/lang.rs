//! Language packs in `lang/*.ini` — plain `key=value`, no sections, `` `n ``
//! in values becomes a newline (same format the AHK version reads).
//! `GetText(key)` falls back to the key itself when missing.

use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Default)]
pub struct Lang {
    entries: HashMap<String, String>,
}

impl Lang {
    pub fn load(lang_dir: &Path, code: &str) -> Lang {
        let mut l = Lang::default();
        for code in [code, "zh-TW"] {
            if let Ok(text) = std::fs::read_to_string(lang_dir.join(format!("{code}.ini"))) {
                l.entries = parse(&text);
                if !l.entries.is_empty() {
                    break;
                }
            }
        }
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
    let Ok(entries) = std::fs::read_dir(lang_dir) else { return out };
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) != Some("ini") {
            continue;
        }
        let Some(code) = p.file_stem().and_then(|s| s.to_str()) else { continue };
        let name = std::fs::read_to_string(&p)
            .ok()
            .and_then(|t| parse(&t).remove("language_name"))
            .unwrap_or_else(|| code.to_string());
        out.push((code.to_string(), name));
    }
    out.sort();
    out
}
