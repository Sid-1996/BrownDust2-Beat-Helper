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
![Language](https://img.shields.io/badge/language-AutoHotkey%20v2-red?style=flat-square)

<p align="center">
  <img src="assets/slap-logo-badge.png" alt="Slap Slap Pop" width="440">
</p>
<p align="center">
  <img src="assets/slap-cards.png" alt="Slap Slap Pop 角色卡片" width="860">
</p>

**[繁體中文](#-繁體中文) | [English](#english)**

---

## 🇹🇼 繁體中文

AutoHotkey v2 工具，專為 **棕色塵埃2** 音樂小遊戲自動化設計。  
具備拖曳可調整大小的偵測覆蓋層、顏色偵測、多區域支援和基於INI的設定功能。  
完美實現完美節拍，不再有手指疲勞。

### ✨ 功能特色
- **拖曳可調大小偵測框** — 自由對準遊戲判定區域
- **顏色偵測自動點擊** — 精準觸發節拍，降低失誤率
- **多區域同步運作** — 支援多個偵測框同時工作
- **設定檔儲存/載入** — INI 檔自動保存上次設定
- **管理員權限檢查** — 確保遊戲控制權限正常
- **多語言介面** — 支援繁體中文和英文切換

### 📦 安裝需求
- Windows 10 / 11
- [AutoHotkey v2](https://www.autohotkey.com/)
- 棕色塵埃 2（Brown Dust 2）

### 🚀 使用方法
1. 安裝 AutoHotkey v2
2. 下載本專案並解壓縮
3. 執行 `src\BrownDust2 Beat Helper.ahk`（建議以管理員身份）
4. 調整偵測框位置與大小，點擊啟動
5. 開始音樂小遊戲，享受穩定輸出

### � F3 偵測框位置示範
按 F3 顯示偵測框後，可拖拽調整位置。以下是建議的偵測框位置配置：

![F3 Position Demo](assets/image.png)

**偵測框說明：**
- 🔵 **左側按鈕框** - 對準遊戲左側按鈕區域
- 🔴 **右側按鈕框** - 對準遊戲右側按鈕區域  
- ⚫ **連擊區域框** - 對準遊戲底部連擊判定區域

**調整技巧：**
- 拖拽紅框中央移動位置
- 拖拽四個黃色角落調整大小
- 按住滑鼠左鍵進行拖拽操作
- 設定會自動儲存到 `Brown_Dust2_Settings.ini`

### � 下載與使用
- 直接下載並執行：  
  [點此下載最新 Release](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases)  
- 或查看原始碼：  
  [BrownDust2 Beat Helper.ahk](./src/BrownDust2%20Beat%20Helper.ahk)

### 🔄 更新日誌

#### v1.0.2 (2026-06-08)
**Bug 修復與 i18n 強化**
- 🐛 **語言系統修復** - 重寫 LoadLanguage，解決 IniRead 列舉錯誤與空白值破壞問題
- 🐛 **Overlay 控制項錯位修復** - 修正 UpdateOverlayControls ClassNN 對應，補上四角點擊區定位
- 🐛 **Tooltip Timer 洩漏修復** - 舊 timer 不再提前清除新 tooltip
- 🌐 **全面 i18n** - 狀態列、tooltip 訊息改為 GetText()，新增 3 組語言 keys
- 🔧 **建置腳本** - 新增 build.ps1，一鍵編譯 exe 並打包 zip
- 🔧 **錯誤處理改善** - 錯誤訊息不再覆蓋剪貼簿，改寫入 error.log

#### v2.1 (2026-05-02)
**拖拽體驗大幅優化**
- ✨ **平滑拖拽** - 修復拖拽移動時的劇烈抖動，實現絕對流暢的視覺效果
- 🎯 **精準調整** - 修復調整大小時的抖動問題，紅框完美跟隨黑色方塊
- 📍 **位置修正** - 解決方框跳回(0,0)的異常，確保在使用者調整位置正確停留
- 🎨 **視覺一致** - 所有邊框、角落、文字控制項即時更新，無延遲顯示
- ⚡ **性能優化** - 降低更新頻率至30FPS，加入插值算法，減少CPU使用
- 🌐 **多語言支援** - 新增繁體中文和英文介面切換功能

### ⚠️ 注意事項
- 偵測框需對準遊戲內判定區域才能正確運作
- 遊戲更新可能影響顏色判斷，需要調整設定
- 僅供個人娛樂用途，禁止商業用途與競賽作弊

---

## 🇺🇸 English

AutoHotkey v2 tool for **Brown Dust 2** music mini-game automation.  
Features draggable & resizable detection overlays, color detection, multi-zone support, and INI-based settings.  
Perfect for hitting perfect beats without finger fatigue.

### ✨ Features
- **Draggable & Resizable Detection Boxes** — Freely align with game detection areas
- **Color Detection Auto-Click** — Precise beat triggering with reduced error rates
- **Multi-Zone Synchronous Operation** — Support multiple detection boxes working simultaneously
- **INI Settings Save/Load** — Automatically save previous settings to INI file
- **Admin Permission Check** — Ensure proper game control permissions
- **Multi-Language Interface** — Support Traditional Chinese and English switching

### 📦 Requirements
- Windows 10 / 11
- [AutoHotkey v2](https://www.autohotkey.com/)
- Brown Dust 2

### 🚀 How to Use
1. Install AutoHotkey v2
2. Download and extract this project
3. Run `src\BrownDust2 Beat Helper.ahk` (recommended as administrator)
4. Adjust detection box position and size, then click to start
5. Begin the music mini-game and enjoy stable performance

### 📐 F3 Detection Box Position Demo
Press F3 to display detection boxes, then drag to adjust positions. Here's the recommended detection box configuration:

![F3 Position Demo](assets/image.png)

**Detection Box Guide:**
- 🔵 **Left Button Box** - Align with game left button area
- 🔴 **Right Button Box** - Align with game right button area  
- ⚫ **Rapid Hit Box** - Align with game bottom rapid hit detection area

**Adjustment Tips:**
- Drag the center of red boxes to move position
- Drag the four yellow corners to resize
- Hold left mouse button to perform drag operations
- Settings are automatically saved to `Brown_Dust2_Settings.ini`

### 📥 Download & Usage
- Direct download and run:  
  [Download Latest Release](https://github.com/Sid-1996/BrownDust2-Beat-Helper/releases)  
- Or view source code:  
  [BrownDust2 Beat Helper.ahk](./src/BrownDust2%20Beat%20Helper.ahk)

### 🔄 Changelog

#### v1.0.2 (2026-06-08)
**Bug Fixes & i18n Enhancements**
- 🐛 **Language system rewrite** - Fixed IniRead enumeration and space-stripping bugs in LoadLanguage
- 🐛 **Overlay control mapping fix** - Corrected UpdateOverlayControls ClassNN offsets; restored corner click zones
- 🐛 **Tooltip timer leak fix** - Old timers no longer prematurely clear new tooltips
- 🌐 **Full i18n coverage** - Status bar and tooltips now use GetText(); added 3 missing language keys
- 🔧 **Build script** - Added build.ps1 for one-click .exe compilation and .zip packaging
- 🔧 **Error handling** - Errors now written to error.log instead of overwriting clipboard

#### v2.1 (2026-05-02)
**Drag Experience Major Optimization**
- ✨ **Smooth Dragging** - Fixed severe jitter when dragging movement, achieving absolutely smooth visual effects
- 🎯 **Precision Adjustment** - Fixed jitter issues when resizing, red boxes perfectly follow black boxes
- 📍 **Position Correction** - Resolved anomaly of boxes jumping to (0,0), ensuring correct positioning after user adjustment
- 🎨 **Visual Consistency** - All borders, corners, and text controls update instantly without delay
- ⚡ **Performance Optimization** - Reduced update frequency to 30FPS, added interpolation algorithms, reduced CPU usage
- 🌐 **Multi-Language Support** - Added Traditional Chinese and English interface switching

### ⚠️ Important Notes
- Detection boxes must align with game detection areas to function properly
- Game updates may affect color detection, requiring setting adjustments
- For personal entertainment use only, commercial use and competition cheating prohibited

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
