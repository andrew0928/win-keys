# badge-lifetime Specification

## Purpose
依 Andrew 要求不跨按鍵操作保留 NSPanel，量測建立與關閉的成本。

## Requirements

### Requirement: 每次選擇獨立持有面板
服務 MUST 在按住左 Option 加有效數字期間共用單一面板，放鍵或取消即關閉並解除持有。
#### Scenario: 同一台再次選取
- **WHEN** 放開後再次選取同一台螢幕
- **THEN** 建立新的提示面板，舊查詢不得影響新面板。
#### Scenario: 同一次操作
- **WHEN** 持續按住並連按方向鍵或更新空間列
- **THEN** 保持同一面板，直到放開任一鍵、取消選取或顯示器配置改變。

#### Scenario: I 完成焦點轉移
- **WHEN** I 的請求確認目標視窗已取得焦點
- **THEN** 立即關閉面板及結束選取，即使組合鍵仍按住；失敗且選取仍有效時保持面板並允許重試。下一次有效選取使用新面板。L/I 路由保護不延長面板生命週期。
