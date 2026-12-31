# BrownDust2 Beat Helper — Agent Handoff Summary

**Date**: 2026-12-30  
**Branch**: main (uncommitted)  
**Remote**: https://github.com/Sid-1996/BrownDust2-Beat-Helper.git

---

## Current State (All Working)

### ✅ Completed Since Last Commit
| Area | Status |
|------|--------|
| **Overlay drag/resize** | Fixed: native WM_NCHITTEST + per-pixel alpha (ULW), no mouse hook. Centre drag (+130,+95 precise), 4 corners, 4 edges, outside clicks ignored. INI saved correctly. |
| **Admin elevation removed** | Rust build now runs at medium integrity by default. No UAC prompt. `BD2_NO_ADMIN` env var obsolete. Users who need elevated SendInput can still right-click → Run as administrator. |
| **Per-colour detection toggles** | Added `EnableBlue`, `EnablePink`, `EnableGreen` in `[Settings]` (default true). GUI card with 3 checkboxes wired to `actions::set_color_detection`. Disabling green mid-hold drops the key immediately. |
| **GitHub Page + assets** | `docs/index.html` (sky gradient header so cutout logo has no fringe), `assets/slap-logo-badge.png` (sky composite), `assets/slap-cards.png`. README updated with badge images. |
| **Root ini pristine** | `Brown_Dust2_Settings.ini` byte-identical to HEAD (380 B, UTF-16LE BOM + CRLF). |

### 📁 Uncommitted / Untracked Files
```
 M README.md
 M lang/en-US.ini       (+11 keys: detect_title, enable_blue, enable_pink, enable_green, permissions updated)
 M lang/zh-TW.ini       (+11 keys: same)
?? assets/slap-cards.png
?? assets/slap-logo-badge.png
?? assets/slap-logo-original.png
?? assets/slap-logo.png
?? docs/
?? poc/
?? rust/
```

### 🎯 Verified Test Suite (all pass)
```bash
# full hotkey + overlay cycle
python C:\Users\user\AppData\Local\Temp\opencode\bd2-full-test.py
# centre/edge/corner/outside drag
python C:\Users\user\AppData\Local\Temp\opencode\bd2-drag-test.py
# green hold with LL-hook observer (tkinter stimulus)
python C:\Users\user\AppData\Local\Temp\opencode\bd2-green-test2.py
# no-admin launch + F3/F4/F12
python C:\Users\user\AppData\Local\Temp\opencode\bd2-noadmin-test.py
```

### ⚠️ Known Limitations
| Issue | Notes |
|-------|-------|
| F12 global hotkey | Registration fails on this machine (`0x80070581` — another app holds F12). Handler verified via direct `PostMessageW(WM_HOTKEY)` → clean exit rc=0. Now logged via `eprintln!`. |
| Cargo PATH | Builds require `C:\Users\user\scoop\apps\mingw\current\bin` prepended (for `dlltool.exe`). |
| GitHub Pages | Not enabled yet (`gh api …/pages` → 404). After push: Settings → Pages → Deploy from branch `main` / `docs`. |
| Real in-game validation | Synthetic tests only. Actual BrownDust2 hold-note behaviour still pending user test. |

### 🔧 Key Files to Know
| File | Purpose |
|------|---------|
| `rust/src/win.rs` | Hotkey thread, overlays (ULW alpha=1 interior, native WM_NCHITTEST drag/resize). |
| `rust/src/capture.rs` | DXGI detector, priority chain (rapid > pink > blue > green), green hold with 50 ms grace. |
| `rust/src/settings.rs` | INI load/save with new `EnableBlue/Pink/Green` bools (back-compat: missing = true). |
| `rust/src/actions.rs` | `set_color_detection`, `set_tolerance`, `toggle_automation`, `restore_defaults`, `safe_exit`. |
| `rust/ui/app.slint` | GUI: header logo, cards banner, 2×2 buttons, tolerance slider, **new detection-switch card**. |
| `rust/src/main.rs` | Entry: DPI awareness, no forced elevation, Slint callbacks wired. |
| `lang/*.ini` | Added keys: `detect_title`, `enable_blue`, `enable_pink`, `enable_green`, updated `permissions`. |
| `docs/index.html` | GitHub Page (sky gradient header, badge logo, cards strip, download link). |

### 🚀 Next Steps for New Agent
1. **Commit & push** all changes (README, lang/*.ini, assets/, docs/, poc/, rust/).
2. **Enable GitHub Pages**: `gh api -X POST repos/Sid-1996/BrownDust2-Beat-Helper/pages -f source[branch]=main -f source[path]=/docs` or via web UI.
3. **Optional**: Integrate Rust build into `build.ps1` / update AGENTS.md with new workflow.
4. **Optional**: In-game validation of green hold with real chart; if flaky, adjust `GREEN_RELEASE_GRACE`.
5. **Optional**: Resolve F12 conflict UX (show toast if registration fails).

---

*All binaries build clean: `cargo build --release` → `rust/target/release/bd2-beat-helper.exe` (~13.9 MB).*

---

## ⚠️ 2027-01-01 更新（相容層已移除）

- 舊版 AHK 的 INI 設定檔相容層已從程式碼**永久移除**：`rust/src/settings/legacy_ini.rs` 整個刪除，`model.rs` 的 `legacy_import` 欄位與 `LegacyImport` 型別移除，`paths.rs` 的 `legacy_ini_file()` 與 `BD2_SETTINGS_PATH` 移除，`service.rs` 不再把設定鏡像寫回舊 INI。
- 使用者舊版調好的數值已一次性帶入 `%LOCALAPPDATA%\BrownDust2-Beat-Helper\settings.toml`（不含 `legacy_import` 段落）。
- 使用者自己的舊 AHK 檔案（`dist\` 內的 `BrownDust2_Settings.ini` 與 `Brown_Dust2_Settings.bak`）**未被刪改**，雜湊值與帶入前相同。