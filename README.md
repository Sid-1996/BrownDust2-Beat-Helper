# BrownDust2 Beat Helper

![GitHub all releases](https://img.shields.io/github/downloads/Sid-1996/BrownDust2-Beat-Helper/total?label=Downloads&style=flat-square)
![GitHub stars](https://img.shields.io/github/stars/Sid-1996/BrownDust2-Beat-Helper?style=flat-square)
![GitHub forks](https://img.shields.io/github/forks/Sid-1996/BrownDust2-Beat-Helper?style=flat-square)
![GitHub issues](https://img.shields.io/github/issues/Sid-1996/BrownDust2-Beat-Helper?style=flat-square)
![GitHub pull requests](https://img.shields.io/github/issues-pr/Sid-1996/BrownDust2-Beat-Helper?style=flat-square)
![GitHub license](https://img.shields.io/github/license/Sid-1996/BrownDust2-Beat-Helper?style=flat-square)
![GitHub last commit](https://img.shields.io/github/last-commit/Sid-1996/BrownDust2-Beat-Helper?style=flat-square)
![GitHub repo size](https://img.shields.io/github/repo-size/Sid-1996/BrownDust2-Beat-Helper?style=flat-square)
![GitHub release](https://img.shields.io/github/release/Sid-1996/BrownDust2-Beat-Helper?style=flat-square)
![GitHub contributors](https://img.shields.io/github/contributors/Sid-1996/BrownDust2-Beat-Helper?style=flat-square)
![Platform](https://img.shields.io/badge/platform-Windows-blue?style=flat-square)
![Language](https://img.shields.io/badge/language-Rust%2FSlint-orange?style=flat-square)

<p align="center">
  <img src="docs/assets/slap-logo-badge.png" alt="Slap Slap Pop" width="440">
</p>
<p align="center">
  <img src="docs/assets/slap-cards.png" alt="Slap Slap Pop 角色卡片" width="860">
</p>

**[繁體中文](#-繁體中文) | [English](#english)**

---

## 🇹🇼 繁體中文

**Rust / Slint** 原生 Windows 工具，專為 **棕色塵埃2** 音樂小遊戲自動化設計。  
具備原生拖曳縮放的偵測框、DXGI 高速顏色偵測、三色獨立開關、綠色長音優化。

### ✨ 功能特色
- **原生拖曳縮放偵測框 (F3)** — 中心拖移、四角四邊縮放、外部點擊不誤觸，無需管理員權限
- **DXGI Desktop Duplication 高速偵測** — 子毫秒級畫面擷取，延遲遠低於傳統 PixelSearch
- **三色偵測獨立開關** — 藍色單擊、粉紅長按、綠色持續按壓可單獨啟停，配合手動協作
- **人機協作（不打斷手動按鍵）** — 工具即時辨識你實體按著的鍵，不自動送出會砍斷 Hold 的 key-up；同側藍色音符會等你放開交接，或補發一次按壓邊緣確保命中
- **綠色 Hold 優化** — 同側優先釋放、50 ms 寬限期吸收閃爍、新偵測階段自動釋放殘留按鍵
- **連擊模式** — 黑色標記觸發 Z / 交替點擊，最長 80 次
- **型別化 TOML 設定檔** — 設定存在 `%LOCALAPPDATA%\BrownDust2-Beat-Helper\settings.toml`，可手動編輯；舊版 AHK 已淘汰，其數值已一次性帶入
- **失敗看得見** — 熱鍵註冊結果、按鍵注入被拒、畫面擷取中斷、語言載入失敗都會顯示在介面上
- **多語言介面** — 繁體中文 / English 即時切換
- **GitHub Pages 官網** — https://sid-1996.github.io/BrownDust2-Beat-Helper/

### 📦 安裝需求
- Windows 10 / 11
- 棕色塵埃 2（Brown Dust 2）
- **無需安裝 AutoHotkey**，單一 EXE 即可執行

### 🚀 使用方法
1. 從 [Releases](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases) 下載 `BrownDust2-Beat-Helper-v1.1.0.zip`
2. 解壓縮到任意資料夾
3. 雙擊 `bd2-beat-helper.exe` 執行（**不需管理員權限**；若遊戲以管理員執行需向其發送按鍵，請自行右鍵「以管理員身分執行」）
4. 按 **F1** 恢復預設座標（1920×1080）
5. 按 **F3** 顯示三個紅框，拖曳調整位置與大小對準遊戲判定區
6. 按 **F4** 開啟自動化，開始遊戲
7. 按 **F12** 安全退出（自動釋放按鍵並存檔）

### ⌨️ 操作鍵總覽
| 按鍵 | 功能 |
|------|------|
| **F1** | 恢復預設座標 |
| **F3** | 顯示 / 隱藏偵測紅框（可拖曳移動、四角縮放） |
| **F4** | 開啟 / 關閉自動化 |
| **F12** | 安全退出（釋放按鍵、存檔） |

### 🎨 偵測框說明
- 🔵 **左側按鈕框** — 對準遊戲左側判定區（Z / X）
- 🔴 **右側按鈕框** — 對準遊戲右側判定區（/ / .）
- ⚫ **連擊區域框** — 對準遊戲底部連擊判定區（Z 交替 /）

### 🎛️ 參數面板
- **顏色容錯率 (1–50)** — 像素級容差，預設 10
- **打擊偵測開關** — 三個獨立 checkbox：藍色單擊、紅色長按、綠色持續按壓
- **人機協作開關** — 「人機協作（不打斷手動按鍵）」checkbox，預設開啟
- **語言切換** — 繁體中文 / English

### 🤝 人機協作模式（手動 Hold 綠色 + 工具打其他色）

適用情境：**關閉綠色偵測，綠色 Hold 由你手動按，工具負責藍色單擊、粉紅長按與黑色連擊。**

- **不砍你的 Hold**：工具用低階鍵盤鉤子（`WH_KEYBOARD_LL`，只觀察、不攔截）掌握你實體按著的鍵，並過濾工具自己注入的事件。你按著的鍵，工具的 key-up、停止（F4）、安全退出（F12）、畫面中斷的全鍵釋放都會自動跳過，由你實體放開來收尾。
- **同側藍色不漏接**：同一側音符是依序緊湊交接、不會真正同時。工具要 tap 藍色時若你還按著同顆鍵，預設 `wait_pulse` 策略會：
  1. 先等你放開（預設 `handoff_wait_ms = 25`，可在 TOML 調整，等待可被停止即時中斷），偵測到實體放開後送一顆乾淨的 tap；
  2. 若等到上限你仍按著，改送 `up → down` 邊緣脈衝，讓遊戲收到全新的按下邊緣來命中藍色，最後保持按下狀態，由你放開收尾。
- **粉紅長按自然合鍵**：你按著的鍵會被保留，工具只需補上同側另一顆鍵，遊戲看到的就是雙鍵長按。
- **黑色連擊不變**：你沒碰鍵時，注入的事件序列與舊版完全相同（有回歸測試把關）；若在連擊途中搶按同一顆鍵，工具會讓位給你，該鍵的高頻交替會失效——這是「高頻交替」與「人手 Hold」共用單一鍵盤狀態的先天限制，實務上連擊段與 Hold 段通常不重疊。
- **診斷看得見**：診斷面板的「目前按住的鍵」會分開顯示**工具**與**玩家**按住的鍵，並顯示「擋下釋放 / 藍色交接」計數；複製的診斷摘要也含這些資訊。
- **進階設定（TOML）**：
  ```toml
  [global.collaboration]
  enabled = true          # 人機協作總開關（等同介面 checkbox）
  tap_policy = "wait_pulse" # wait_pulse（預設）| down_only | legacy
  handoff_wait_ms = 25      # 藍色交接等待上限（0–500）
  ```
  - `down_only`：你按著時只補一發 down、完全不送 up，零截斷風險，但依賴遊戲把重複 make 視為打擊。
  - `legacy`：完全舊行為，tap 的 up 強制送出（可能砍斷你的 Hold）。
- **先天限制**：Windows 把實體鍵與注入事件合併成單一鍵盤狀態，同一顆鍵在同一瞬間不可能同時是「你的 Hold」和「工具的獨立 Tap」。本功能做的是**交接仲裁**，不是作業系統層級的兩條獨立輸入通道。

### 📥 下載
- **建議**：下載 Zip 解壓縮後使用  
  [最新 Release：BrownDust2-Beat-Helper-v1.1.0.zip](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases)
- 原始碼：[rust/](rust/) 資料夾

### 🔄 更新日誌

#### v1.1.0 (2027-01-01) — 人機協作
- 🤝 **人機協作仲裁**：新增 `WH_KEYBOARD_LL` 實體鍵感知（過濾 injected 事件），玩家按著的鍵不會被工具的 key-up、停止、退出或畫面中斷釋放砍斷
- 🔵 **同側藍色交接**：tap 遇到玩家仍按著同鍵時，可取消的短暫等待後乾淨 tap，逾時則以 `up→down` 邊緣脈衝確保命中；另有 `down_only` / `legacy` 策略
- ⚙️ 新增 `[global.collaboration]` TOML 設定（`enabled` / `tap_policy` / `handoff_wait_ms`），介面新增協作開關，診斷區分工具／玩家按住鍵與仲裁計數
- 🧪 新增 HumanKeys、Ledger 仲裁與 Tap 交接的單元測試；玩家未碰鍵時注入序列與舊版完全相同

#### v1.0.3 (2026-12-30) — **首個 Rust/Slint 版本，完全取代 AHK**
- ✅ **原生視窗拖拽縮放**：中心拖移、四角四邊縮放、外部點擊不誤觸
- ✅ **移除強制管理員提權**：雙擊即跑，需向遊戲發送按鍵時請自行以管理員啟動
- ✅ **三色偵測獨立開關**：藍色單擊、紅色長按、綠色持續按壓可單獨啟停
- ✅ **綠色 Hold 優化**：同側優先釋放、50 ms 寬限期、新偵測階段自動釋放殘留按鍵
- ✅ **GitHub Pages 官網**：https://sid-1996.github.io/BrownDust2-Beat-Helper/
- ✅ **資產更新**：Slap Slap Pop 角色卡片橫幅 + 去背 Logo（天空色合成，無毛邊）
- 🗑️ **淘汰 AHK 版本**：移除 src/*.ahk、build.ps1、舊版建置產物

#### v1.0.2 (2026-06-08) — AHK 版本最終釋出
- 🐛 語言系統重寫、Overlay 控制項錯位修復、Tooltip Timer 洩漏修復
- 🌐 全面 i18n、build.ps1 一鍵建置、錯誤處理改善

### ⚠️ 注意事項
- 偵測框需對準遊戲內判定區域才能正確運作
- 遊戲更新可能影響顏色判斷，需調整顏色容錯率或關閉不穩定的偵測
- 僅供個人娛樂用途，禁止商業用途與競賽作弊
- F12 全域熱鍵若被其他程式佔用會失敗（已記錄錯誤日誌）

---

## 🇺🇸 English

**Rust / Slint** native Windows tool for **Brown Dust 2** music mini-game automation.  
Features native drag-resize detection overlays, DXGI high-speed color detection, per-color toggles, green-hold optimization, and a typed TOML settings file.

### ✨ Features
- **Native Drag-Resize Detection Boxes (F3)** — Centre drag, 4-corner/4-edge resize, outside clicks ignored; no admin required
- **DXGI Desktop Duplication High-Speed Detection** — Sub-millisecond frame capture, far lower latency than legacy PixelSearch
- **Per-Color Detection Toggles** — Blue tap, Pink long-press, Green hold can be enabled/disabled independently for manual collaboration
- **Human/Tool Collaboration (never cuts your manual presses)** — The tool tracks the keys you physically hold and withholds the key-ups that would break your hold; a same-side blue tap waits for your hand-off or sends a fresh press edge to stay on beat
- **Green Hold Optimization** — Same-side-only release, 50 ms grace period absorbs flicker, new detection session auto-releases stuck keys
- **Rapid Hit Mode** — Black marker triggers alternating Z / every 10 ms up to 80 hits
- **Typed TOML Settings File** — lives in `%LOCALAPPDATA%\BrownDust2-Beat-Helper\settings.toml` and is hand editable; the old AHK build is retired and its values were carried over once
- **Visible Failures** — hotkey registration results, rejected key injection, interrupted screen capture and failed language packs are all reported in the UI
- **Multi-Language UI** — Traditional Chinese / English live switching
- **GitHub Pages Site** — https://sid-1996.github.io/BrownDust2-Beat-Helper/

### 📦 Requirements
- Windows 10 / 11
- Brown Dust 2
- **No AutoHotkey needed** — single portable EXE

### 🚀 How to Use
1. Download `BrownDust2-Beat-Helper-v1.1.0.zip` from [Releases](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases)
2. Extract to any folder
3. Double-click `bd2-beat-helper.exe` (**no admin required**; if the game runs elevated and you need key injection, right-click → "Run as administrator")
4. Press **F1** to restore default coordinates (1920×1080)
5. Press **F3** to show three red boxes; drag to align with game hit zones
6. Press **F4** to start automation, then play the mini-game
7. Press **F12** to exit safely (releases keys, saves settings)

### ⌨️ Hotkeys
| Key | Action |
|-----|--------|
| **F1** | Restore default coordinates |
| **F3** | Show / hide detection boxes (draggable, resizable) |
| **F4** | Toggle automation on / off |
| **F12** | Safe exit (release keys, save) |

### 🎨 Detection Boxes
- 🔵 **Left Button Box** — Align with left hit zone (Z / X)
- 🔴 **Right Button Box** — Align with right hit zone (/ / .)
- ⚫ **Rapid Hit Box** — Align with bottom rapid zone (alternating Z /)

### 🎛️ Parameters Panel
- **Color Tolerance (1–50)** — Per-pixel tolerance, default 10
- **Hit Detection Toggles** — Three independent checkboxes: Blue tap, Pink long-press, Green hold
- **Collaboration Toggle** — "Human/tool collaboration" checkbox, on by default
- **Language** — Traditional Chinese / English

### 🤝 Human/Tool Collaboration (manual green holds + automated other colors)

For the workflow where **green detection is off, you play the green holds by hand, and the tool handles blue taps, pink long-presses and black rapid markers.**

- **Your holds are never cut**: an observing low-level keyboard hook (`WH_KEYBOARD_LL`, observe-only, never swallows keys) tracks the keys you physically press and filters out the tool's own injected events. For any key you are holding, the tool withholds its key-ups, the F4 stop, the F12 safe-exit release and the capture-interruption release; your physical key-up ends the hold.
- **Same-side blue notes are not missed**: notes on one lane arrive as tight sequential hand-offs, never truly simultaneous. When a blue tap is due while you still hold the same key, the default `wait_pulse` policy:
  1. waits briefly for your release (`handoff_wait_ms = 25` by default, TOML-tunable, and the wait is cut short by a stop), then sends a clean tap once the physical release is seen;
  2. if you are still holding at the deadline, sends an `up → down` edge pulse so the game receives a fresh press edge for the blue hit, leaving the key down for your physical release.
- **Pink long-presses become a natural chord**: the key you hold is preserved and the tool only adds the partner key, so the game sees the two-key long press.
- **Rapid mode is unchanged**: when you are not touching the keys, the injected sequence is byte-identical to the old build (guarded by regression tests). If you grab a rapid key mid-burst, the tool yields and that key's high-frequency alternation stops — an inherent limit of sharing one merged keyboard state; rapid sections and hold sections normally do not overlap.
- **Visible in diagnostics**: the "keys held" line now lists **Tool** and **Player** keys separately plus withheld-release / tap-hand-off counters; the copied diagnostic summary contains the same data.
- **Advanced settings (TOML)**:
  ```toml
  [global.collaboration]
  enabled = true            # master switch (same as the UI checkbox)
  tap_policy = "wait_pulse" # wait_pulse (default) | down_only | legacy
  handoff_wait_ms = 25      # blue hand-off wait cap (0–500)
  ```
  - `down_only`: while you hold, inject one extra down and never an up — zero cut risk, but the game must treat the repeated make as the hit.
  - `legacy`: the pre-collaboration behaviour; the tap's up is forced through (it may cut your hold).
- **Inherent limit**: Windows merges physical and injected events into one keyboard state, so the same key cannot simultaneously be "your hold" and "the tool's independent tap" at the same instant. This feature is **hand-off arbitration**, not two independent OS input channels.

### 📥 Download
- **Recommended**: Download Zip, extract, run  
  [Latest Release: BrownDust2-Beat-Helper-v1.1.0.zip](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases)
- Source code: [`rust/`](rust/) folder

### 🔄 Changelog

#### v1.1.0 (2027-01-01) — Human/Tool Collaboration
- 🤝 **Collaboration arbitration**: a `WH_KEYBOARD_LL` physical-key observer (injected events filtered) ensures keys you hold are not cut by tool key-ups, stop, exit or capture-interruption releases
- 🔵 **Same-side blue hand-off**: a tap colliding with a physical hold waits (stop-aware) for a clean release-tap, then falls back to an `up→down` edge pulse; `down_only` / `legacy` policies available
- ⚙️ New `[global.collaboration]` TOML section (`enabled` / `tap_policy` / `handoff_wait_ms`), a UI checkbox, and tool-vs-player held keys plus arbitration counters in diagnostics
- 🧪 New unit tests for HumanKeys, ledger arbitration and tap hand-off; the injected sequence is identical to the old build when the player is not touching the keys

#### v1.0.3 (2026-12-30) — **First Rust/Slint release, fully replaces AHK**
- ✅ Native drag-resize overlays: centre drag, 4-corner/4-edge resize, outside clicks ignored
- ✅ No forced UAC elevation: runs at medium integrity; opt-in admin only if game requires it
- ✅ Per-color detection toggles: Blue tap, Pink long-press, Green hold independently switchable
- ✅ Green hold refined: same-side-only release, 50 ms grace, auto-release on new session
- ✅ GitHub Pages site: https://sid-1996.github.io/BrownDust2-Beat-Helper/
- ✅ Assets: Slap Slap Pop cards banner + cutout logo (sky composite, no fringe)
- 🗑️ AHK build retired: removed src/*.ahk, build.ps1, legacy artifacts

#### v1.0.2 (2026-06-08) — Final AHK release
- 🐛 Language system rewrite, overlay control mapping fix, tooltip timer leak fix
- 🌐 Full i18n, build.ps1 one-click build, improved error handling

### ⚠️ Important Notes
- Detection boxes must align with in-game hit zones to function
- Game updates may affect color detection; adjust tolerance or disable unstable channels
- For personal entertainment only; commercial use and competitive cheating prohibited
- F12 global hotkey may fail if another app holds it (logged in stderr)

---

## 📜 License

This project is licensed under **MIT License**: Free to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the software.  
See [`LICENSE`](LICENSE) file for details.

---

## ☕ Support the Author

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/K3K11KMXOL)  

[🔗 Support This Project](https://www.paypal.com/ncp/payment/4YCFVARX3ADGW)  

[💚 Green Tech Sponsor (Support Author)](https://p.ecpay.com.tw/E0E3A)  

[![Donate via ECPay](https://payment.ecpay.com.tw/Upload/QRCode/201901/QRCode_21c4c069-547f-4115-9f8d-2c050273f028.png)](https://p.ecpay.com.tw/E0E3A)  
Thank you to every supporter! 💖