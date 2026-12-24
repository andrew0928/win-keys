# 從 Homebrew 安裝完成到第一次打開 Finder

這是給 Agent 的完整操作流程。先確認使用者的目標，能在本機操作就代為執行已委託的步驟，否則一次給一個指令並等候結果。不要一次貼出整份清單。遇到身分驗證、授權開關或按鍵測試時，停下來讓本人操作。不要索取密碼、代按權限開關或重設系統權限。

## 1. 找對要授權的版本

先說明「win-keys 需要輔助使用權限來辨認全域快捷鍵並送出系統按鍵。只需授權 win-keys，Terminal 和 Agent 都不用。」單檔採 ad hoc 簽章，未用 Developer ID。升級後路徑會改變，可能需要重新授權。

逐一執行下列唯讀檢查。只有安裝版本與執行中的服務相符，且符合第 3 步的 PID 和日誌條件時，才直接到第 4 步。

```sh
brew list --versions win-keys
realpath "$(brew --prefix win-keys)/bin/win-keys"
"$(brew --prefix win-keys)/bin/win-keys" --version
brew services info win-keys
tail -n 5 "$(brew --prefix)/var/log/win-keys.log"
```

### Homebrew 拒絕載入時

任何一步看到 `untrusted tap` 或 `Refusing to load formula`，先暫停原流程。這是 Homebrew 對程式碼來源的檢查，調整 macOS 輔助使用無法解決。

1. 比對錯誤列出的完整名稱與 `andrew0928/tools/win-keys`。用 `brew tap-info andrew0928/tools` 核對來源為 [andrew0928/homebrew-tools](https://github.com/andrew0928/homebrew-tools)，讓本人可檢視 [Formula](https://github.com/andrew0928/homebrew-tools/blob/main/Formula/win-keys.rb)。名稱或來源不符、無法核實時停下。
2. 告知本人 Homebrew 載入第三方 Formula 時可以使用本人權限執行程式碼。問「你信任這個來源，願意只信任 win-keys 這個 Formula 嗎？」等待本人確認。若拒絕則停下。
3. 同意後執行 `brew trust --formula andrew0928/tools/win-keys`。成功後只重試剛才失敗的指令。若仍失敗，保留錯誤，檢查 `brew --version` 和 `brew help trust`。不要信任整個 tap、關閉信任檢查或加 sudo。參考 [Homebrew Tap Trust](https://docs.brew.sh/Tap-Trust)。

### 核對安裝與程序

- 首次安裝可能還沒有日誌。找不到檔案時先核對 Homebrew 安裝，勿猜版本或使用範例路徑。安裝指令是 `brew install andrew0928/tools/win-keys`。
- 若在升級，先執行 `brew services stop win-keys`，再執行 `brew update`、`brew upgrade andrew0928/tools/win-keys`，重查新版路徑。不要預先移除仍有效的權限。
- 若另有開發版或前景程序在執行，用 `pgrep -x win-keys` 和 `ps -p PID -o command=` 核對身分，將 PID 換成實際數字。先確認使用者要保留哪一份，勿自行終止程序或移除另一份授權。

## 2. 陪使用者完成手動操作

把 realpath 輸出的完整路徑獨立放在可複製的程式碼區塊。替使用者開啟權限頁。

```sh
open 'x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility'
```

若沒有開到正確位置，從「系統設定 → 隱私權與安全性 → 輔助使用」進入。英文是 System Settings → Privacy & Security → Accessibility，部分版本顯示 Device Control and Data Access。請找可以用 ＋ 加入程式的清單。

1. 若升級後權限失效，先停止該 Homebrew 服務。即使舊開關亮著，也請本人選取已確認的舊版 win-keys，按 − 移除。同名項目無法辨認時先停下釐清。首次安裝跳過此步。
2. 請本人按 ＋，如有要求，直接向 macOS 驗證身分。出現選檔視窗後按 ⌘⇧G（Command + Shift + G）。
3. 貼上剛才的完整路徑，按 Return，選取 win-keys，按「打開」(Open)，開啟旁邊的開關。

### macOS 27.3 起可能出現的控制權限警告

看到 **System & App Protection Override** 或「Your Mac will not be able to protect your data」時先停下。核對對話框中的名稱與剛才加入的 win-keys。若看到其他程式、要求 Full Disk Access（完整磁碟存取權）或不確定來源，請本人按 Cancel，先核對路徑。不要另開完整磁碟存取權。

- 若可選擇特定 App，先說明可限制範圍。使用者可選擇限制後到第 3、4 步驗證。此模式下全域快捷鍵是否都可用尚未確認。
- 若看到五項 **OK**，這些是逐項確認廣泛授權的風險，無法靠只按其中幾項挑選功能。完整授權可讓程式讀寫或匯出資料、查看隱藏與已刪除的照片、以本人身分瀏覽網站、控制 Mac 與設定、監看視窗與按鍵。這些描述的是系統允許的能力，不能據此推斷 win-keys 有使用每一項。
- 先問「你要取消、限制可控制的 App（若有此選項），還是接受完整控制的風險？」等待本人決定。取消就停下，不反覆提示。只有本人明確選擇完整控制，才引導本人捲動清單，逐項閱讀並按 OK，最後由本人按 **Allow System & App Protection Override** 並在 macOS 完成驗證。Agent 不代按。可日後回到「隱私權與安全性」移除授權。詳見 [Apple 權限說明](https://support.apple.com/en-us/149699)。

詢問「清單裡的 win-keys 已開啟了嗎？」等候回覆。若對方找不到項目，先確認目前畫面和語言，再引導下一個動作。完成這步只代表使用者已操作開關。

## 3. 啟動並確認背景服務

若服務已正常運作，免重啟。需要重載權限或清除已載入的失敗工作時，先執行 `brew services stop win-keys`。啟動使用 run，避免額外註冊登入自動啟動。

```sh
brew services run win-keys
brew services info win-keys
tail -n 5 "$(brew --prefix)/var/log/win-keys.log"
```

等幾秒再查一次。要求 Running 為 true，對照目前 PID 與同一 PID 的 `tap=active mode=shortcuts`。若 info 沒有 PID，用 `launchctl list | grep -F ".win-keys"` 找出 Homebrew 的完整服務標籤，再用 `launchctl print "gui/$(id -u)/標籤"`（代入實際標籤）核對 PID 與執行路徑。忽略其他測試服務。將同一 PID 的啟動日誌中 `executable=` 路徑與第 1 步 realpath 比對。單看 Loaded、開關、前次啟動的日誌或前景 `win-keys doctor` 都無法證實本次服務已生效。

## 4. 請本人完成一次可見的測試

問「請按一次 ⌥E，有多開一個 Finder 視窗嗎？」等候回答。不要用鎖定或睡眠測試。分開回報手動設定、服務狀態與快捷鍵結果。若沒有本人確認，明確標示快捷鍵待測。

成功後繼續教學。⌥I 開系統設定，⌥A 展開 Apple 選單、Esc 關閉，⌥L 鎖定，⌥S 讓整台 Mac 睡眠。字母搭配左右 Option 皆可。執行 `win-keys monitors`，選用實際列出的快捷鍵編號 N，請對方按住左 Option 和主鍵盤數字預覽，提醒對方游標可能暫移到目標中央，保持按住再按放 ←／J 或 →／L 可切換該螢幕的 Space，原視窗焦點在安全可行時保留；保持左 Option + N 再按 I（不必先切換） 可將焦點移至目標螢幕最前方可辨識的視窗，不再切換 Space。保持按住左 Option + N 直到焦點轉移、編號消失。放開數字或左 Option 任一鍵就結束選取，取消尚未送出的方向鍵與聚焦請求。若要試切換，確認顯示器使用獨立 Spaces、Control 加方向鍵已啟用、該側還有桌面。下次登入執行 `brew services run win-keys` 即可。

## 失敗時依現象處理，再回到第 3、4 步

- `access unavailable` 或路徑不符：先核對最新 PID、實際路徑和版本。若仍在執行舊版，先依第 3 步 stop 再 run，確認新版日誌。若本人選擇限制範圍，記錄限制與結果，先詢問是否要調整，勿自行擴權。確認為舊授權失效才回第 2 步。
- `already running`：依第 1 步辨認現有程序。若本人選擇結束前景版，請在原終端按 Control + C。
- 只有 Loaded 或日誌過期：確認服務狀態與 PID，核對最新啟動錯誤。已載入但停止時先 stop 再 run。
- 已啟動但 ⌥E 無反應：離開密碼欄位與安全輸入，放開其他修飾鍵，檢查其他快捷鍵工具是否占用 ⌥E。可請本人按住左 Option 加有效數字，若有編號，另查 Finder 與桌面位置。避免反覆重設授權。
- 仍無法確認時，說明已排除事項和卡住的步驟。回報只需版本、macOS 版本、症狀與去除個資的相關錯誤，不貼完整日誌或其他程序資訊。
