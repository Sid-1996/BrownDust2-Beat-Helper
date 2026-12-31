# AGENTS.md — BrownDust2 Beat Helper

## 專案概述

Rust / Slint 原生 Windows 工具，自動化手機遊戲《棕色塵埃2》的音遊節奏小遊戲。透過 DXGI Desktop Duplication 高速偵測螢幕顏色，自動執行對應按鍵操作。舊版 AutoHotkey v2 已於 v1.0.3 移除；舊 AHK 的 INI 設定檔相容層於 2027-01-01 一併移除（數值已一次性帶入 TOML），產品只維護 TOML 設定檔。

## 目錄結構

```
├── rust/                            # 主程式 (Rust / Slint)
│   ├── src/
│   │   ├── main.rs                  # 入口：DPI awareness、無強制管理員提權、Slint callback 綁定
│   │   ├── win.rs                   # Win32 原生視窗與可拖曳縮放偵測框 (overlay)
│   │   ├── capture.rs               # DXGI Desktop Duplication 畫面擷取與顏色偵測
│   │   ├── actions.rs               # 四種按鍵模式（單擊 / 長按 / 持續按壓 / 連擊）
│   │   ├── input.rs                 # SendInput 按鍵注入
│   │   ├── settings/               # 型別化 TOML 設定模型、儲存、路徑、服務
│   │   ├── lang.rs                  # 多語言 INI 解析
│   │   └── state.rs                 # 共享執行狀態
│   ├── ui/app.slint                 # Slint UI 定義
│   ├── Cargo.toml
│   └── build.rs
├── docs/                            # GitHub Pages 官網
│   ├── index.html
│   └── assets/
├── lang/
│   ├── zh-TW.ini                    # 繁體中文語言包
│   └── en-US.ini                    # 英文語言包
├── assets/                          # README / 品牌資產
├── poc/                             # 效能基準測試 / POC（非主程式）
├── AGENTS.md                        # 本檔案 — AI agent 工作指引
├── CONTRIBUTING.md                  # 貢獻指南
├── README.md                        # 專案說明文件
└── LICENSE                          # MIT License
```

## 建置流程

```powershell
cargo build --release --manifest-path rust/Cargo.toml
```

輸出執行檔位於 `rust/target/release/bd2-beat-helper.exe`。打包發布時將 `bd2-beat-helper.exe` 與 `lang/` 壓縮為 `BrownDust2-Beat-Helper-v{version}.zip`。

## 開發規範

- 主程式預設以一般權限（medium integrity）啟動，不強制 UAC 提權；若遊戲本身以管理員執行需要送出按鍵，由使用者自行右鍵「以管理員身分執行」。
- 舊版 AHK 的 INI 相容層已移除（2027-01-01）：程式只讀寫 `%LOCALAPPDATA%\BrownDust2-Beat-Helper\settings.toml`，不再讀寫任何舊格式檔案；使用者的舊 INI 檔案一律不得刪改。
- `rust/Cargo.toml` 的 `slint` 關閉 `accessibility` feature（避免依賴 `windows` 0.6x raw-dylib 與 `dlltool`）。

## 語言檔維護

- 位置：`lang/` 目錄下
- 格式：純 `key=value`，無 `[Section]` 標頭
- 換行：值中的 `` `n `` 在載入時自動轉為實際換行
- 版本號：`version=` 會直接顯示在主介面標題與頁尾

## 發版流程

1. 更新 `lang/*.ini` 的 `version=`、`rust/Cargo.toml`（與 Cargo.lock）版本、`README.md` 更新日誌與 `docs/index.html`
2. 建置 release 執行檔並打包 `bd2-beat-helper.exe` + `lang/`（zip 根目錄即這兩項，無外層資料夾）為 `BrownDust2-Beat-Helper-v{version}.zip`
3. Commit 文字檔案（不 commit build artifact），`git push origin main`
4. 建立並推送 annotated tag，再建立 GitHub Release：
   ```powershell
   git tag -a v1.1.0 -m "BrownDust2 Beat Helper v1.1.0"
   git push origin v1.1.0
   gh release create v1.1.0 `
     --title "BrownDust2 Beat Helper v1.1.0 (人機協作)" `
     --notes-file notes.md `
     "BrownDust2-Beat-Helper-v1.1.0.zip"
   ```
