# Proposal

## Why

在 Windows 上启用无边框窗口（`no-frame: true`）后，窗口最小化会出现两个直接影响观感与功能的缺陷：
1. 每次最小化再恢复窗口时，全部专辑封面（以及其他网格/详情封面）都会先明显模糊一下，约 200ms 后才重新变清晰。
2. 在最小化状态下触发切歌（如曲目播完自动切歌、托盘或系统媒体键切歌），恢复窗口后右侧「正在播放」栏的大封面会一直停留在低分辨率模糊状态，直到再次切歌或变更 DPI 才恢复。

经排查，这两个现象由两个叠加的根因引起：
- **Windows 最小化伪尺寸事件**：`winit 0.30.13` 处理无边框窗口的 `WM_NCCALCSIZE` 时未检查 `IsIconic`，最小化后系统将外框收缩为历史最小化矩形（约 `160x28` 物理像素）并作为非零客户区发出 `WindowEvent::Resized(160x28)`；`i-slint-backend-winit 1.18.1` 的 `resize_event` 只过滤 `width == 0 || height == 0`，放行了该假尺寸，导致整个 `AppWindow` 在最小化期间塌缩，专辑网格封面被按 `16x16` 逻辑像素重解码、右侧大封面尺寸 `np-art-side` 跌到 `120px`。
- **Slint `Timer.restart()` 对未启动定时器是空操作**：`i-slint-core 1.18.1` 的 `Timer::restart()` 在定时器从未通过 `running = true` / `start()` 启动过时直接 no-op。`app.slint` 的 `art-timer` 初始为 `running: false` 且仅调用 `.restart()`，导致恢复窗口（以及手动缩放窗口或拖动右栏宽度）后 `np-art-changed()` 永远不会触发，最小化切歌时按 `120px` 解码的封面永久保留。经全仓库排查，共有 6 个 `.slint` 文件中的 10 个 `Timer`（13 处 `.restart()` 调用）存在完全相同的缺陷。

## What Changes

- **拦截最小化态的伪窗口尺寸与缩放事件**：在 `window_chrome.rs` 的 `on_winit_window_event` 过滤器中，当原生窗口处于最小化态（`winit::window::Window::is_minimized() == Some(true)`）时，拦截 `WindowEvent::Resized` 与 `WindowEvent::ScaleFactorChanged`（返回 `EventResult::PreventDefault`），防止 Slint 收到 `160x28` 假尺寸或离屏坐标引发的误报 DPI 变化。
- **补齐实时最小化态判断**：由于拦截 `Resized` 会绕过 Slint 内部 `window_state_event()` 对 `slint::Window::is_minimized()` 的延迟同步，在 `ui.rs` 的 `record_window` 和 `ui/events.rs` 的 `check_scale` 中同时以 `winit` 的实时 `is_minimized()` 为准，避免最小化期间把 `(-32000, -32000)` 写入窗口位置或触发无意义的封面重解码；并在 `cards.rs` 的 `set_layout` 增加非正逻辑尺寸保护。
- **修复全仓库所有 Slint `Timer.restart()` 空操作问题**：将 6 个 `.slint` 文件中 10 个初始 `running: false` 的 `Timer` 的 13 处 `.restart()` 调用统一改为先启动再重置（`timer.running = true; timer.restart();`），恢复封面防抖重载、顶栏双击最大化以及搜索/输入防抖行为。

## Capabilities

### New Capabilities
- 无（本变更为现有窗口外壳与 UI 定时器的缺陷修复，不引入新功能能力）。

### Modified Capabilities
- `window-frame`：补充无边框窗口在最小化与还原过程中保持布局尺寸、窗口几何记忆与封面清晰度稳定的行为要求，避免最小化触发伪小尺寸布局塌缩。

## Impact

- 受影响 Rust 代码：
  - `crates/app/src/window_chrome.rs`
  - `crates/app/src/ui.rs`
  - `crates/app/src/ui/events.rs`
  - `crates/app/src/cards.rs`（防御性校验与单元测试）
- 受影响 Slint 界面文件：
  - `crates/app/ui/app.slint`（`art-timer`、`top-search-debounce`）
  - `crates/app/ui/fullscreen.slint`（`resize-timer`）
  - `crates/app/ui/home.slint`（`hero-timer`）
  - `crates/app/ui/title_bar.slint`（`dbl-timer`）
  - `crates/app/ui/library.slint`（`ListToolbar` `debounce`）
  - `crates/app/ui/m032_pages.slint`（`WorksPage`、`SeriesPage`、`LyricsSearchDialog` `debounce`）
  - `crates/app/ui/settings.slint`（`hosts-debounce`）
- 不涉及 `api` / `core` / `player` / 服务端协议或第三方依赖升级；不引入任何 `unsafe` 代码。
