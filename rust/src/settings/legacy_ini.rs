//! The settings file of the old AHK build.
//!
//! `Brown_Dust2_Settings.ini` (`[LeftButton]`, `[RightButton]`,
//! `[RapidHit]` sections + `[Settings]`) is imported **once**: when the
//! TOML file does not exist yet, the values of this file become the
//! initial values of the new settings. The importer never writes this
//! file, so the old settings survive the import untouched.
//!
//! Afterwards the file is kept in sync as a compatibility mirror, so a
//! user who still runs the AHK build can swap the binaries. Writing it
//! patches the file in place: comments, unknown keys, blank lines, the
//! original line endings and the original encoding (UTF-8, UTF-8 with BOM
//! or UTF-16LE) survive, only the values of the keys this build knows
//! about are replaced.

use crate::core::geometry::Rect;
use crate::display::Display;
use crate::settings::model::{EnabledColors, LegacyImport, NormRect, Settings, DEFAULT_PROFILE_ID};

/// The values of the legacy settings file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacySettings {
    /// The region of the left lane.
    pub left: Rect,
    /// The region of the right lane.
    pub right: Rect,
    /// The region of the rapid-hit row.
    pub rapid: Rect,
    /// The per-channel tolerance of the colour comparison.
    pub variation: i32,
    /// The language pack in use.
    pub language: String,
    /// Whether the blue tap note is looked for.
    pub enable_blue: bool,
    /// Whether the pink long-press note is looked for.
    pub enable_pink: bool,
    /// Whether the green hold note is looked for.
    pub enable_green: bool,
}

impl Default for LegacySettings {
    fn default() -> Self {
        LegacySettings {
            left: crate::core::profile::DEFAULT_LEFT,
            right: crate::core::profile::DEFAULT_RIGHT,
            rapid: crate::core::profile::DEFAULT_RAPID,
            variation: 10,
            language: "zh-TW".into(),
            enable_blue: true,
            enable_pink: true,
            enable_green: true,
        }
    }
}

impl LegacySettings {
    /// Load from `path`, starting from defaults. A missing file yields the
    /// defaults; unknown or malformed entries are skipped (like AHK's
    /// IniRead with a default value).
    pub fn load(path: &std::path::Path) -> LegacySettings {
        let mut s = LegacySettings::default();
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
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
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

/// The values of the legacy file, in the settings of the tool.
///
/// The pixels of the legacy file become fractions of the screen. The
/// resolution the pixels were measured on decides the fractions:
///
/// * The AHK build only ever wrote 1920x1080, so a file whose regions fit
///   into 1920x1080 is read as a file of that resolution.
/// * A file of a newer build holds the pixels of the screen of the user.
///   Such a file does not fit into 1920x1080 (unless the screen is that
///   small), so it is read as a file of the resolution in front of the user.
///
/// Either way the regions land on the same place of the screen, whatever
/// the resolution is.
pub fn import(legacy: &LegacySettings, display: &Display) -> (Settings, Vec<String>) {
    let (rw, rh) = recording_resolution(legacy, display);
    let mut settings = Settings::default();
    let mut items = Vec::new();

    if let Some(profile) = settings.profiles.get_mut(DEFAULT_PROFILE_ID) {
        profile.regions.left = NormRect::from_pixels(legacy.left, rw, rh);
        profile.regions.right = NormRect::from_pixels(legacy.right, rw, rh);
        profile.regions.rapid = NormRect::from_pixels(legacy.rapid, rw, rh);
        profile.colors.tolerance = legacy.variation.clamp(1, 50);
        profile.colors.enabled = EnabledColors {
            blue: legacy.enable_blue,
            pink: legacy.enable_pink,
            green: legacy.enable_green,
        };
        items.push("regions".to_string());
        items.push("tolerance".to_string());
        items.push("colors".to_string());
    }
    if !legacy.language.trim().is_empty() {
        settings.global.language = legacy.language.clone();
        items.push("language".to_string());
    }
    settings.legacy_import = Some(LegacyImport {
        source: "Brown_Dust2_Settings.ini".to_string(),
        items: items.clone(),
    });
    (settings, items)
}

/// The resolution the pixels of the legacy file were measured on.
fn recording_resolution(legacy: &LegacySettings, display: &Display) -> (i32, i32) {
    let fits = |r: &Rect| {
        r.x2 <= crate::settings::model::BASE_WIDTH
            && r.y2 <= crate::settings::model::BASE_HEIGHT
            && r.x1 >= 0
            && r.y1 >= 0
    };
    if fits(&legacy.left) && fits(&legacy.right) && fits(&legacy.rapid) {
        (
            crate::settings::model::BASE_WIDTH,
            crate::settings::model::BASE_HEIGHT,
        )
    } else {
        (display.width.max(1), display.height.max(1))
    }
}

/// The legacy file as the compatibility mirror of the settings.
///
/// The pixels are the ones of the screen in front of the user, so the old
/// build finds the regions where they are.
pub fn mirror(settings: &Settings, display: &Display) -> LegacySettings {
    let regions = settings
        .active()
        .map(|p| p.regions.to_pixels(display.width, display.height))
        .unwrap_or_else(|| {
            crate::settings::model::Regions::defaults().to_pixels(display.width, display.height)
        });
    let (variation, enabled, language) = match settings.active() {
        Some(p) => (
            p.colors.tolerance,
            p.colors.enabled,
            settings.global.language.clone(),
        ),
        None => (
            10,
            EnabledColors {
                blue: true,
                pink: true,
                green: true,
            },
            settings.global.language.clone(),
        ),
    };
    LegacySettings {
        left: regions.left,
        right: regions.right,
        rapid: regions.rapid,
        variation,
        language,
        enable_blue: enabled.blue,
        enable_pink: enabled.pink,
        enable_green: enabled.green,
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
fn read_text(path: &std::path::Path) -> std::io::Result<String> {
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

/// A legacy settings file, as it is written by the AHK build.
#[cfg(test)]
pub const SAMPLE_INI: &str = "; Brown Dust 2 settings\r\n[LeftButton]\r\nx1=122\r\ny1=733\r\nx2=322\r\ny2=871\r\n[RightButton]\r\nx1=1607\r\ny1=741\r\nx2=1830\r\ny2=881\r\n[RapidHit]\r\nx1=1605\r\ny1=1065\r\nx2=1797\r\ny2=1079\r\n[Settings]\r\nColorVariation=15\r\nLanguage=zh-TW\r\n";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::model::BASE_HEIGHT;
    use crate::settings::model::BASE_WIDTH;

    fn scratch(name: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("bd2-legacy-test-{}-{}", name, std::process::id()));
        p
    }

    fn display() -> Display {
        Display {
            width: 2560,
            height: 1440,
            dpi: 144,
        }
    }

    #[test]
    fn save_keeps_comments_unknown_keys_and_crlf() {
        let path = scratch("preserve");
        let original = "; AHK comment\r\nUnknownKey=42\r\n[LeftButton]\r\nx1=1\r\ny1=2\r\nx2=3\r\ny2=4\r\n[Settings]\r\nColorVariation=15\r\nLanguage=zh-TW\r\n";
        std::fs::write(&path, original).unwrap();

        let mut s = LegacySettings::load(&path);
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

        let mut s = LegacySettings::load(&path);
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

        let mut s = LegacySettings::load(&path);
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

        let s = LegacySettings {
            left: Rect::new(1, 2, 3, 4),
            right: Rect::new(5, 6, 7, 8),
            rapid: Rect::new(9, 10, 11, 12),
            variation: 25,
            language: "en-US".into(),
            enable_pink: false,
            ..Default::default()
        };
        s.save(&path).unwrap();

        let back = LegacySettings::load(&path);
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

        let mut s = LegacySettings::load(&path);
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

    #[test]
    fn the_import_takes_the_values_of_the_legacy_file_over() {
        let path = scratch("import");
        std::fs::write(&path, SAMPLE_INI).unwrap();

        let legacy = LegacySettings::load(&path);
        let (settings, items) = import(&legacy, &display());
        let profile = settings.active().unwrap();
        assert_eq!(profile.colors.tolerance, 15);
        assert_eq!(settings.global.language, "zh-TW");
        assert!(items.contains(&"regions".to_string()));
        assert!(items.contains(&"language".to_string()));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn the_imported_pixels_become_fractions_of_the_screen() {
        let path = scratch("fractions");
        std::fs::write(&path, SAMPLE_INI).unwrap();

        let legacy = LegacySettings::load(&path);
        let (settings, _) = import(&legacy, &display());
        let regions = settings.active().unwrap().regions;

        // The file of the AHK build holds the pixels of 1920x1080.
        assert!((regions.left.x1 - 122.0 / 1920.0).abs() < 1e-6);
        assert!((regions.left.y1 - 733.0 / 1080.0).abs() < 1e-6);
        assert!((regions.rapid.y2 - 1079.0 / 1080.0).abs() < 1e-6);

        // On another resolution the region keeps its place on the screen.
        let at_1440p = regions.left.to_pixels(2560, 1440);
        assert_eq!(at_1440p.x1, 163);
        assert_eq!(at_1440p.y1, 977);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_file_of_a_bigger_screen_is_read_as_a_file_of_that_screen() {
        let legacy = LegacySettings {
            left: Rect::new(163, 977, 429, 1161),
            right: Rect::new(2142, 988, 2440, 1174),
            rapid: Rect::new(2140, 1420, 2396, 1438),
            ..Default::default()
        };
        let (settings, _) = import(&legacy, &display());
        let regions = settings.active().unwrap().regions;
        assert!((regions.left.x1 - 163.0 / 2560.0).abs() < 1e-6);
        let back = regions.left.to_pixels(2560, 1440);
        assert_eq!(back.x1, 163);
        assert_eq!(back.y1, 977);
    }

    #[test]
    fn the_import_does_not_write_the_legacy_file() {
        let path = scratch("untouched");
        let original = SAMPLE_INI.as_bytes();
        std::fs::write(&path, original).unwrap();

        let legacy = LegacySettings::load(&path);
        let _ = import(&legacy, &display());

        let after = std::fs::read(&path).unwrap();
        assert_eq!(after, original, "the legacy file must not be touched");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn the_mirror_holds_the_pixels_of_the_screen_in_front_of_the_user() {
        let mut settings = Settings::default();
        settings.active_mut().unwrap().colors.tolerance = 21;
        let legacy = mirror(&settings, &display());
        assert_eq!(legacy.left.x1, 163);
        assert_eq!(legacy.variation, 21);
        assert_eq!(legacy.language, "zh-TW");
    }

    #[test]
    fn the_reference_resolution_is_the_one_of_the_ahk_build() {
        assert_eq!(BASE_WIDTH, 1920);
        assert_eq!(BASE_HEIGHT, 1080);
    }
}
