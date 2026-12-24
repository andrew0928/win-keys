# 多螢幕快捷鍵的 session 隔離

2026-12-24 S-30 設計與重構前檢查。檢查基準是 [v0.3.8](https://github.com/andrew0928/win-keys/tree/05aa563bfd4847ca8bc7b94ca3ba19de94428d74)。以下問題與實驗描述重構前的行為。實作依據為 C-31，採用任一鍵放開即結束的邊界。

## 邊界

按下左 Option 加有效的主鍵盤數字，成功選到螢幕時建立一次 `DisplaySession`。**放開左 Option 或原數字任一鍵，或以其他方式退出螢幕選擇模式，該次 session 就結束。** 在同一次左 Option 按住期間從 1 改選 2，也是兩個 session。即使再次選 1，仍須重新取得資料。

- 原數字仍按住時，沿用第一個有效編號優先的規則。數字重複事件不建立新 session。0 和不存在的螢幕只觸發輸入層的 L／I 防誤觸。
- I 確認成功就提早結束，保留已取得的目標焦點和游標位置。I 失敗且仍處於有效選取時，可在同一個 session 重試。切換動畫暫時隱藏提示並不表示退出。
- 畫面配置改變、滑鼠干預、Secure Input、睡眠或事件遺失導致重置、監聽停用、服務正常停止以及初始化失敗，都要有清理路徑。
- 結束時停止接受工作，禁止原操作繼續送鍵、要求聚焦、改畫面或取消新操作。只允許一次符合原有安全條件的收尾。下一次選取開始前，前一次由程式持有的資源及工作必須全部歸零。

## 在正式程式發現的問題

| 位置 | 觀察與證據 | 影響 |
|---|---|---|
| [badge.m 187–192](../../src/macos/badge.m#L187) | 切換前呼叫 `orderOut:` 及設定計時器的入口沒有自己的 autorelease pool。Rust 在 [主迴圈](../../src/macos.rs#L351) 的 `win_keys_shortcut_turn` 返回後才呼叫它。實驗重現每輪殘留面板。 | 即使 `endBadge` 將全域參照清空，先前建立的面板和子物件仍可能存活。 |
| [badge.m 194–246](../../src/macos/badge.m#L194) | 背景讀取與主佇列回呼捕捉 `tick`、`reading`、顯示器及版本資料。計時器身分和 revision 可以拒絕舊結果，已開始的查詢仍會完成。延遲實驗確認舊計時器存活到回呼。 | 防止舊結果回寫與完整釋放是兩個獨立條件。 |
| [selection.rs 23–70、79–87、111–129、164–194](../../src/macos/selection.rs#L23) 與 [spaces.rs 76–94](../../src/macos/spaces.rs#L76) | 數字或 Option 放開會清除 `selected`，卻保留共用的 `VecDeque<Step>`。每步都帶一份目標 ID、幾何、配置世代與 press。`next` 優先取舊步驟，甚至能在沒有 current 時從舊步驟啟動操作。 | 舊工作可在放鍵後繼續送出，已有八步時新選取的方向鍵會被攔截卻無法進入佇列。清空元素後仍重用配置。I 可繞過八步限制。 |
| [spaces.rs 138–180、299–345](../../src/macos/spaces.rs#L138) 與 [macos.rs 369–380](../../src/macos.rs#L369) | 畫面先更新，切換器才跑。定位等待期間，舊 `current` 可能和新 `selected` 同時存在。舊操作出錯時，`abort` 會無條件隱藏目前面板、清掉選取和整個佇列。 | A 的失敗有機會取消 B。實驗驗證了這個狀態下的取消分支，未以實際拔插重現。 |
| [spaces.rs 226–297、352–377](../../src/macos/spaces.rs#L226) 與 [shortcuts.rs 81–101](../../src/macos/shortcuts.rs#L81) | `press` 在下次有效選取才遞增，放鍵不會增加 `input_epoch`。檢查相等時沒有要求選取仍存活。定位中的 I、等待 Space 穩定及 AX 確認都可能跨過放鍵。 | 在沒有新輸入時仍可能提出原本待送的聚焦請求，或繼續檢查舊視窗。已送出的系統請求另計。 |
| [badge.m 23–40](../../src/macos/badge.m#L23)、[spaces.m 6–30、88–102、346–351、414–432](../../src/macos/spaces.m#L6) | 面板、子視圖、標籤、計時器、排列狀態、游標座標、原 App、視窗、螢幕、Space、AX 物件和待確認焦點都是可變全域狀態。已有 `endBadge`、`forget` 與 `win_keys_cancel_focus`，但清理時點由不同路徑決定。 | 在切換器完成前，舊資源仍可用。全域函式也無法從參數確認自己操作的是哪一輪。沒有證據顯示每個欄位都洩漏。 |
| [selection.rs 28–33、124–146](../../src/macos/selection.rs#L28) | `focus_requested` 同時表示工作狀態和終態按鍵保護，與 `captured` 共用生命週期。 | 應將已吞下按鍵的配對和終態保護從待執行焦點請求拆開。 |
| [session_space.h 30–47](../../src/macos/session_space.h#L30)、[space_row.h 76–93](../../src/macos/space_row.h#L76)、[spaces.m 196–204](../../src/macos/spaces.m#L196) | 兩個位置各自首次載入 SkyLight，還有首次使用才解析的 AX 函式指標。雖然在手勢內初始化，之後供整個服務使用。 | 合併為服務啟動時準備的唯讀函式表，明確管理模組生命週期。不得保存查詢結果或特定視窗。 |

### 已經隔離或應歸服務管理的部分

- [monitors.m](../../src/macos/monitors.m) 釋放枚舉用的陣列，[monitors.rs](../../src/macos/monitors.rs#L107) 每次重新擷取並比對配置世代。未發現跨次重用完整螢幕清單。殘留風險在目標副本及舊工作。
- [macos.rs](../../src/macos.rs#L95) 的 `Owned` 在離開作用域時釋放建立的事件。原始事件只借用。單例鎖、事件監聽、主迴圈、AppKit 初始化與顯示器變更觀察屬於服務。顯示器觀察建議由服務註冊並在正常結束時解除。
- [hotkeys.rs](../../src/hotkeys.rs)、[selection.rs](../../src/macos/selection.rs#L79) 需要配對按下、重複及放開。如果先放數字，直到左 Option 放開仍須保護 L／I。如果先放左 Option，仍須吞掉已攔截的數字放鍵。服務預先擁有的鍵位旗標即可表示，不留下螢幕、視窗或舊 session 參照。
- [Apple 選單](../../src/macos/apple_menu.m#L36) 的忙碌旗標和背景 AX 工作、[系統設定](../../src/macos/settings.m) 的完成回呼屬於獨立快捷鍵，可能晚於螢幕操作完成。Finder 每次解析程序，睡眠操作在呼叫返回後關閉連線。未發現這些功能共用螢幕選取物件。
- 歷史實驗中的 [monitor-poc](monitor-poc/overlay.h)、[space-poc](space-poc/hotkeys.m)、[space-latency](space-latency/poc.rs) 等有全域或 thread-local 狀態。[正式建置清單](../../src/macos/build.rs) 沒有把它們編入服務。測試替身、CLI 指南與發布腳本也沒有參與常駐選取。

## 建議設計

保留單一執行檔與主事件迴圈，採用每次操作一個擁有者的方式，類似 DI 的 scoped lifetime。使用 Rust 的 [所有權與 Drop](https://doc.rust-lang.org/std/ops/trait.Drop.html) 配合 Objective-C ARC。主執行緒會依序執行多個 session，thread-local 儲存會長於手勢，背景工作還可能跨執行緒。這個需求不需要額外程序、容器或依賴。

```text
Service
├─ InputRouter     實體按鍵配對、L／I 保護、單調序號
├─ Platform        event tap、顯示器配置世代、系統函式表
└─ active          Option<DisplaySession>
   ├─ id、target、配置世代
   ├─ 有界命令佇列、定位與切換進度、焦點階段、更新期限
   └─ NativeSession  唯一持有的原生物件，僅主執行緒使用
      ├─ 面板、標籤、方框、排列與更新狀態
      └─ 原 App、座標、螢幕及 Space、視窗及待確認 AX 參照
```

1. 將現有 [Session](../../src/macos.rs#L130) 改名為 `Service` 或 `TapContext`。有效選取才建立不可複製的 `DisplaySession`。用獨立 ID 區分同一台螢幕的兩次選取。配置世代只判斷配置是否改變。
2. 按鍵回呼只判斷路由、標記失效及交付輸入。放鍵或取消時立即撤銷舊 ID 的操作權。不要在事件回呼內等待、執行 AppKit 清理或跨 FFI 保持 Rust 可變借用。即使同一輪收到下一個按鍵，也只能先記下新意圖。
3. 主迴圈優先結束舊操作，再建立新操作。所有結束路徑進入 `end(id, reason)`。只允許匹配的 ID 取走 active，重複結束或上次的取消都無效。清空未送出的命令，停止刷新和焦點確認，關閉面板。一般放鍵只在原 Space、游標與視窗仍安全時同步還原一次。聚焦成功、已送出轉移請求或環境失效時避免反向搶焦點。最後釋放原生及 Rust 擁有的資源。`Drop` 只負責兜底釋放，不能送鍵或啟用視窗。
4. 每個原生操作顯式接受本次 session 的不透明 handle。移除可變的面板及焦點全域變數。對每次從 Rust 進入 AppKit 的操作與背景迴圈設置局部 [autorelease pool](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/MemoryMgmt/Articles/mmAutoreleasePools.html)，包含切換前隱藏和銷毀。避免整個服務共用一個長壽命 pool。
5. 每次原生副作用前驗證操作仍有效。完整 Control 方向鍵組合一旦開始送出，必須配對完成，不能留下卡住的修飾鍵。已交給 macOS 的動畫或 AX 請求可能稍後生效，服務不再追發或重試。

### 排列查詢是最需要驗證的取捨

嚴格邊界下，優先試用主迴圈既有的更新期限，移除每輪會捕捉計時器的非同步工作。由主迴圈在輸入處理後、需要更新時才讀取一次排列，當次消化結果並清空暫存。禁止在 event tap 回呼內查 SkyLight，避免每圈或閒置時查詢。保留原本的動畫穩定條件及退回只顯示編號的行為。

這會改動 [現有的非同步要求](../requirements.md#空間列)。同一執行緒上的慢查詢仍可能延遲事件處理。應先測首次操作、快速連按、睡眠喚醒及 Sidecar。如果必須保留背景查詢，工作不得捕捉面板、timer、AX 參照或整個 session。需撤銷舊結果、確認舊工作已退出且不阻塞 event tap，才能開下一個 session。若工作在放鍵後仍持有本次資料，就不能宣稱達到放鍵時全部釋放。[Apple 對取消工作的說明](https://developer.apple.com/documentation/dispatch/dispatchworkitem/cancel%28%29)也指出已開始的工作不會被取消呼叫中斷。

## 操作差異及驗收

[現行規格](../../.project-roadmap/specs/monitor-selection/spec.md)與[既有測試](../../src/macos/spaces.rs#L455)要求放鍵後完成已接受的方向鍵。依新邊界，尚未送出的命令應取消。例如跨螢幕尚在等 60 ms 定位，或按 I 正等動畫穩定就放開，這次可能不切換或不轉移焦點。已送出的動作仍由 macOS 處理。實作時應同步調整相衝突的規格、測試、README 與內建指南。

| 驗收情境 | 必須觀察到的結果 |
|---|---|
| 先放數字、先放左 Option、同一數字連續重選、保持左 Option 改選 | 結束當下舊 ID 失效。新 session 開始前舊 handle、面板、計時器、待處理命令、AX 參照及進行中的工作都歸零。 |
| 定位中放鍵、八步滿載、排隊中的 I、等候 Space 穩定、等待 AX 確認 | 未發送的操作取消。A 不再發送命令，A 的取消不能刪除 B 的動作。B 第一個合法動作可接受。 |
| 延遲回呼、螢幕拔插、睡眠、Secure Input、使用者移動滑鼠、建立失敗、服務退出 | 所有路徑使用同一清理機制，不重播舊操作，不搶回不安全的游標或焦點。 |
| 0、無效編號、I 成功後仍按住、左右 Option 交替 | 保護 L／I，保留必要的按鍵配對。放開左 Option 再按可使用原快捷鍵。 |
| 連續 200 次建立、切換前隱藏及放開，包含快速與延後放鍵 | 每輪透過弱參照、原生資源及工作計數檢查釋放。持續觀察 footprint 趨勢，不將記憶體回到啟動值當作物件釋放證明。 |

## 檢查證據與限制

macOS 27.3、Apple Silicon。掃描版本庫內正式程式、測試、建置和發布腳本、歷史實驗。以下實驗只在獨立暫存程序或副本執行，未切換使用者的桌面。

- 面板實驗使用透明視窗與正式的建立和關閉流程。40 輪單純開關剩 0 個，加入切換前隱藏剩 40 個，僅在該入口使用局部 autorelease pool 後剩 0 個。每次等 1.45 秒再放鍵，五輪的對照結果為 5 與 0。
- 暫停一筆模擬的背景排列讀取，結束 A 後面板已銷毀，但 A 的無效計時器仍存活。恢復查詢後，舊回呼未覆寫 B 的測試排列，計時器隨後才釋放。
- Rust 狀態機實驗包含兩種放鍵順序、A 滿載後立即改選 B、舊取消分支，以及未推進主迴圈時連續 16 次選取並要求 I。刻意控制時序以驗證允許的狀態，未量測真實鍵盤上的發生率。原有 75 項自動測試及三個臨時觀察測試通過。
- 既有 `readRow` 在獨立程序讀取當下主螢幕，首次 19.48 ms，其後 100 次中位數 1.22 ms、P95 1.69 ms、最大 7.59 ms。未測動畫、Sidecar 或喚醒過程，不能據此保證最壞延遲。
- 常駐服務的記憶體觀察來自 S-27d 開發版。CoreGraphics 色彩轉換快取、AppKit 內部資料和配置器保留頁面屬於系統管理範圍。可驗收的是程式不再擁有或沿用舊 session 資源，以及隔離測試中物件確實釋放。無法要求 macOS 將所有共用快取或已提交的外部操作同步撤銷。
