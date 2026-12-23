# Design

## Context

参见 `proposal.md` 了解需求动机与范围，参见 `specs/mini-player/spec.md` 与 `specs/window-frame/spec.md` 了解对外行为契约。经交互原型对比与精修原型确认，小窗模式定型为 **方案 A1（固定宽度 `404px` 的极薄顶壳紧凑悬浮条 + 智能上下双向展开「歌词 / 队列」抽屉）**，主窗口入口定型为 **位置 1（自定义顶壳右侧，右栏开关左侧，全屏播放器下保留）**。

与本变更直接相关的既有代码结构与约束：

- `Cargo.toml`：`slint 1.18`（已启用 `unstable-winit-030`）与 `winit 0.30`，工作区全局强制 `unsafe_code = "deny"`。无界面 crate（`api`、`session`、`lyrics`、`sonos`、`client-core`）必须能在无 libmpv 与无显示环境下 `cargo test`。
- `crates/app/src/window_chrome.rs`：已零 `unsafe` 封装 `winit 0.30` 的无边框拖动（`drag_window()`）、最小化/最大化切换、窗口事件同步（`Focused` / `Resized` / `ScaleFactorChanged` / `ThemeChanged`）以及 Windows 11 DWM 圆角、阴影与边框色同步；同时已通过 `is_minimized` 防护最小化伪尺寸事件。
- `crates/app/src/system.rs` 与 `crates/os/src/tray.rs`：Windows SMTC（`souvlaki`）在启动时绑定主窗口的 `HWND`；Windows 托盘基于 `tray-icon` 派发 `TrayAction`。
- `crates/app/ui/app.slint` 与 `title_bar.slint`：`AppWindow` 采用 `no-frame: true` 一体外壳画布，`TitleBar` 左侧承载品牌与返回，中部承载 `TopSearchBar`，右侧承载 `panel-right` 右栏开关与窗口控制按钮；`AppWindow` 持有完整的正在播放元数据、`np-cover`（`56px`）、`lyrics`、`queue`、`RadioState`、`CastState` 与输出状态属性。
- `crates/core/src/settings.rs` 与 `shortcuts.rs`：`WindowState` 持久化主窗口逻辑宽高、物理坐标与最大化状态；`Shortcuts` 通过 `ACTIONS` 表驱动设置页展示与 `merge_defaults()` 升级兼容。

## Goals / Non-Goals

**Goals:**

- 以零 `unsafe` 与零新增第三方 crate 的方式，通过「单窗口原地变形」落地固定宽度 `404px` 的方案 A1 小窗模式（收起 `404 x 96`，展开抽屉 `404 x 370`），覆盖 032 Dark / Light / 跟随系统、失焦态、无曲目与无歌词边界态。
- 实现安全的显示器工作区检测与智能上下双向展开算法，确保小窗停靠在屏幕底边/任务栏上方时向上展开且顶壳按钮与主卡片坐标不漂移。
- 严格隔离 `Settings.window`（主窗口几何）与 `Settings.mini_window`（小窗锚点坐标、置顶与副行偏好），同时保护 `np-art-side` / `detail-art-side` / `full-cover` 不在小窗期间按小尺寸误重载。
- 补齐顶壳入口（常规 + 全屏）、`Ctrl+M` 可自定义快捷键与 Windows 托盘切换项，并通过 `tools/ui-snapshot` 建立视觉回归。

**Non-Goals:**

- 不支持自由拖拽调整小窗宽度或抽屉高度（固定 `404px` 宽与 `96px / 370px` 两个高度态，避免边缘缩放热区与短条拖动打架）。
- 不新建独立的第二 `slint::Window`（避免状态镜像、第二套 FemtoVG GPU 上下文及 SMTC `HWND` 归属割裂）。
- 不做透明穿透型无边框桌面歌词，也不新增全局系统热键。

## Decisions

### 决策 1：采用单窗口原地变形（`AppWindow.mini-mode`）而非新建第二窗口

在 `AppWindow` 中新增 `in-out property <bool> mini-mode: false`：

- 常规主界面的 `TitleBar`、三栏内容区、`PlayerBar`、右侧栏、`FullScreenPlayer` 与模态弹窗均门控在 `!root.mini-mode` 分支下；小窗组件 `MiniPlayer` 仅在 `root.logged-in && root.mini-mode` 时挂载。
- **理由**：
  1. 完整保留唯一 `HWND`，Windows SMTC（`MediaControls::new(native_handle(window), ...)`）、任务栏按钮、`Alt+Tab` 与单实例激活天然连贯，不会出现隐藏 A 窗口显示 B 窗口的闪烁；
  2. 共享全部现有 Slint 属性、模型（`lyrics`、`queue`、`RadioState`、`CastState`）、`Theme`、`Fonts` 与单一 FemtoVG 上下文，内存增量接近零；
  3. 卸载主界面子树后，Slint 的布局约束引擎不会把主页面的最小宽度泄露到小窗，同时小窗挂机时跳过主界面所有重绘。
- **替代方案**：独立 `MiniWindow` 组件。未采用原因：需要维护一套全量状态镜像，创建额外 GPU 渲染上下文，且与 SMTC / 托盘聚焦 / 关闭退出生命周期耦合更重。

### 决策 2：固定宽度 `404px` 的方案 A1 几何与 Slint 组件拆分（`crates/app/ui/mini_player.slint`）

新建独立组件文件 `crates/app/ui/mini_player.slint` 承载小窗全部 UI，保持 `app.slint` 清晰：

- 常量尺寸（逻辑 px，内部关键坐标对齐 `1phx`）：
  - 固定宽度：`MINI_WIDTH = 404px`
  - 收起高度：`MINI_COLLAPSED_H = 96px`（顶部 `26px` 极薄 `Theme.chrome` 顶壳 + `64px` `Theme.panel` 圆角内嵌卡片 + `6px` 底部/左右外框边距）
  - 抽屉高度：`MINI_DRAWER_H = 268px`，与主区之间留 `6px` `Theme.chrome` 间距，展开总高 `MINI_EXPANDED_H = 370px`
- `AppWindow` 动态窗口属性：
  - `resize-border-width: (root.mini-mode || root.window-maximized || root.disable-client-resize) ? 0px : 4px;`
  - `min-width: root.mini-mode ? 404px : 960px;`
  - `max-width: root.mini-mode ? 404px : 100000px;`（配合 Rust 侧 `winit::Window::set_resizable(!mini)`）
  - `min-height: root.mini-mode ? (root.mini-drawer != 0 ? 370px : 96px) : 600px;`
  - `max-height: root.mini-mode ? (root.mini-drawer != 0 ? 370px : 96px) : 100000px;`
- 向上 vs 向下展开的布局结构：
  - `MiniPlayer` 接收 `in property <int> drawer`（`0` 收起、`1` 歌词、`2` 队列）与 `in property <bool> expand-up`。
  - 当 `drawer != 0 && expand-up` 时，顺序为 `[MiniDrawer (268px)] -> [6px gap] -> [26px TopBar] -> [64px MainCard]`（且顶部外框补 `6px` padding，总高仍严格等于 `370px`，注意 `6 + 268 + 4 + 26 + 64 + 2` 需精确相加等于 `370px`，可在 `mini_player.slint` 中统一为：外层 `padding: 6px`，顶壳在下方展开时 `padding-top: 0px` 对应总高 `26 + 64 + 6 = 96px`，展开时增加 `6 + 268 = 274px`；向上展开时抽屉块高 `268px` 放在顶部 `6px` 内边距内、与下方 `26px` 顶壳直接相邻，总增量同样严格等于 `274px`，从而保证 Rust 侧坐标位移与 Slint 内顶壳位置 1:1 零像素误差！）。
  - 封面复用既有 `np-cover`（已在 `ui.rs` 以 `NP_COVER = 56.0` 解码，适配 `44x44` 显示盒清晰且零额外解码开销），使用矩形硬件裁剪或既有圆角方案避免 FemtoVG 离屏 FBO 模糊。
- 实时单句歌词副行：
  - 在 `AppWindow` 新增 `in property <string> np-lyric-line` 与 `in-out property <bool> mini-lyric-sub: true`。
  - 在 `crates/app/src/ui/events.rs` 中，当 `Event::Lyrics` 或 `Event::LyricsActive` 到达时同步更新 `np-lyric-line`（仅同步歌词且 `active` 命中有效行时取 `line.text`，否则清空），O(1) 且不依赖 Slint 动态数组索引边界；当 `mini-lyric-sub && np-lyric-line != ""` 时副行显示 `词` 徽标与实时单句歌词，否则自动回退为 `艺人 · 专辑`。
- 滚轮调音量 HUD：
  - 在 `64px` 主卡片的底层 `TouchArea` 拦截 `scroll-event(e)`：按 `delta-y` 方向调用 `volume-changed(clamp(root.volume ± 5, 0, 100))`，同时点亮 `vol-hud-visible = true` 并启动 `1100ms` 单次 `Timer`（遵守 `fix-minimized-artwork-blur` 教训：先设 `.running = true` 再 `.restart()`！）在超时后自动隐藏 HUD。
- 抽屉组件复用策略：
  - 在 `mini_player.slint` 中基于 `AppWindow` 既有 `lyrics`、`lyrics-active`、`lyrics-synced`、`lyrics-source`、`lyrics-can-translate`、`lyrics-translation-shown`、`queue`、`queue-current`、`queue-total` 与 `RadioState` 实现紧凑版 `MiniLyricsPane` 和 `MiniQueuePane`（直接复用 `lyrics-seek`、`lyrics-tool("translate")`、`play-queue-item`、`RadioState.toggle-auto-play`、`RadioState.refresh-batch` 回调），不改动 `NowPlayingPanel` 与 `FullScreenPlayer` 的现有大尺寸样式，避免回归风险。

### 决策 3：主窗口 <-> 小窗切换与智能双向展开算法（`crates/app/src/window_chrome.rs`）

在 `window_chrome.rs` 封装纯安全（零 `unsafe`）的 `winit 0.30` 状态机与几何计算辅助函数（几何决策拆为纯 Rust 函数以便无显示环境下单元测试）：

1. **进入小窗（`enter_mini_mode`）**：
   - 仅当 `w.get_logged_in()` 且当前 `!w.get_mini_mode()` 时执行。
   - 先关闭 `ContextMenuState`、清空模态弹窗（`DialogKind::None`）、让搜索框失焦，调用 `ui.record_window(w)` 锁定进入前的主窗口 `WindowState`。
   - 若 `win.is_maximized()` 为真，先调用 `win.set_maximized(false)`。
   - 设置 `w.set_mini_drawer(0)`、`w.set_mini_expand_up(false)`、`w.set_mini_mode(true)`，并向 winit 应用固定尺寸约束（`set_resizable(false)`、`set_min_inner_size`、`set_max_inner_size`、`request_inner_size(404, 96)`，同步调用 `w.window().set_size`）。
   - 计算初始停靠坐标：优先取 `MiniWindowState.x / y` 并按 `keep_on_screen` 规则校验是否在任意当前显示器可见区域内；若无有效保存坐标，则默认停靠于当前显示器右下角（`monitor_right - mini_w - margin_x`，`monitor_bottom - taskbar_margin - mini_h - margin_y`，其中 `taskbar_margin` 取 `56 * scale` 保守避开 Windows 任务栏）。
   - 调用 `win.set_window_level(if pinned { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal })` 与 `apply_platform_chrome`（Windows 11 保持圆角、阴影与当前主题边框色）。
2. **展开 / 收起抽屉（`set_mini_drawer`）**：
   - 记物理增量 `delta_h_px = (274.0 * scale).round() as i32`。
   - 从收起态（`0`）打开（`1 | 2`）：
     - 读取当前 `outer_position()`（此时即收起态锚点 `(anchor_x, anchor_y)`）及 `current_monitor()`；
     - 估算显示器底部安全工作区边界 `work_bottom = monitor_y + monitor_h - (56.0 * scale).round()`；
     - 计算 `space_below = work_bottom - (anchor_y + (96.0 * scale).round())`；
     - 若 `space_below >= delta_h_px + (8.0 * scale).round()`：`expand_up = false`，窗口位置不变，目标高度调整为 `370px`；
     - 否则：`expand_up = true`，将 `new_y = (anchor_y - delta_h_px).max(monitor_y)`，先更新 `w.set_mini_expand_up(true)`、`w.set_mini_drawer(tab)`、将尺寸设为 `(404, 370)` 并 `set_outer_position(anchor_x, new_y)`，使 `26px` 顶壳与 `64px` 播控卡片在屏幕上的绝对纵坐标保持不动。
   - 抽屉已打开时在歌词与队列间切换（`1 <-> 2`）：只改 `w.set_mini_drawer(tab)`，不改窗口尺寸与位置。
   - 从展开态（`1 | 2`）收起（`0`）：
     - 若此前 `expand_up == true`，记恢复纵坐标 `restored_y = cur_y + delta_h_px`；
     - 先更新 `w.set_mini_drawer(0)`、`w.set_mini_expand_up(false)`，将尺寸恢复为 `(404, 96)`，若向上展开过则同步 `set_outer_position(cur_x, restored_y)`。
3. **退出小窗（`exit_mini_mode`）**：
   - 先把当前小窗的收起态锚点坐标写入 `MiniWindowState`（若当前处于向上展开态，保存 `cur_y + delta_h_px` 作为收起态锚点）并发送 `Command::SetMiniWindow` 持久化。
   - 立即恢复 `win.set_window_level(WindowLevel::Normal)`。
   - 设置 `w.set_mini_drawer(0)`、`w.set_mini_expand_up(false)`、`w.set_mini_mode(false)`。
   - 恢复 winit 约束：`set_min_inner_size(960, 600)`、`set_max_inner_size(None)`、`set_resizable(true)`，应用保存的主窗口 `WindowState`（`width, height, x, y`），若保存前为最大化则重新 `set_maximized(true)`，并调用 `sync(w)` 刷新 DWM 边框/圆角及 `np-art-changed` / `detail-art-changed` 确保主窗口封面处于正确分辨率。

### 决策 4：主窗口顶壳入口（位置 1）、快捷键与托盘联动

- **`crates/app/ui/title_bar.slint`**：
  - 在 `right-group` 中新增 `show-mini-btn: root.logged-in;`（常规已登录与全屏播放器态均显示，未登录/启动恢复态隐藏；`modal-open` 时禁用）。
  - 按钮位于 `panel-right` 左侧（全屏态隐藏 `panel-right` 但保留 `mini-btn` 及右侧 `1px` 竖线分隔符）。
  - 更新 `right-w` 宽度公式以精确计入 `mini-btn` 宽度与间距，保证 `960px` 窄窗口下 `TopSearchBar` 自动弹性收缩且无重叠。
- **`crates/core/src/settings.rs`**：
  - 新增 `MiniWindowState` 并挂在 `Settings.mini_window`（`#[serde(default, rename_all = "camelCase")]`）：
    ```rust
    pub struct MiniWindowState {
        pub x: Option<i32>,
        pub y: Option<i32>,
        pub always_on_top: bool,   // default: true
        pub show_lyric_sub: bool,  // default: true
    }
    ```
  - 沿用 `WindowState::sanitize` 的坐标合法性校验（`(-20_000..=40_000)`，成对存在否则置空），老版本 `settings.json` 无此字段时自动安全回落默认值。
  - 新增 `Command::SetMiniWindow(MiniWindowState)` 供 `controller.rs` 复用 `SETTINGS_SAVE_DELAY` 防抖落盘。
- **`crates/core/src/shortcuts.rs` & `crates/app/src/ui/shortcuts.rs`**：
  - 在 `ACTIONS` 追加 `("miniMode", "切换小窗模式", "Ctrl+M")`，老配置经 `merge_defaults()` 自动补齐且不覆盖用户已有冲突绑定。
  - 在 `capture_global_shortcut` 中为带修饰键的 `miniMode`（如 `Ctrl+M`）放行前置拦截（与 `search` 同理），确保在焦点位于搜索框或普通页面时都能一键切小窗；小窗模式下若用户按 `Esc` 且 `mini-drawer != 0`，优先收起抽屉。
- **`crates/os/src/tray.rs` & `crates/app/src/system.rs`**：
  - `TrayAction` 新增 `ToggleMiniMode`；`Tray` 保留菜单项引用并提供 `set_mini_mode(bool)` 更新菜单文案（「进入小窗模式」/「切换回主窗口」）。
  - 托盘点击「打开主窗口」时若当前在小窗模式则先退出小窗再聚焦显示；左键点击托盘图标时恢复当前窗口状态（若处于小窗则保持小窗并重同步置顶与 DWM 样式）。
- **几何记忆与封面防抖保护（`crates/app/src/ui.rs` & `ui/wire.rs`）**：
  - `Ui::record_window` 在 `w.get_mini_mode()` 为真时绝不写入 `self.window_state`，而是仅记录 `self.mini_window` 的收起态锚点坐标（并在 `main.rs` 退出时同时提交 `SetWindow` 与 `SetMiniWindow`）。
  - `np-art-changed`、`detail-art-changed`、`full-changed` 与 `CardGridModel::set_layout` 在 `w.get_mini_mode()` 为真时跳过重载，防止小窗期间的布局切换触发主界面的无效封面重解码。

## Risks / Trade-offs

- **[风险] 从最大化主窗口切换小窗时，Windows 上 `set_maximized(false)` 与紧随的 `request_inner_size` / `set_outer_position` 可能被异步 `WM_SIZE` 竞争覆盖** -> 缓解措施：在 `enter_mini_mode` 中当原窗口处于最大化时，先调用 `set_maximized(false)` 并通过 `slint::invoke_from_event_loop` 在下一事件循环拍（或确认非最大化后）再应用小窗固定尺寸与停靠位置，并列为 **[Win]** 必验项。
- **[风险] 跨平台无法零 `unsafe` 读取精确任务栏高度，向上/向下展开阈值在非常规任务栏高度或顶部任务栏时可能存在数十像素偏差** -> 缓解措施：底部采用保守预留（`56 * scale` 逻辑像素，略大于 Windows 11 默认 `48px` 任务栏），向上展开结果再按当前显示器顶边 `monitor.position().y` 钳制，确保任何分辨率与 DPI 下抽屉都不会被任务栏或屏幕顶边裁切。
- **[风险] Slint `Window` 动态修改 `min-width` / `max-width` 在 `winit` 下可能延迟一帧生效导致瞬时旧尺寸** -> 缓解措施：Rust 侧在更新 Slint `mini-mode` 属性的同一事件拍中同步直接调用 `winit` 的 `set_min_inner_size` / `set_max_inner_size` / `set_resizable` / `request_inner_size`，并配合 `if !root.mini-mode:` 卸载主树消除隐式最小尺寸约束。
- **[风险] Wayland 下操作系统协议不允许客户端主动调用 `set_outer_position`（向上展开无法程序化上移窗口坐标）** -> 缓解措施：主力平台为 Windows，X11 同样支持 `set_outer_position`；Wayland 下 `set_outer_position` 为安全无操作，窗口仍能正常展开与收起抽屉不崩溃（按平台能力优雅降级）。
- **[风险] `tools/ui-snapshot` 使用 `MinimalSoftwareWindow`，不运行 winit 事件循环** -> 缓解措施：小窗全部外观状态均由 `AppWindow` 属性（`mini-mode`、`mini-pinned`、`mini-drawer`、`mini-expand-up`、`mini-lyric-sub`、`np-lyric-line`）驱动，`ui-snapshot` 可直接设置属性并以 `404 x 96` / `404 x 370` 物理窗口尺寸渲染高保真回归截图。
