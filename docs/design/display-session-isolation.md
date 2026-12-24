# 多螢幕快捷鍵的 session 隔離

2026-12-24 S-30 設計與重構前檢查。檢查基準是 [v0.3.8](https://github.com/andrew0928/win-keys/tree/05aa563bfd4847ca8bc7b94ca3ba19de94428d74)。以下問題與實驗描述重構前的行為。實作依據為 C-31，採用任一鍵放開即結束的邊界。

## 邊界

按下左 Option 加有效的主鍵盤數字，成功選到螢幕時建立一次 `DisplaySession`。**放開左 Option 或原數字任一鍵，或以其他方式退出螢幕選擇模式，該次 session 就結束。** 在同一次左 Option 按住期間從 1 改選 2，也是兩個 session。即使再次選 1，仍須重新取得資料。

- 原數字仍按住時，沿用第一個有效編號優先的規則。數字重複事件不建立新 session。0 和不存在的螢幕只觸發輸入層的 L／I 防誤觸。
- I 確認成功就提早結束，保留已取得的目標焦點和游標位置。I 失敗且仍處於有效選取時，可在同一個 session 重試。切換動畫暫時隱藏提示並不表示退出。
- 畫面配置改變、滑鼠干預、Secure Input、睡眠或事件遺失導致重置、監聽停用、服務正常停止以及初始化失敗，都要有清理路徑。
- 結束時停止接受工作，禁止原操作繼續送鍵、要求聚焦、改畫面或取消新操作。只允許一次符合原有安全條件的收尾。下一次選取開始前，前一次由程式持有的資源及工作必須全部歸零。

## v0.3.8 的檢查結果

| 位置 | 觀察與證據 | 影響 |
|---|---|---|
| [badge.m 187–192](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/badge.m#L187) | 切換前呼叫 `orderOut:` 及設定計時器的入口沒有自己的 autorelease pool。Rust 在 [主迴圈](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos.rs#L351) 的 `win_keys_shortcut_turn` 返回後才呼叫它。實驗重現每輪殘留面板。 | 即使 `endBadge` 將全域參照清空，先前建立的面板和子物件仍可能存活。 |
| [badge.m 194–246](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/badge.m#L194) | 背景讀取與主佇列回呼捕捉 `tick`、`reading`、顯示器及版本資料。計時器身分和 revision 可以拒絕舊結果，已開始的查詢仍會完成。延遲實驗確認舊計時器存活到回呼。 | 防止舊結果回寫與完整釋放是兩個獨立條件。 |
| [selection.rs 23–70、79–87、111–129、164–194](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/selection.rs#L23) 與 [spaces.rs 76–94](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/spaces.rs#L76) | 數字或 Option 放開會清除 `selected`，卻保留共用的 `VecDeque<Step>`。每步都帶一份目標 ID、幾何、配置世代與 press。`next` 優先取舊步驟，甚至能在沒有 current 時從舊步驟啟動操作。 | 舊工作可在放鍵後繼續送出，已有八步時新選取的方向鍵會被攔截卻無法進入佇列。清空元素後仍重用配置。I 可繞過八步限制。 |
| [spaces.rs 138–180、299–345](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/spaces.rs#L138) 與 [macos.rs 369–380](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos.rs#L369) | 畫面先更新，切換器才跑。定位等待期間，舊 `current` 可能和新 `selected` 同時存在。舊操作出錯時，`abort` 會無條件隱藏目前面板、清掉選取和整個佇列。 | A 的失敗有機會取消 B。實驗驗證了這個狀態下的取消分支，未以實際拔插重現。 |
| [spaces.rs 226–297、352–377](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/spaces.rs#L226) 與 [shortcuts.rs 81–101](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/shortcuts.rs#L81) | `press` 在下次有效選取才遞增，放鍵不會增加 `input_epoch`。檢查相等時沒有要求選取仍存活。定位中的 I、等待 Space 穩定及 AX 確認都可能跨過放鍵。 | 在沒有新輸入時仍可能提出原本待送的聚焦請求，或繼續檢查舊視窗。已送出的系統請求另計。 |
| [badge.m 23–40](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/badge.m#L23)、[spaces.m 6–30、88–102、346–351、414–432](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/spaces.m#L6) | 面板、子視圖、標籤、計時器、排列狀態、游標座標、原 App、視窗、螢幕、Space、AX 物件和待確認焦點都是可變全域狀態。已有 `endBadge`、`forget` 與 `win_keys_cancel_focus`，但清理時點由不同路徑決定。 | 在切換器完成前，舊資源仍可用。全域函式也無法從參數確認自己操作的是哪一輪。沒有證據顯示每個欄位都洩漏。 |
| [selection.rs 28–33、124–146](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/selection.rs#L28) | `focus_requested` 同時表示工作狀態和終態按鍵保護，與 `captured` 共用生命週期。 | 應將已吞下按鍵的配對和終態保護從待執行焦點請求拆開。 |
| [session_space.h 30–47](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/session_space.h#L30)、[space_row.h 76–93](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/space_row.h#L76)、[spaces.m 196–204](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/spaces.m#L196) | 兩個位置各自首次載入 SkyLight，還有首次使用才解析的 AX 函式指標。雖然在手勢內初始化，之後供整個服務使用。 | 合併為服務啟動時準備的唯讀函式表，明確管理模組生命週期。不得保存查詢結果或特定視窗。 |

### 已經隔離或應歸服務管理的部分

- [monitors.m](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/monitors.m) 釋放枚舉用的陣列，[monitors.rs](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/monitors.rs#L107) 每次重新擷取並比對配置世代。未發現跨次重用完整螢幕清單。殘留風險在目標副本及舊工作。
- [macos.rs](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos.rs#L95) 的 `Owned` 在離開作用域時釋放建立的事件。原始事件只借用。單例鎖、事件監聽、主迴圈、AppKit 初始化與顯示器變更觀察屬於服務。顯示器觀察建議由服務註冊並在正常結束時解除。
- [hotkeys.rs](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/hotkeys.rs)、[selection.rs](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/selection.rs#L79) 需要配對按下、重複及放開。如果先放數字，直到左 Option 放開仍須保護 L／I。如果先放左 Option，仍須吞掉已攔截的數字放鍵。服務預先擁有的鍵位旗標即可表示，不留下螢幕、視窗或舊 session 參照。
- [Apple 選單](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/apple_menu.m#L36) 的忙碌旗標和背景 AX 工作、[系統設定](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/settings.m) 的完成回呼屬於獨立快捷鍵，可能晚於螢幕操作完成。Finder 每次解析程序，睡眠操作在呼叫返回後關閉連線。未發現這些功能共用螢幕選取物件。
- 歷史實驗中的 [monitor-poc](monitor-poc/overlay.h)、[space-poc](space-poc/hotkeys.m)、[space-latency](space-latency/poc.rs) 等有全域或 thread-local 狀態。[正式建置清單](https://github.com/andrew0928/win-keys/blob/05aa563bfd4847ca8bc7b94ca3ba19de94428d74/src/macos/build.rs) 沒有把它們編入服務。測試替身、CLI 指南與發布腳本也沒有參與常駐選取。

## S-30 實作

[Rust 選取狀態](../../src/macos/selection.rs)負責輸入的有效期。[主迴圈](../../src/macos/spaces.rs)擁有建立、執行和收尾的順序。[原生物件](../../src/macos/display_session.h)只屬於單次操作。整個服務沿用單一執行檔和主執行緒，不需要額外程序、依賴或 thread-local 狀態。

```text
TapContext + DisplayService
├─ 按鍵配對、L／I 保護、操作序號、輸入與顯示器配置世代
├─ 事件監聽、配置變更通知、系統函式表
└─ Selection
   ├─ active     Option<DisplaySession>
   │  ├─ id、當次目標、最多八個方向鍵及最後一次 I
   │  └─ Runtime  定位期限、焦點階段、唯一原生 handle
   │     └─ WKDisplaySession  面板與排列、游標、Space、視窗和 AX 參照
   └─ closing    至多一個已失效的 Runtime，只能收尾
```

1. [事件回呼](../../src/macos.rs)在按下有效數字時取得當下螢幕資料並建立新 ID。放鍵立即移除 active、丟棄未送命令，原生物件交由主迴圈收尾。已吞下的按鍵仍須配對放開，L／I 防誤觸持續到左 Option 放開。這些旗標沒有螢幕、視窗或工作參照。
2. 回呼不執行 AppKit 清理。若同一輪又選取，只記下新輸入。主迴圈先呼叫 `retire`，舊資源釋放後才會執行下一次 `Runtime::begin`。執行平台呼叫時，主迴圈暫時持有 Runtime，不持有輸入狀態的可變借用。返回後只交還給相同 ID。舊 ID 的取消和聚焦結果都不能改變新操作。
3. 一般放鍵時，原 Space、游標與視窗仍符合安全條件才嘗試還原一次。已接受轉移焦點的操作或環境失效時不反向搶焦點。完整 Control 方向鍵一旦開始送出就配對送完。已交給 macOS 的動畫和聚焦請求仍可能稍後生效。
4. [面板操作](../../src/macos/badge.m)含切換前隱藏和關閉，各自使用局部 autorelease pool。[Native 的 Drop](../../src/macos/spaces.rs)關閉面板並交還原生 handle。[ARC 與 dealloc](../../src/macos/display_session.m)負責釋放物件和剩餘 AX 參照。這條兜底路徑不送鍵、不移動游標、不請求視窗啟用。
5. 服務啟動時解析選用的系統函式並註冊配置變動通知，停止時解除。只保留函式及配置世代，不保存查詢結果。

### 排列更新

[空間列](../requirements.md#空間列)改用主迴圈期限，不建立計時器或背景工作。每輪先送出已就緒的輸入，再於需要時同步查詢一次排列，直接使用結果。平時約 120 ms，送鍵後約 16 ms 首次重查，尚未穩定時約 32 ms 再查。事件回呼與閒置時不查排列。慢查詢仍可能延遲主迴圈，需另外觀察快速連按、睡眠喚醒及 Sidecar 的體感。

## 操作差異及驗收

[目前規格](../../.project-roadmap/specs/monitor-selection/spec.md)要求退出即取消未送命令。跨螢幕尚在等 60 ms 定位，或按 I 正等動畫穩定就放開，這次可能不切換或不轉移焦點。已送出的動作仍由 macOS 處理。

| 驗收情境 | 必須觀察到的結果 |
|---|---|
| 先放數字、先放左 Option、同一數字連續重選、保持左 Option 改選 | 結束當下舊 ID 失效。新 session 開始前舊 handle、面板、計時器、待處理命令、AX 參照及進行中的工作都歸零。 |
| 定位中放鍵、八步滿載、排隊中的 I、等候 Space 穩定、等待 AX 確認 | 未發送的操作取消。A 不再發送命令，A 的取消不能刪除 B 的動作。B 第一個合法動作可接受。 |
| 延遲回呼、螢幕拔插、睡眠、Secure Input、使用者移動滑鼠、建立失敗、服務退出 | 所有路徑使用同一清理機制，不重播舊操作，不搶回不安全的游標或焦點。 |
| 0、無效編號、I 成功後仍按住、左右 Option 交替 | 保護 L／I，保留必要的按鍵配對。放開左 Option 再按可使用原快捷鍵。 |
| 連續 200 次建立、切換前隱藏及放開，包含快速與延後放鍵 | 每輪透過弱參照、原生資源及工作計數檢查釋放。持續觀察 footprint 趨勢，不將記憶體回到啟動值當作物件釋放證明。 |

## S-30 驗證

macOS 27.3、Apple Silicon、Rust 1.93.1。在候選工作目錄執行以下測試。第二行需要穩定的圖形工作階段，使用透明、不可取得鍵盤焦點的面板，未送出真實快捷鍵。

```sh
cargo test --locked --offline
cargo test --locked --offline -- --ignored --test-threads=1 --nocapture
```

- Rust 回歸測試涵蓋先放左 Option 或數字、排隊滿載、同鍵與異鍵重選、過期取消及焦點結果。另用真實原生 handle 模擬定位、等候穩定、等待聚焦確認三個階段，驗證收尾後只有新命令。
- [原生測試](../../tests/session-space.m)在 200 輪中分別取消聚焦、明確清除或直接銷毀，兩個 AX 參照各自釋放後，測試物件的引用計數每輪都回到基準。
- [雙螢幕測試](../../tests/badge.m)驗證編號、實際置中及偏移校正。壓力測試建立面板、顯示、切換前隱藏、關閉並銷毀共 200 輪。每輪事件處理後 session、面板、方框與標籤的弱參照都歸零。一次測試程序的 footprint 從第 1 輪 10.33 MiB 到第 200 輪 11.02 MiB。這是隔離測試的觀察值，不能用來推算常駐服務的節省量。
- 實機驗收使用候選提交 `737b198` 的 release 執行檔，經使用者授權後以 launchd 啟動，確認兩項權限和事件監聽正常。使用者在內建螢幕與外接螢幕交替選取，確認編號、方向鍵、放鍵及改選正確。另確認 I 能轉移焦點。未重測拔插螢幕、合蓋喚醒及 Sidecar。
- 維持 [PR #1](https://github.com/andrew0928/win-keys/pull/1) 的單次聚焦行為。對 [合併時的程式碼](https://github.com/andrew0928/win-keys/blob/4f74951e47dccecb2c492c21838bbfd066ec9c7a/src/macos/selection.rs#L135-L140) 另做隔離測試，成功後仍按住左 Option + N 再按放 I 四次，沒有新增聚焦命令。重新選取仍以當下第一個合格視窗為準，不輪切視窗。

## v0.3.8 檢查證據與限制

macOS 27.3、Apple Silicon。掃描版本庫內正式程式、測試、建置和發布腳本、歷史實驗。以下實驗只在獨立暫存程序或副本執行，未切換使用者的桌面。

- 面板實驗使用透明視窗與正式的建立和關閉流程。40 輪單純開關剩 0 個，加入切換前隱藏剩 40 個，僅在該入口使用局部 autorelease pool 後剩 0 個。每次等 1.45 秒再放鍵，五輪的對照結果為 5 與 0。
- 暫停一筆模擬的背景排列讀取，結束 A 後面板已銷毀，但 A 的無效計時器仍存活。恢復查詢後，舊回呼未覆寫 B 的測試排列，計時器隨後才釋放。
- Rust 狀態機實驗包含兩種放鍵順序、A 滿載後立即改選 B、舊取消分支，以及未推進主迴圈時連續 16 次選取並要求 I。刻意控制時序以驗證允許的狀態，未量測真實鍵盤上的發生率。原有 75 項自動測試及三個臨時觀察測試通過。
- 既有 `readRow` 在獨立程序讀取當下主螢幕，首次 19.48 ms，其後 100 次中位數 1.22 ms、P95 1.69 ms、最大 7.59 ms。未測動畫、Sidecar 或喚醒過程，不能據此保證最壞延遲。
- 常駐服務的記憶體觀察來自 S-27d 開發版。CoreGraphics 色彩轉換快取、AppKit 內部資料和配置器保留頁面屬於系統管理範圍。可驗收的是程式不再擁有或沿用舊 session 資源，以及隔離測試中物件確實釋放。無法要求 macOS 將所有共用快取或已提交的外部操作同步撤銷。
