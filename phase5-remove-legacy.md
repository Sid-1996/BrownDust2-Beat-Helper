# Phase 5：移除舊 AHK INI 相容層（一次性數值帶入）

**日期**：2027-01-01
**分支**：feat/auto-20261231-ec4e6320（未 merge、未 push）
**工作樹**：`C:\Code play first\BrownDust2-Beat-Helper\.worktrees\feat-auto-20261231-ec4e6320`

---

## 1. 決策變更

2026-12-31 的設計方案原本是「TOML ＋ 舊 INI 單向匯入一次」。**2027-01-01 使用者改決策**：
不保留舊 AHK INI 相容，舊版已淘汰，產品只做 Rust 版。

因此本階段做兩件事：

1. **先**把使用者舊版調好的數值一次性帶入新的 TOML 設定檔（不讓使用者的手調白費）；
2. **再**把整個舊 INI 相容層從程式碼裡**永久移除**（不是只藏起來、不是加開關）。

---

## 2. 一次性數值帶入

### 2.1 來源檔案（唯讀；全程未刪未改）

| 檔案 | 大小 | SHA256 | 角色 |
|---|---|---|---|
| `dist\BrownDust2_Settings.ini` | 233 B | `05FFE51EBA86E574EED3ED3389BF3FBB86305140414BABE58D92125C82DC5398` | **帶入依據**：使用者當下實際在用的舊版檔（框位與開關是使用者在 Rust 版拖過／關過的實際值） |
| `dist\Brown_Dust2_Settings.bak` | 190 B | `5B0896D1EE354BE6D754C142BA9CD93E05AFABF44EF47E9D02AF7F51FB9A86DF` | AHK 時代的原始檔（`ColorVariation=15`、無 `Enable*` 鍵），原樣保留 |

其他位置也掃過（Downloads / Desktop / Documents / `C:\Code play first`），沒有第三份
`Brown*_Settings.ini`；工作樹根目錄那份是倉庫的範例檔，與 dist 的內容不同（已隨相容層一併移除，見 §3）。

### 2.2 換算規則

- 本機螢幕 **1920×1080**（實測 `\\.\DISPLAY1`），舊 AHK 檔的像素就是這個解析度下的像素，
  所以正規化係數＝像素 ÷ 1920（寬）／ ÷ 1080（高）。
- 換算**不是手算**：把舊檔複製一份到測試資料夾，用當時還在的匯入器跑一次
  （`BD2_SETTINGS_PATH` 指向舊檔副本、`BD2_TOML_PATH` 指向測試路徑），
  由程式自己的換算邏輯產生 TOML，再去掉 `[legacy_import]` 段落後才寫入正式位置。

### 2.3 數值對照表（左／右／連擊三框的係數就是 px/1920、py/1080）

| 項目 | 舊 AHK 值（像素／開關） | 新 settings.toml（正規化係數） |
|---|---|---|
| 左框 LeftButton | x1=236 y1=660 x2=436 y2=798 | x1=0.12291666865348816 y1=0.6111111044883728 x2=0.22708334028720856 y2=0.7388888597488403 |
| 右框 RightButton | x1=1457 y1=659 x2=1680 y2=799 | x1=0.7588541507720947 y1=0.6101852059364319 x2=0.875 y2=0.739814817905426 |
| 連擊框 RapidHit | x1=1605 y1=1065 x2=1797 y2=1079 | x1=0.8359375 y1=0.9861111044883728 x2=0.9359375238418579 y2=0.9990741014480591 |
| 顏色容錯率 ColorVariation | 10 | `tolerance = 10` |
| 藍色開關 EnableBlue | 1 | `blue = true` |
| 粉紅開關 EnablePink | 1 | `pink = true` |
| 綠色開關 EnableGreen | 0 | `green = false` |
| 語言 Language | zh-TW | `language = "zh-TW"` |

### 2.4 為什麼容錯率帶 10 而不是 15（重要，請看）

AHK 時代的原始檔（`.bak`）是 `ColorVariation=15`；但使用者當下實際在用的那份舊檔
（`BrownDust2_Settings.ini`）裡的容錯率已經是 **10**——那是 Rust 版「相容鏡像」在 01:07
把 Rust 版的預設值寫回去造成的（Rust 版預設就是 10，匯入從未發生）。

因為使用者當下真正在用的是 Rust 版（容錯 10、綠色關閉、三個框已拖到自訂位置），
帶入以**當下實際生效值**為準，才能做到「移除相容層前後使用者的畫面完全不變」。
AHK 原檔的 15 原封不動留在 `.bak`，使用者若想回到 15，拉一下介面的容錯滑桿即可。

### 2.5 寫入位置與驗證

- 寫入：`%LOCALAPPDATA%\BrownDust2-Beat-Helper\settings.toml`（2215 bytes，`schema_version = 3`，**不含 `legacy_import` 段落**）
- 舊的 settings.toml 已備份成 `settings.toml.bak-20270101-011552`（同目錄，可自行丟棄）
- 帶入前後，兩個舊 AHK 檔案的 SHA256 完全相同（見 §2.1）

---

## 3. 移除清單（逐項）

### 程式碼

| 檔案 | 移除內容 |
|---|---|
| `rust/src/settings/legacy_ini.rs` | **整個模組刪除**（含 11 個測試、INI patch/編碼保留/鏡像寫回等約 880 行） |
| `rust/src/settings/mod.rs` | `pub mod legacy_ini;`、`LoadOutcome.imported`／`legacy`、`LegacyReport`、`load_or_import()` → 改為 `load_or_default()`（TOML 不存在就寫預設值；存在就讀，讀壞則回報並用預設值） |
| `rust/src/settings/model.rs` | `LegacyImport` 型別、`Settings.legacy_import` 欄位 |
| `rust/src/settings/paths.rs` | `legacy_ini_file()`、`legacy_ini_candidates()`、`legacy_ini_file_in()`、`LEGACY_INI_NAMES`，以及 **`BD2_SETTINGS_PATH` 環境變數** |
| `rust/src/settings/service.rs` | `ini_path` 欄位、`legacy_dirty`、`mark_legacy_dirty()`、把設定鏡像寫回舊 INI 的路徑 |
| `rust/src/actions.rs` | 兩處 `mark_legacy_dirty()` 與相關註解 |
| `rust/src/main.rs` | `ini_path`、`load_or_import()` 呼叫、舊 INI 診斷事件、匯入 toast |
| `rust/src/lang.rs` | `REQUIRED_KEYS` 移除 `settings_imported` |
| `rust/src/core/profile.rs` | 兩個測試名稱 `legacy_*` → `shipped_*`（僅命名） |

### 語言檔 / UI / 文件

| 檔案 | 變更 |
|---|---|
| `lang/zh-TW.ini`、`lang/en-US.ini` | 移除 `settings_imported` 鍵（已無任何程式引用） |
| `README.md`（中/英） | 「設定檔沿用舊版 AHK 格式」改為「型別化 TOML 設定檔」 |
| `docs/index.html` | 官網功能特色同一句改掉 |
| `AGENTS.md` | 目錄結構、開發規範改為「只維護 TOML 設定檔；使用者舊 INI 一律不得刪改」 |
| `HANDOFF.md` | 末段加上 2027-01-01 的相容層移除說明 |
| 倉庫根目錄 `Brown_Dust2_Settings.ini` | 範例檔刪除（舊相容層才有用的樣板；git 狀態顯示 `D`，可從歷史還原） |
| 空間內 `arch-redesign-2026-12-31.md`、`phase3-settings-model.md`、`phase4-threading-model.md`、`phase3-handoff-2026-12-31.md` | 各加一段「⚠️ 2027-01-01 決策變更」註記（**保留原本的歷史紀錄，未刪任何段落**） |

### 保留不動的架構保證

- `KeyLedger` 仍是**唯一**按鍵釋放路徑（`release_all()`、panic hook、`safe_exit()` 都經過它）
- diagnostics 層（事件流、檔案日誌、匯出摘要）未動
- TOML 仍是唯一事實來源，`settings.toml` 仍只寫在 `%LOCALAPPDATA%\BrownDust2-Beat-Helper\`
- Phase 1–4 的分層（core 純邏輯 / capture / inject / engine / ui）未動

---

## 4. 驗證結果（實際數字）

| 檢查 | 指令 | 結果 |
|---|---|---|
| 格式 | `cargo fmt --all -- --check` | **exit 0** |
| 靜態分析 | `cargo clippy --all-targets -- -D warnings` | **exit 0**（0 warnings） |
| 測試 | `cargo test` | **126 個測試：125 passed / 0 failed / 1 ignored**（移除前為 136 passed + 1 ignored；少掉的 11 個是 `legacy_ini.rs` 的測試） |
| Release 建置 | `cargo build --release` | **exit 0**，`bd2-beat-helper.exe` 15,504,527 bytes |

實機啟動驗證（真的跑起來看結果）：

1. **使用者當下的正式設定檔**：把新 release 版複製到 `dist\` 後啟動 →
   `%LOCALAPPDATA%\BrownDust2-Beat-Helper\settings.toml` 的 SHA256 **前後相同**
   （`60549ADAB29E552A995CE7662267C7CFE5C9F4A10FABE50A7681D2638AF4F12C`），
   帶入的框位／容錯 10／綠色關閉全部保留，且**沒有** `[legacy_import]` 段落。
2. **全新環境**：在一個有舊 INI 檔、但沒有 settings.toml 的資料夾啟動 →
   程式寫出預設的 `settings.toml`（`tolerance = 10`、`green = true`＝出廠值），
   並且**完全沒有讀寫旁邊的舊 INI 檔**（兩個舊檔 SHA256 帶入前後相同）。
3. **舊檔完整性**：`dist` 兩個舊 AHK 檔案的 SHA256 與帶入前完全一致（未刪未改）。
4. **舊環境變數**：程式碼中 `BD2_SETTINGS_PATH` / `legacy_ini` / `legacy_import` 已 grep 不到任何引用。

## 5. dist 目前的內容

```
dist\
├── bd2-beat-helper.exe      （新 release 版，15,504,527 bytes）
├── lang\zh-TW.ini, en-US.ini
├── README.txt               （給使用者看的說明：設定在哪裡、舊檔為何還在、怎麼回出廠值）
├── BrownDust2_Settings.ini  （使用者自己的舊版檔，原樣保留，程式已不再讀它）
└── Brown_Dust2_Settings.bak （使用者自己的備份，原樣保留）
```

選「留一份說明」而不是直接刪掉舊檔：兩個舊檔是使用者自己的資料（其中一份還在用），
刪除牠們會踩到「不刪改使用者舊 AHK 檔案」的約束；而且舊檔留著也不影響程式
（新版根本不看 INI 檔）。之後要打包發佈時，**不要再把 INI 範例檔放進壓縮檔**即可。

---

## 6. 待使用者決定

1. **是否 merge 回 main**（本次完全沒 merge、沒 push；main 仍在 5580a3c）。
2. **是否 bump 版本號到 v1.0.4**（依 AGENTS.md 需同步 `lang/*.ini`、README、`docs/index.html` 三處）。
3. **容錯率要 10 還是 15**：本次帶入的是使用者當下實際生效的 10；AHK 原檔的 15 留在 `.bak`。
4. **dist 的兩個舊 INI 檔**要不要自己移走（本次未動）。
