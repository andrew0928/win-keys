# win-keys

在 Apple Silicon Mac 上用熟悉的 Windows 按鍵開啟 Finder、控制系統，或指定螢幕切換 Space。用 Option（⌥）代替 Windows 鍵。

## 快速開始

1. 用 Homebrew 安裝（Apple Silicon Mac）。

   ```sh
   brew install andrew0928/tools/win-keys
   ```

2. 把這句話交給能操作這台 Mac 的 AI Agent。

   > 請讀取 `win-keys --skill`，帶我完成所有設定，確認快捷鍵生效並教我使用。

Agent 會找出要授權的執行檔，引導你在「輔助使用」手動開啟權限，再啟動服務並請你按 ⌥E 測試。**只授權 win-keys，Terminal 和 Agent 都不需要授權。** 升級後若失效，請 Agent 讀取 `win-keys --skill accessibility` 協助排錯。也可以直接按下方的[手動安裝步驟](#透過-homebrew-安裝)操作。

## 快捷鍵與使用範圍

每個快捷鍵對應一個固定的操作流程。設定範圍最多考慮功能分組開關，目前尚未提供。若需要自訂綁鍵或腳本，建議使用 [Hammerspoon](https://www.hammerspoon.org/)。

`win-keys --help` 列出指令與按鍵。自 v0.3.2 起，`win-keys --skill` 與 `win-keys --skill index` 均列出離線指南，主題包括 `accessibility`、`hotkeys`、`spaces`、`service` 及 `author`。讀取指南無須授權或啟動服務。

| 快捷鍵 | 行為 |
| --- | --- |
| ⌥E | 每按一次 E 新增一個獨立的 Finder 視窗。一直按住 ⌥，按放 E 兩次會開兩個視窗。 |
| ⌥S | 讓整台 Mac 進入睡眠。 |
| ⌥I | 開啟系統設定，已開啟時帶到前景。 |
| ⌥A | 展開左上角 Apple 選單，用方向鍵選取、Esc 關閉。 |
| ⌥L | 要求 macOS 透過 ⌃⌘Q 鎖定目前工作階段。請先確認鍵盤配置與原生鎖定快捷鍵可用。 |

⌥S、⌥I、⌥A 自 v0.3.0 起提供。這些字母快捷鍵支援左右 Option，會占用對應的特殊字元。單按 Option 維持原有行為。長按字母只觸發一次。加入其他修飾鍵及原生鎖定鍵維持系統行為。新視窗的位置與 Finder 的 ⌘N 相同，可在「Finder → 設定（⌘,）→ 一般 → [開啟新 Finder 視窗時顯示](https://support.apple.com/zh-tw/guide/mac-help/mchlp2803/27/mac/27)」選擇。

自 v0.3.1 起，⌥E 直接將 ⌘N 送給 Finder，避免先啟用其他桌面的舊視窗。在全螢幕或指定桌面的環境，視窗位置仍受 macOS 控制。

**⌥S 會讓整台 Mac 睡眠。** 若只想鎖定畫面，請按 ⌥L。⌥A 透過輔助使用直接展開 Apple 選單，不依賴 Control + F2。若無法確認選單目標，會略過這次操作。

## 多螢幕切換 Space（v0.2.0 起）

執行 `win-keys monitors` 查看快捷鍵編號 N、系統 Display ID、左上角座標與螢幕名稱。查詢不需要啟動服務或授權。以主螢幕左上角為原點，向右和向下為正。按水平起點從左到右編號，同起點由上到下。前九台可用數字鍵，其他顯示 `-`。快捷鍵使用 N，不使用 Display ID。每次按下左 Option + N 都會依當下配置重新編號。拔插、重排或喚醒後，等螢幕穩定再按一次即可，也可以重新執行 `win-keys monitors` 確認編號。

啟動服務後，按住左 Option + 主鍵盤數字 N，只有目標螢幕中央顯示大編號。放開任一鍵即隱藏。有效組合會占用該特殊字元，不補送。右 Option、無效編號和加按 Command、Control 或 Shift 的組合維持原行為。

中央編號框和左右空框固定為 112 × 112 點，間距 14 點。編號所在格代表目前 Space，每個空框代表該方向還有一個 Space。超出螢幕邊緣的部分會被裁切。例如從最左側按 →，切換後會從 `[1] □ □` 變成 `□ [1] □`。提示透過 macOS 私有介面唯讀查詢，無法確認排列時只顯示編號。

保持左 Option + N，按放 ←／J 往左、→／L 往右，就能切換該螢幕的 Space，可以連按或換向。預設在安全可行時保留原視窗焦點。保持左 Option + N 再按 I（不必先切換），將鍵盤焦點移至目標螢幕最前方可辨識的視窗，不再切換 Space。多個視窗並排時依 macOS 視窗堆疊順序（Z-order）從前到後選取第一個符合條件的視窗，不依左右位置或自行記錄使用歷史。確認目標視窗真的取得鍵盤焦點後才立即隱藏編號並結束選取；等待逾時仍可重試，放開組合鍵前不再觸發其他快捷鍵。切換時提示暫時隱藏，確認最新排列後才重新顯示。未進入螢幕選擇模式時，Option + ←／→、J 保留原生行為，Option + L 鎖定、Option + E 開啟 Finder、Option + I 開啟系統設定不變。

**避免誤觸鎖定或系統設定**　按住左 Option 再按主鍵盤數字 0–9 後，即使編號無效或先放開數字，L 和 I 也不會觸發全域動作。放開左 Option 再按即可恢復。0 不對應任何螢幕，仍交給原 App。若同時按住多個數字，先按住的有效編號優先，放開後可重新按下有效數字改選。

無法安全辨識目標視窗時不強制切換焦點。

- 請先啟用 macOS 的「顯示器具有獨立的 Spaces」和 Mission Control 的 Control + ←／→。系統快捷鍵若已改綁，請先還原。
- 按住左 Option + N 就會定位。若作用中螢幕和游標都在目標螢幕，游標留在原位。其他情況會暫移到目標中央，移動滿 60 ms 後即可送出方向鍵。連按和換向都不另加等待，最多暫存八步。
- 放開左 Option 或原數字任一鍵就結束選取，隱藏提示並取消尚未送出的方向鍵與聚焦請求。已送給 macOS 的動作仍可能完成。要用 I 轉移焦點，請保持按住左 Option + N 直到編號消失。
- 每次選取都重新取得螢幕和 Space 資料。沒有送出聚焦請求時，只有原作用中螢幕仍在原 Space、游標未被移動才嘗試還原游標。送過方向鍵且原視窗仍安全可見時，才嘗試還原焦點。
- 拖曳時或無法辨識來源 Space 時略過操作。若自行移動滑鼠或改變螢幕配置，取消餘下步驟，不搶回游標。

實際切換速度仍取決於 macOS，快速連按時請以畫面結果為準。若遇到問題，歡迎[回報](https://github.com/andrew0928/win-keys/issues)，附上版本、macOS 版本、螢幕數量與操作步驟即可。

## 透過 Homebrew 安裝

適用於已安裝 [Homebrew](https://brew.sh/) 的 Apple Silicon Mac。正式版由 [andrew0928/tools](https://github.com/andrew0928/homebrew-tools) 提供，內含一個 ad hoc 簽章的 arm64 執行檔與版權聲明。無需安裝 Rust。以下指令都用一般帳號執行，不加 `sudo`。

### 1. 安裝正式版

若 Homebrew 提示 `untrusted tap`，先透過 `brew tap-info andrew0928/tools` 確認來源，並檢視 [Formula](https://github.com/andrew0928/homebrew-tools/blob/main/Formula/win-keys.rb)。[Homebrew 載入 Formula 時可以你的權限執行程式碼](https://docs.brew.sh/Tap-Trust)。若你信任這個來源，可執行 `brew trust --formula andrew0928/tools/win-keys`，只信任這個 Formula，再重試安裝。

```sh
brew install andrew0928/tools/win-keys
win-keys --version
realpath "$(brew --prefix win-keys)/bin/win-keys"
```

複製最後一行輸出的完整路徑，下一步會用到。以 [v0.3.0](https://github.com/andrew0928/win-keys/releases/tag/v0.3.0) 為例，路徑是 `/opt/homebrew/Cellar/win-keys/0.3.0/bin/win-keys`。請以自己電腦上 `realpath` 的結果為準。

### 2. 設定 win-keys 的輔助使用權限

win-keys 需要這項權限才能攔截全域快捷鍵並送出鎖定指令。**只授權上一步找到的 `win-keys` 執行檔，Terminal 不需要授權。**

在 Terminal 執行下列指令可直接開啟權限設定頁。授權仍須手動完成。

```sh
open 'x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility'
```

也可以從「系統設定 → 隱私權與安全性 → 輔助使用」進入。英文介面為 **System Settings → Privacy & Security → Accessibility**，部分 macOS 版本的最後一項叫 **Device Control and Data Access**。

1. 在權限清單下方按 **＋**，若系統要求，請先驗證身分。
2. 在選擇檔案的視窗按 **⌘⇧G**（Command + Shift + G），貼上剛才複製的完整路徑，按 Return。
3. 選取 `win-keys`，按「打開」（Open），確認清單中 `win-keys` 旁的開關已開啟。

**看到五個 OK 時，先確認授權範圍。** macOS 27.3 起可能顯示 System & App Protection Override。五項 OK 是對完整控制風險的逐項確認，無法單獨勾選快捷鍵需要的權限。完整控制可存取私人資料、監看按鍵並操作其他 App。若不確定請按 Cancel。若系統提供限制特定 App 的選項，可先限制再測試，部分功能可能無法使用。詳見 [Apple 說明](https://support.apple.com/en-us/149699)，或讓 Agent 讀取 `win-keys --skill accessibility` 陪你逐步確認。

### 3. 啟動服務並試按快捷鍵

完成授權後啟動背景服務。關掉 Terminal 後仍可使用。`run` 只在本次登入期間生效，下次登入需再執行一次。

```sh
brew services run win-keys
```

等幾秒後按 **⌥E**，應該會開啟一個新的 Finder 視窗。按住左 **⌥ + 1** 可確認第一台螢幕的編號。**⌥L 會真的鎖定畫面**，請在方便解鎖時再測。

## 升級

### 1. 停止服務並升級

```sh
brew services stop win-keys
brew update
brew upgrade andrew0928/tools/win-keys
win-keys --version
realpath "$(brew --prefix win-keys)/bin/win-keys"
```

複製最後一行輸出的新版執行檔路徑。若 Homebrew 顯示已是最新版，且原授權仍有效，可直接執行第 3 步。

### 2. 移除舊授權，加入新版

升級後，舊的權限開關即使仍亮著，新版也可能無法使用。請開啟輔助使用權限清單。

```sh
open 'x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility'
```

選取舊的 `win-keys`，按 **−** 移除。若清單沒有舊項目，可略過移除。接著按 **＋**，在選檔視窗按 **⌘⇧G**，貼上**新版路徑**，按 Return，選「打開」，確認新版開關已開啟。

### 3. 重新啟動服務

```sh
brew services run win-keys
```

等幾秒後按 **⌥E**，確認 Finder 開啟新視窗。這裡用 `stop` 和 `run` 分兩步重啟，因為 `brew services restart` 也會註冊登入自動啟動。

## 移除

### 1. 停止服務

```sh
brew services stop win-keys
```

停止後，所有快捷鍵都會恢復原有行為。若你是在前景執行 `win-keys run`，請在該終端機按 **Control + C** 結束。

### 2. 移除輔助使用授權

```sh
open 'x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility'
```

在權限清單選取 `win-keys`，按 **−** 移除。若清單中已沒有 `win-keys`，直接進行下一步。

### 3. 解除安裝

```sh
brew uninstall win-keys
```

若 Homebrew 提示仍有舊版，執行 `brew list --versions win-keys` 查看。確認要移除所有剩餘版本後，再執行 `brew uninstall --force win-keys`。

## 疑難排解

若按鍵沒有反應，執行以下指令檢查服務及最近的日誌。

```sh
brew services info win-keys
tail -n 5 "$(brew --prefix)/var/log/win-keys.log"
```

確認服務顯示 `Running: true`，且日誌中相同 PID 的那行有 `tap=active mode=shortcuts`。服務只處理快捷鍵所需的按鍵狀態，不記錄輸入內容。啟用安全輸入時會暫停快捷鍵。

| 現象 | 處理方式 |
| --- | --- |
| 日誌顯示 `access unavailable` | 執行 `brew services stop win-keys`，依[升級](#升級)第 2、3 步重新授權並啟動。 |
| 畫面顯示 `Loaded: true`，快捷鍵沒有反應 | 核對 `Running`、最新 PID 和日誌。服務啟動失敗不會自動重試。修正問題後先 `stop` 再 `run`。 |
| 出現 `win-keys: already running` | 每個 macOS 帳號只允許一份 `run`，包含前景、服務和 `run --probe`。前景用 Control + C 結束，服務用 `brew services stop win-keys`。 |
| `win-keys doctor` 與服務結果不同 | `doctor` 只檢查當次前景程序。背景服務的權限以它自己的日誌和實際快捷鍵為準。 |

重複啟動會以結束碼 1 退出，既有程序繼續運作。程序結束後作業系統會自動解除鎖定，無需刪除快取中的鎖檔。

## 從原始碼建置

使用 Apple Silicon Mac、Rust 1.89 以上與 Xcode Command Line Tools。Cargo 會用系統 Clang 將[呼叫 Finder 的 AppKit 程式碼](src/macos/finder.m)連進同一個執行檔。

```sh
cargo fetch --locked
cargo test --locked --offline
cargo build --release --locked --offline
target/release/win-keys --help
target/release/win-keys doctor
```

`win-keys run` 可在前景執行，按 Control + C 結束。`doctor` 缺少權限時會回傳 1。測試專用的 `run --probe` 會送出一組 F20 並停留在放行模式，請先確認 F20 不會觸發其他操作。一般使用不需要這個選項。

製作發行包需要 Python 3 與 Rust 工具鏈的 `rust-docs`。從專案根目錄執行 `python3 scripts/package-release.py`，腳本會在兩個乾淨目錄重建、簽章並比對執行檔，通過後把封存檔及 SHA-256 寫入 `target/dist/`。腳本只做本機打包。

## 重跑開發實驗

[螢幕編號預覽](docs/design/monitor-poc/README.md)可獨立測試左 Option + 數字的中央提示。日常使用請直接執行正式版服務，不必安裝實驗 App。

[兩個原始 POC 的操作與畫面](docs/design/replay/README.md)保留了指定螢幕切換 Space 的實驗與前景按鍵計數視窗。先停止正在執行的 win-keys。從完整 Git 副本執行 `./docs/design/replay/poc keys` 開啟計數視窗，或執行 `./docs/design/replay/poc spaces` 檢查切換實驗的權限。

## 作者與授權

Andrew Wu（[andrew0928](https://github.com/andrew0928)）。原創程式碼和隨附文件採用 [MIT License](LICENSE)，第三方元件沿用各自的授權。

## 專案維護紀錄

測試下一版時，請依[本機 Homebrew 驗證](docs/local-homebrew.md)試裝、啟動服務、測試快捷鍵、升級與清理。

[操作規格](docs/requirements.md)與[實機驗收計畫](docs/poc.md)涵蓋前兩階段。多螢幕切換的技術驗證見[原始實驗](docs/design/space-poc/README.md)。另見[單檔服務測試](docs/design/service-probe/README.md)、[單一執行個體](docs/design/single-instance.md)與[發行流程](docs/release.md)。

[ADR-1](.project-roadmap/decisions/ADR-1.md) 說明單檔發行與權限設計。[RM-1](.project-roadmap/plans/RM-1.md) 排定開發階段，[RM-2](.project-roadmap/plans/RM-2.md) 追蹤第一階段，[RM-3](.project-roadmap/plans/RM-3.md) 追蹤第二階段的螢幕編號提示與 Space 切換。正式 Formula 與服務設定由 `andrew0928/homebrew-tools` 統一維護。

`.project-*` 目錄存放 AEP 的工作紀錄、規劃與專案規則。請勿自行搬移、刪除或直接修改內容。依 [AGENTS.md](AGENTS.md) 查閱程序，使用 `aep doctor` 和 `aep check` 檢查專案設定。
