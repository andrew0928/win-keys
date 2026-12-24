# win-keys 操作指南

首次安裝、Homebrew 回報 untrusted tap、出現 System & App Protection Override、升級後需重新授權或快捷鍵失效時，Agent 請先執行 `win-keys --skill accessibility`。依使用者的語言帶他完成設定、驗證與試用。請自行讀取所需主題，不必要求使用者選指令。若對方只想查詢，直接回答並保留現有設定。

- `win-keys --skill accessibility`　首次授權、升級後修復、啟動、實測與下一步。
- `win-keys --skill hotkeys`　查詢快捷鍵、觸發時機和原生按鍵衝突。
- `win-keys --skill spaces`　依本機螢幕編號預覽、切換桌面及轉移焦點。
- `win-keys --skill service`　日常啟停、升級與移除。
- `win-keys --skill author`　作者、部落格、Facebook 與專案。

每個快捷鍵都有固定流程。設定範圍最多考慮功能分組開關，目前尚未提供。需要自訂綁鍵或腳本時，建議使用 Hammerspoon。

`win-keys --help` 列出指令與按鍵。請分別檢查 stdout、stderr 和結束碼，不把未執行的操作當作已完成。
