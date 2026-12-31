//! The diagnostic summary the user can hand in.
//!
//! The summary holds the version, the environment, the hotkeys, the state
//! of the capture, the number of refused injections, the last events and
//! the profile in use. It never holds screen content.

use crate::diagnostics::ring::Record;
use crate::lang::Lang;

/// Everything the summary is built from.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    /// The version of the tool.
    pub version: String,
    /// The toolchain the build was made with.
    pub build: String,
    /// The operating system.
    pub os: String,
    /// Whether the tool runs with administrator rights.
    pub elevated: bool,
    /// The language in use.
    pub language: String,
    /// The hotkeys: name, whether they were registered, the error code.
    pub hotkeys: Vec<(String, bool, Option<String>)>,
    /// Whether the capture session is alive.
    pub capture_ok: bool,
    /// The last capture failure.
    pub capture_error: Option<String>,
    /// How many injections Windows refused.
    pub inject_failures: u64,
    /// How many notes were hit.
    pub hits: u64,
    /// The keys the tool holds right now.
    pub held_keys: Vec<u16>,
    /// The keys the player physically holds right now.
    pub human_held_keys: Vec<u16>,
    /// Whether the collaboration arbitration is switched on.
    pub collab_enabled: bool,
    /// How many tool key-ups the arbitration suppressed.
    pub collab_suppressed: u64,
    /// How many blue taps collided with a physical hold.
    pub collab_collisions: u64,
    /// The profile in use.
    pub profile: String,
    /// The last events.
    pub events: Vec<Record>,
    /// The file the events are written to.
    pub log_path: Option<String>,
}

/// Build the summary as plain text.
pub fn build(lang: &Lang, s: &Summary) -> String {
    let mut out = String::new();

    out.push_str(lang.get("report_title"));
    out.push('\n');
    out.push_str(&"-".repeat(40));
    out.push('\n');
    push_line(&mut out, lang.get("report_version"), &s.version);
    push_line(&mut out, lang.get("report_build"), &s.build);
    push_line(
        &mut out,
        lang.get("report_generated"),
        &crate::diagnostics::log::stamp(crate::engine::events::now_ms()),
    );
    push_line(&mut out, lang.get("report_os"), &s.os);
    push_line(
        &mut out,
        lang.get("report_privilege"),
        lang.get(if s.elevated {
            "report_privilege_admin"
        } else {
            "report_privilege_user"
        }),
    );
    push_line(&mut out, lang.get("report_language"), &s.language);
    push_line(
        &mut out,
        lang.get("report_hotkeys"),
        &hotkey_line(lang, &s.hotkeys),
    );
    push_line(&mut out, lang.get("report_capture"), &capture_line(lang, s));
    push_line(
        &mut out,
        lang.get("report_inject_failures"),
        &s.inject_failures.to_string(),
    );
    push_line(&mut out, lang.get("report_hits"), &s.hits.to_string());
    push_line(
        &mut out,
        lang.get("report_held_keys"),
        &held_line(lang, &s.held_keys),
    );
    push_line(
        &mut out,
        lang.get("report_collaboration"),
        &collaboration_line(lang, s),
    );
    push_line(&mut out, lang.get("report_profile"), &s.profile);
    if let Some(path) = &s.log_path {
        push_line(&mut out, lang.get("report_log"), path);
    }

    out.push('\n');
    out.push_str(lang.get("report_events"));
    out.push('\n');
    if s.events.is_empty() {
        out.push_str(lang.get("report_none"));
        out.push('\n');
    } else {
        for e in &s.events {
            out.push_str(&format!(
                "{} [{}] {}\n",
                crate::diagnostics::log::stamp(e.at_ms),
                lang.get(e.kind.label_key()),
                e.detail
            ));
        }
    }
    out
}

/// One line of the summary.
fn push_line(out: &mut String, key: &str, value: &str) {
    out.push_str(key);
    out.push_str(": ");
    out.push_str(value);
    out.push('\n');
}

/// The hotkeys and their state.
fn hotkey_line(lang: &Lang, hotkeys: &[(String, bool, Option<String>)]) -> String {
    if hotkeys.is_empty() {
        return lang.get("report_none").to_string();
    }
    let parts: Vec<String> = hotkeys
        .iter()
        .map(|(key, ok, err)| match err {
            Some(e) if !ok => format!("{} {} ({e})", key, lang.get("hotkey_state_fail")),
            _ => format!("{} {}", key, lang.get("hotkey_state_ok")),
        })
        .collect();
    parts.join("  ")
}

/// The state of the capture.
fn capture_line(lang: &Lang, s: &Summary) -> String {
    let state = lang.get(if s.capture_ok {
        "report_state_ok"
    } else {
        "report_state_fail"
    });
    match &s.capture_error {
        Some(e) => format!("{state} ({e})"),
        None => state.to_string(),
    }
}

/// The keys the tool holds right now.
fn held_line(lang: &Lang, keys: &[u16]) -> String {
    if keys.is_empty() {
        return lang.get("report_none").to_string();
    }
    keys.iter()
        .map(|vk| format!("0x{vk:02X}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The collaboration state: switch, arbitration counters and the keys the
/// player physically holds.
fn collaboration_line(lang: &Lang, s: &Summary) -> String {
    let state = lang.get(if s.collab_enabled {
        "report_on"
    } else {
        "report_off"
    });
    let stats = lang.format(
        "report_collab_stats",
        &[
            ("suppressed", &s.collab_suppressed.to_string()),
            ("collisions", &s.collab_collisions.to_string()),
        ],
    );
    let player_keys = held_line(lang, &s.human_held_keys);
    format!(
        "{state} · {stats} · {}: {player_keys}",
        lang.get("report_player_held")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::events::EventKind;

    fn lang() -> Lang {
        let mut l = Lang::default();
        for (k, v) in [
            ("report_title", "summary"),
            ("report_version", "version"),
            ("report_build", "build"),
            ("report_generated", "generated"),
            ("report_os", "os"),
            ("report_privilege", "privilege"),
            ("report_privilege_admin", "admin"),
            ("report_privilege_user", "user"),
            ("report_language", "language"),
            ("report_hotkeys", "hotkeys"),
            ("report_capture", "capture"),
            ("report_inject_failures", "failures"),
            ("report_hits", "hits"),
            ("report_held_keys", "held"),
            ("report_profile", "profile"),
            ("report_events", "events"),
            ("report_log", "log file"),
            ("report_none", "none"),
            ("report_state_ok", "ok"),
            ("report_state_fail", "failed"),
            ("hotkey_state_ok", "yes"),
            ("hotkey_state_fail", "no"),
            ("event_log", "log"),
        ] {
            l.insert(k, v);
        }
        l
    }

    #[test]
    fn the_summary_holds_the_facts_the_user_needs() {
        let s = Summary {
            version: "v1.0.3".into(),
            build: "rustc 1.101.0".into(),
            os: "Windows".into(),
            elevated: false,
            language: "zh-TW".into(),
            hotkeys: vec![
                ("F1".into(), true, None),
                ("F3".into(), false, Some("0x1".into())),
            ],
            capture_ok: false,
            capture_error: Some("lost".into()),
            inject_failures: 3,
            hits: 42,
            held_keys: vec![0x5A],
            human_held_keys: vec![0xBF],
            collab_enabled: true,
            collab_suppressed: 2,
            collab_collisions: 1,
            profile: "tolerance 10".into(),
            log_path: Some("%LOCALAPPDATA%/log.txt".into()),
            events: vec![Record {
                at_ms: 0,
                kind: EventKind::Log,
                detail: "hello".into(),
            }],
        };
        let text = build(&lang(), &s);
        assert!(text.contains("v1.0.3"), "{text}");
        assert!(text.contains("3"), "{text}");
        assert!(text.contains("42"), "{text}");
        assert!(text.contains("hello"), "{text}");
        assert!(text.contains("lost"), "{text}");
    }

    #[test]
    fn the_summary_holds_no_screen_content() {
        // The summary is built from counters and settings only; there is no
        // field that could carry pixels or colours of the game.
        let s = Summary::default();
        let text = build(&lang(), &s);
        assert!(!text.contains("pixel"), "{text}");
        assert!(!text.contains("frame"), "{text}");
    }
}
