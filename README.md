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
具備原生拖曳縮放的偵測框、DXGI 高速顏色偵測、三色獨立開關、綠色長音優化、INI 設定檔相容舊版。

### ✨ 功能特色
- **原生拖曳縮放偵測框 (F3)** — 中心拖移、四角四邊縮放、外部點擊不誤觸，無需管理員權限
- **DXGI Desktop Duplication 高速偵測** — 子毫秒級畫面擷取，延遲遠低於傳統 PixelSearch
- **三色偵測獨立開關** — 藍色單擊、粉紅長按、綠色持續按壓可單獨啟停，配合手動協作
- **綠色 Hold 優化** — 同側優先釋放、50 ms 寬限期吸收閃爍、新偵測階段自動釋放殘留按鍵
- **連擊模式** — 黑色標記觸發 Z / 交替點擊，最長 80 次
- **設定檔沿用舊版 AHK 格式** — 與舊版共用 `Brown_Dust2_Settings.ini`；存檔只更新已知鍵的值，原有註解、未知鍵、換行與編碼都保留
- **失敗看得見** — 熱鍵註冊結果、按鍵注入被拒、畫面擷取中斷、語言載入失敗都會顯示在介面上
- **多語言介面** — 繁體中文 / English 即時切換
- **GitHub Pages 官網** — https://sid-1996.github.io/BrownDust2-Beat-Helper/

### 📦 安裝需求
- Windows 10 / 11
- 棕色塵埃 2（Brown Dust 2）
- **無需安裝 AutoHotkey**，單一 EXE 即可執行

### 🚀 使用方法
1. 從 [Releases](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases) 下載 `BrownDust2-Beat-Helper-v1.0.3.zip`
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
- **語言切換** — 繁體中文 / English

### 📥 下載
- **建議**：下載 Zip 解壓縮後使用  
  [最新 Release：BrownDust2-Beat-Helper-v1.0.3.zip](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases)
- 原始碼：[rust/](rust/) 資料夾

### 🔄 更新日誌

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
Features native drag-resize detection overlays, DXGI high-speed color detection, per-color toggles, green-hold optimization, and INI settings compatible with the legacy AHK build.

### ✨ Features
- **Native Drag-Resize Detection Boxes (F3)** — Centre drag, 4-corner/4-edge resize, outside clicks ignored; no admin required
- **DXGI Desktop Duplication High-Speed Detection** — Sub-millisecond frame capture, far lower latency than legacy PixelSearch
- **Per-Color Detection Toggles** — Blue tap, Pink long-press, Green hold can be enabled/disabled independently for manual collaboration
- **Green Hold Optimization** — Same-side-only release, 50 ms grace period absorbs flicker, new detection session auto-releases stuck keys
- **Rapid Hit Mode** — Black marker triggers alternating Z / every 10 ms up to 80 hits
- **Legacy Settings File** — shares `Brown_Dust2_Settings.ini` with the AHK build; saving only updates the known keys and keeps existing comments, unknown keys, line endings and encoding
- **Visible Failures** — hotkey registration results, rejected key injection, interrupted screen capture and failed language packs are all reported in the UI
- **Multi-Language UI** — Traditional Chinese / English live switching
- **GitHub Pages Site** — https://sid-1996.github.io/BrownDust2-Beat-Helper/

### 📦 Requirements
- Windows 10 / 11
- Brown Dust 2
- **No AutoHotkey needed** — single portable EXE

### 🚀 How to Use
1. Download `BrownDust2-Beat-Helper-v1.0.3.zip` from [Releases](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases)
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
- **Language** — Traditional Chinese / English

### 📥 Download
- **Recommended**: Download Zip, extract, run  
  [Latest Release: BrownDust2-Beat-Helper-v1.0.3.zip](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases)
- Source code: [`rust/`](rust/) folder

### 🔄 Changelog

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