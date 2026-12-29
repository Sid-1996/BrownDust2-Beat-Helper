//! Settings file compatible with the AHK version's `Brown_Dust2_Settings.ini`
//! (`[LeftButton]`, `[RightButton]`, `[RapidHit]` sections + `[Settings]`).
//! The Rust build reads and writes the same file so users can swap binaries.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

impl Rect {
    pub const fn new(x1: i32, y1: i32, x2: i32, y2: i32) -> Self {
        Rect { x1, y1, x2, y2 }
    }
    pub fn width(&self) -> i32 {
        self.x2 - self.x1
    }
    pub fn height(&self) -> i32 {
        self.y2 - self.y1
    }
}

/// Default detection regions for 1920x1080 (same as `defaultCoords` in the AHK script).
pub const DEFAULT_LEFT: Rect = Rect::new(122, 733, 322, 871);
pub const DEFAULT_RIGHT: Rect = Rect::new(1607, 741, 1830, 881);
pub const DEFAULT_RAPID: Rect = Rect::new(1605, 1065, 1797, 1079);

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
            if line.starts_with('[') && line.contains(']') {
                section = line[1..line.find(']').unwrap()].trim().to_string();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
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
                    "Language" => Some(s.language = v.to_string()),
                    "EnableBlue" => {
                        parse_bool(v).map(|b| s.enable_blue = b)
                    }
                    "EnablePink" => {
                        parse_bool(v).map(|b| s.enable_pink = b)
                    }
                    "EnableGreen" => {
                        parse_bool(v).map(|b| s.enable_green = b)
                    }
                    _ => None,
                },
                _ => None,
            };
        }
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let r = |name: &str, rect: &Rect| {
            format!(
                "[{name}]\nx1={}\ny1={}\nx2={}\ny2={}\n",
                rect.x1, rect.y1, rect.x2, rect.y2
            )
        };
        let b = |v: bool| if v { 1 } else { 0 };
        let text = format!(
            "{}{}{}[Settings]\nColorVariation={}\nLanguage={}\nEnableBlue={}\nEnablePink={}\nEnableGreen={}\n",
            r("LeftButton", &self.left),
            r("RightButton", &self.right),
            r("RapidHit", &self.rapid),
            self.variation,
            self.language,
            b(self.enable_blue),
            b(self.enable_pink),
            b(self.enable_green),
        );
        std::fs::write(path, text)
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

/// Tolerates a UTF-8 BOM (the AHK-written file has one) and UTF-16 files.
fn read_text(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    let s = String::from_utf8_lossy(&bytes);
    Ok(s.trim_start_matches('\u{feff}').to_string())
}

/// Pick the settings file and language directory. Search order: next to the
/// exe, its parent (release zip layout), then the source tree (dev builds).
pub fn locate() -> (std::path::PathBuf, std::path::PathBuf) {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.to_path_buf());
            if let Some(p) = dir.parent() {
                dirs.push(p.to_path_buf());
            }
        }
    }
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dirs.push(manifest.clone());
    if let Some(root) = manifest.parent() {
        dirs.push(root.to_path_buf());
    }

    let ini_name = "Brown_Dust2_Settings.ini";
    let settings = dirs
        .iter()
        .map(|d| d.join(ini_name))
        .find(|p| p.exists())
        .or_else(|| dirs.first().map(|d| d.join(ini_name)))
        .unwrap_or_else(|| std::path::PathBuf::from(ini_name));
    let lang_dir = dirs
        .iter()
        .map(|d| d.join("lang"))
        .find(|p| p.is_dir())
        .unwrap_or_else(|| std::path::PathBuf::from("lang"));
    (settings, lang_dir)
}
