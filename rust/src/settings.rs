//! Settings file compatible with the AHK version's `Brown_Dust2_Settings.ini`
//! (`[LeftButton]`, `[RightButton]`, `[RapidHit]` sections + `[Settings]`).
//! The Rust build reads and writes the same file so users can swap binaries.
//!
//! Saving patches the file in place: comments, unknown keys, blank lines,
//! the original line endings and the original encoding (UTF-8, UTF-8 with
//! BOM or UTF-16LE) survive, only the values of the keys this build knows
//! about are replaced.

use crate::core::profile::{EnabledColors, GameProfile, Regions};
use std::path::{Path, PathBuf};

/// The detection rectangle of the settings file. The geometry lives in the
/// core, so both layers speak the same type.
pub use crate::core::geometry::Rect;

/// Default detection regions for 1920x1080 (same as `defaultCoords` in the AHK script).
pub use crate::core::profile::{DEFAULT_LEFT, DEFAULT_RAPID, DEFAULT_RIGHT};

#[derive(Clone, Debug)]
pub struct Settings {
    pub left: Rect,
    pub right: Rect,
    pub rapid: Rect,
    pub variation: i32,
    pub language: String,
    /// Per-colour detection switches (Rust-only keys; the AHK build ignores
    /// unknown ini keys). Missing keys default to enabled.
    pub enable_blue: bool,
    pub enable_pink: bool,
    pub enable_green: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            left: DEFAULT_LEFT,
            right: DEFAULT_RIGHT,
            rapid: DEFAULT_RAPID,
            variation: 10,
            language: "zh-TW".into(),
            enable_blue: true,
            enable_pink: true,
            enable_green: true,
        }
    }
}

/// The settings as the game profile the core works with.
///
/// Only the values the settings file holds are taken over; colours, keys
/// and timings stay at the values the tool has always used. Moving them
/// into a profile file is Phase 3 work.
impl From<&Settings> for GameProfile {
    fn from(s: &Settings) -> Self {
        GameProfile {
            regions: Regions {
                left: s.left,
                right: s.right,
                rapid: s.rapid,
            },
            tolerance: s.variation,
            enabled: EnabledColors {
                blue: s.enable_blue,
                pink: s.enable_pink,
                green: s.enable_green,
            },
            ..GameProfile::default()
        }
    }
}

impl Settings {
    /// Load from `path`, starting from defaults. A missing file yields the
    /// defaults; unknown or malformed entries are skipped (like AHK's IniRead
    /// with a default value).
    pub fn load(path: &Path) -> Settings {
        let mut s = Settings::default();
        let Ok(text) = read_text(path) else { return s };
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                if let Some(end) = line.find(']') {
                    section = line[1..end].trim().to_string();
                    continue;
                }
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            let n = || v.parse::<i32>().ok();
            let rect = |r: &mut Rect| match k {
                "x1" => n().map(|n| r.x1 = n),
                "y1" => n().map(|n| r.y1 = n),
                "x2" => n().map(|n| r.x2 = n),
                "y2" => n().map(|n| r.y2 = n),
                _ => None,
            };
            match section.as_str() {
                "LeftButton" => rect(&mut s.left),
                "RightButton" => rect(&mut s.right),
                "RapidHit" => rect(&mut s.rapid),
                "Settings" => match k {
                    "ColorVariation" => n().map(|n| s.variation = n.clamp(1, 50)),
                    "Language" => {
                        s.language = v.to_string();
                        Some(())
                    }
                    "EnableBlue" => parse_bool(v).map(|b| s.enable_blue = b),
                    "EnablePink" => parse_bool(v).map(|b| s.enable_pink = b),
                    "EnableGreen" => parse_bool(v).map(|b| s.enable_green = b),
                    _ => None,
                },
                _ => None,
            };
        }
        s
    }

    /// Write the settings back to `path`.
    ///
    /// The existing file is patched in place: comments, unknown keys, blank
    /// lines, line endings and the original encoding are kept. Only the
    /// values of the known keys are replaced; keys that do not exist yet are
    /// appended to their section. A file that does not exist yet is created
    /// with the same layout the AHK build used (CRLF, UTF-8 without BOM).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let existing = std::fs::read(path).ok();
        let (text, encoding) = match existing {
            Some(bytes) => decode_bytes(&bytes),
            None => (String::new(), Encoding::Utf8),
        };
        let mut doc = IniDoc::parse(&text);
        doc.set_value("LeftButton", "x1", &self.left.x1.to_string());
        doc.set_value("LeftButton", "y1", &self.left.y1.to_string());
        doc.set_value("LeftButton", "x2", &self.left.x2.to_string());
        doc.set_value("LeftButton", "y2", &self.left.y2.to_string());
        doc.set_value("RightButton", "x1", &self.right.x1.to_string());
        doc.set_value("RightButton", "y1", &self.right.y1.to_string());
        doc.set_value("RightButton", "x2", &self.right.x2.to_string());
        doc.set_value("RightButton", "y2", &self.right.y2.to_string());
        doc.set_value("RapidHit", "x1", &self.rapid.x1.to_string());
        doc.set_value("RapidHit", "y1", &self.rapid.y1.to_string());
        doc.set_value("RapidHit", "x2", &self.rapid.x2.to_string());
        doc.set_value("RapidHit", "y2", &self.rapid.y2.to_string());
        doc.set_value("Settings", "ColorVariation", &self.variation.to_string());
        doc.set_value("Settings", "Language", &self.language);
        doc.set_value("Settings", "EnableBlue", bool_key(self.enable_blue));
        doc.set_value("Settings", "EnablePink", bool_key(self.enable_pink));
        doc.set_value("Settings", "EnableGreen", bool_key(self.enable_green));
        std::fs::write(path, encode_bytes(&doc.to_text(), encoding))
    }
}

fn bool_key(v: bool) -> &'static str {
    if v {
        "1"
    } else {
        "0"
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

/// Encoding of the settings file. The AHK build wrote UTF-16LE with BOM,
/// newer files are UTF-8; whatever is found is written back unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
}

/// Line terminator of a single line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Eol {
    Crlf,
    Lf,
    Cr,
}

impl Eol {
    fn as_str(self) -> &'static str {
        match self {
            Eol::Crlf => "\r\n",
            Eol::Lf => "\n",
            Eol::Cr => "\r",
        }
    }
}

/// One line of the ini file, terminator kept separately so it can be
/// written back exactly as it was found.
#[derive(Clone, Debug)]
struct Line {
    text: String,
    eol: Option<Eol>,
}

/// The ini file as a list of lines, with helpers that patch single keys
/// without touching anything else.
#[derive(Clone, Debug)]
struct IniDoc {
    lines: Vec<Line>,
}

impl IniDoc {
    fn parse(text: &str) -> IniDoc {
        IniDoc {
            lines: split_lines(text),
        }
    }

    fn to_text(&self) -> String {
        let mut out = String::new();
        for l in &self.lines {
            out.push_str(&l.text);
            if let Some(e) = l.eol {
                out.push_str(e.as_str());
            }
        }
        out
    }

    /// The terminator used by most lines of the document; new lines use it
    /// so a patched file keeps a single line-ending style.
    fn dominant_eol(&self) -> Eol {
        let (mut crlf, mut lf, mut cr) = (0usize, 0usize, 0usize);
        for l in &self.lines {
            match l.eol {
                Some(Eol::Crlf) => crlf += 1,
                Some(Eol::Lf) => lf += 1,
                Some(Eol::Cr) => cr += 1,
                None => {}
            }
        }
        if crlf == 0 && lf == 0 && cr == 0 {
            // Empty document: the AHK build wrote CRLF.
            return Eol::Crlf;
        }
        if crlf >= lf && crlf >= cr {
            Eol::Crlf
        } else if lf >= cr {
            Eol::Lf
        } else {
            Eol::Cr
        }
    }

    /// Index of the section header and of its last line.
    fn find_section(&self, section: &str) -> Option<(usize, usize)> {
        let mut header = None;
        let mut last = None;
        let mut current = String::new();
        for (i, l) in self.lines.iter().enumerate() {
            let t = l.text.trim();
            if t.starts_with('[') {
                current = match t.find(']') {
                    Some(end) => t[1..end].trim().to_string(),
                    None => String::new(),
                };
                if header.is_none() && current.eq_ignore_ascii_case(section) {
                    header = Some(i);
                }
            }
            if current.eq_ignore_ascii_case(section) {
                last = Some(i);
            }
        }
        header.map(|h| (h, last.unwrap_or(h)))
    }

    /// Replace the value of `key` in `section`, appending the key to the
    /// section (or the section itself) when it is not there yet.
    fn set_value(&mut self, section: &str, key: &str, value: &str) {
        if let Some((header, last)) = self.find_section(section) {
            for line in self.lines.iter_mut().take(last + 1).skip(header + 1) {
                if let Some(eq) = key_equals(&line.text, key) {
                    let tail = trailing_ws(&line.text[eq + 1..]);
                    line.text = format!("{}{}{}", &line.text[..=eq], value, tail);
                    return;
                }
            }
            let eol = self.dominant_eol();
            self.insert_line(last + 1, &format!("{}={}", key, value), eol);
            return;
        }
        let eol = self.dominant_eol();
        self.append_section(section, key, value, eol);
    }

    fn insert_line(&mut self, at: usize, text: &str, eol: Eol) {
        if at > 0 {
            if let Some(prev) = self.lines.get_mut(at - 1) {
                if prev.eol.is_none() {
                    prev.eol = Some(eol);
                }
            }
        }
        self.lines.insert(
            at,
            Line {
                text: text.to_string(),
                eol: Some(eol),
            },
        );
    }

    fn append_section(&mut self, section: &str, key: &str, value: &str, eol: Eol) {
        if let Some(last) = self.lines.last_mut() {
            if last.eol.is_none() {
                last.eol = Some(eol);
            }
        }
        self.lines.push(Line {
            text: format!("[{}]", section),
            eol: Some(eol),
        });
        self.lines.push(Line {
            text: format!("{}={}", key, value),
            eol: Some(eol),
        });
    }
}

/// Split text into lines, keeping every terminator.
fn split_lines(text: &str) -> Vec<Line> {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                let (eol, len) = if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    (Eol::Crlf, 2)
                } else {
                    (Eol::Cr, 1)
                };
                lines.push(Line {
                    text: text[start..i].to_string(),
                    eol: Some(eol),
                });
                i += len;
                start = i;
            }
            b'\n' => {
                lines.push(Line {
                    text: text[start..i].to_string(),
                    eol: Some(Eol::Lf),
                });
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < bytes.len() {
        lines.push(Line {
            text: text[start..].to_string(),
            eol: None,
        });
    }
    lines
}

/// Position of the '=' of `key = value`, or None when the line is not that
/// key. Comment lines never match.
fn key_equals(text: &str, key: &str) -> Option<usize> {
    let trimmed = text.trim_start();
    if trimmed.starts_with(';') || trimmed.starts_with('#') {
        return None;
    }
    let eq = trimmed.find('=')?;
    if trimmed[..eq].trim().eq_ignore_ascii_case(key) {
        Some(text.len() - trimmed.len() + eq)
    } else {
        None
    }
}

/// Trailing whitespace of a value, kept when the value is replaced.
fn trailing_ws(s: &str) -> &str {
    &s[s.trim_end().len()..]
}

/// Tolerates a UTF-8 BOM (the AHK-written file has one) and UTF-16 files.
fn read_text(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(decode_bytes(&bytes).0)
}

/// Decode the settings file and remember its encoding so it can be written
/// back in the same form.
fn decode_bytes(bytes: &[u8]) -> (String, Encoding) {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let body = &bytes[2..];
        let even = body.len() - body.len() % 2;
        let units: Vec<u16> = body[..even]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return (String::from_utf16_lossy(&units), Encoding::Utf16Le);
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return (
            String::from_utf8_lossy(&bytes[3..]).to_string(),
            Encoding::Utf8Bom,
        );
    }
    (String::from_utf8_lossy(bytes).to_string(), Encoding::Utf8)
}

/// Encode text with the encoding the file was read with.
fn encode_bytes(text: &str, encoding: Encoding) -> Vec<u8> {
    match encoding {
        Encoding::Utf8 => text.as_bytes().to_vec(),
        Encoding::Utf8Bom => {
            let mut out = vec![0xEF, 0xBB, 0xBF];
            out.extend_from_slice(text.as_bytes());
            out
        }
        Encoding::Utf16Le => {
            let mut out = vec![0xFF, 0xFE];
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            out
        }
    }
}

/// Pick the settings file and language directory.
///
/// The settings file lives next to the executable (the release zip layout),
/// so neither a dev build nor a release build run from the source tree
/// rewrites the settings file that is tracked in the repository.
/// `BD2_SETTINGS_PATH` overrides the location entirely.
/// The language packs are additionally looked up in the source tree, because
/// a dev build has no `lang/` next to its executable.
pub fn locate() -> (PathBuf, PathBuf) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.to_path_buf());
            if let Some(p) = dir.parent() {
                dirs.push(p.to_path_buf());
            }
        }
    }
    let mut lang_dirs = dirs.clone();
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    lang_dirs.push(manifest.clone());
    if let Some(root) = manifest.parent() {
        lang_dirs.push(root.to_path_buf());
    }

    let ini_name = "Brown_Dust2_Settings.ini";
    let settings = match std::env::var_os("BD2_SETTINGS_PATH") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => dirs
            .iter()
            .map(|d| d.join(ini_name))
            .find(|p| p.exists())
            .or_else(|| dirs.first().map(|d| d.join(ini_name)))
            .unwrap_or_else(|| PathBuf::from(ini_name)),
    };
    let lang_dir = lang_dirs
        .iter()
        .map(|d| d.join("lang"))
        .find(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("lang"));
    (settings, lang_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch file in the temp directory; never the tracked settings file.
    fn scratch(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("bd2-settings-test-{}-{}", name, std::process::id()));
        p
    }

    #[test]
    fn save_keeps_comments_unknown_keys_and_crlf() {
        let path = scratch("preserve");
        let original = "; AHK comment\r\nUnknownKey=42\r\n[LeftButton]\r\nx1=1\r\ny1=2\r\nx2=3\r\ny2=4\r\n[Settings]\r\nColorVariation=15\r\nLanguage=zh-TW\r\n";
        std::fs::write(&path, original).unwrap();

        let mut s = Settings::load(&path);
        s.left = Rect::new(10, 20, 30, 40);
        s.variation = 22;
        s.save(&path).unwrap();

        let out = std::fs::read_to_string(&path).unwrap();
        assert!(out.contains("; AHK comment"), "comment dropped: {out:?}");
        assert!(
            out.contains("UnknownKey=42"),
            "unknown key dropped: {out:?}"
        );
        assert!(
            out.contains("x1=10") && out.contains("y2=40"),
            "value not written: {out:?}"
        );
        assert!(
            out.contains("ColorVariation=22"),
            "variation not written: {out:?}"
        );
        assert!(out.contains("Language=zh-TW"), "language dropped: {out:?}");
        assert!(
            !out.replace("\r\n", "").contains('\n'),
            "bare LF introduced: {out:?}"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn save_keeps_utf16_encoding() {
        let path = scratch("utf16");
        let text = "[Settings]\r\nColorVariation=15\r\nLanguage=zh-TW\r\n";
        let mut bytes = vec![0xFFu8, 0xFE];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        std::fs::write(&path, &bytes).unwrap();

        let mut s = Settings::load(&path);
        s.variation = 33;
        s.save(&path).unwrap();

        let raw = std::fs::read(&path).unwrap();
        assert!(raw.starts_with(&[0xFF, 0xFE]), "UTF-16 BOM lost");
        assert!(raw.len() % 2 == 0, "odd byte count");
        let units: Vec<u16> = raw[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let out = String::from_utf16_lossy(&units);
        assert!(
            out.contains("ColorVariation=33"),
            "value not written: {out:?}"
        );
        assert!(out.contains("Language=zh-TW"), "language dropped: {out:?}");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn save_adds_missing_key_to_existing_section() {
        let path = scratch("missing");
        std::fs::write(&path, "[Settings]\r\nColorVariation=15\r\n").unwrap();

        let mut s = Settings::load(&path);
        s.enable_blue = false;
        s.save(&path).unwrap();

        let out = std::fs::read_to_string(&path).unwrap();
        let settings_at = out.find("[Settings]").unwrap();
        let tail = &out[settings_at..];
        assert!(
            tail.contains("EnableBlue=0"),
            "missing key not added: {out:?}"
        );
        assert!(
            !out.contains("[Settings]\r\n[Settings]"),
            "section duplicated: {out:?}"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn save_of_new_file_round_trips() {
        let path = scratch("new");
        let _ = std::fs::remove_file(&path);

        let s = Settings {
            left: Rect::new(1, 2, 3, 4),
            right: Rect::new(5, 6, 7, 8),
            rapid: Rect::new(9, 10, 11, 12),
            variation: 25,
            language: "en-US".into(),
            enable_pink: false,
            ..Default::default()
        };
        s.save(&path).unwrap();

        let back = Settings::load(&path);
        assert_eq!(back.left, Rect::new(1, 2, 3, 4));
        assert_eq!(back.right, Rect::new(5, 6, 7, 8));
        assert_eq!(back.rapid, Rect::new(9, 10, 11, 12));
        assert_eq!(back.variation, 25);
        assert_eq!(back.language, "en-US");
        assert!(!back.enable_pink);
        assert!(back.enable_blue && back.enable_green);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn save_keeps_utf8_bom() {
        let path = scratch("bom");
        let mut bytes = vec![0xEFu8, 0xBB, 0xBF];
        bytes.extend_from_slice(b"[Settings]\r\nColorVariation=15\r\n");
        std::fs::write(&path, &bytes).unwrap();

        let mut s = Settings::load(&path);
        s.variation = 44;
        s.save(&path).unwrap();

        let raw = std::fs::read(&path).unwrap();
        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]), "UTF-8 BOM lost");
        let out = String::from_utf8_lossy(&raw[3..]).to_string();
        assert!(
            out.contains("ColorVariation=44"),
            "value not written: {out:?}"
        );
        std::fs::remove_file(&path).ok();
    }
}
