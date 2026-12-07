# Design

## Context

详见 [proposal.md](./proposal.md) 的根因分析。当前桌面端基于 Slint 1.18.1（`i-slint-backend-winit 1.18.1` + `winit 0.30.13` + FemtoVG），启用 `no-frame: true` 无边框窗口，封面采用「按显示盒物理像素 1:1 解码」策略（`CardGridModel::set_layout`、`Ui::load_now_large`、`Ui::full_changed`）。

两个底层事实决定了本次方案形态：
1. `winit 0.30.13` 在 Windows 上处理无边框窗口 `WM_NCCALCSIZE` 时未判断 `IsIconic(hwnd)`，最小化会发出非零的 `WindowEvent::Resized(160x28)`，绕过 `i-slint-backend-winit` 仅针对 `0x0` 的过滤。
2. `i-slint-core 1.18.1` 的 `Timer::restart()` 只对曾经 `start()` 过的定时器生效，对初始 `running: false` 的 Slint `Timer` 是纯空操作。

## Goals / Non-Goals

**Goals:**
- 在不引入 `unsafe`、不修改第三方依赖的前提下，彻底消除 Windows 无边框窗口最小化导致的虚假布局塌缩与封面重解码闪烁。
- 保证最小化期间触发切歌、状态轮询（`scale_timer`）与窗口几何记录（`record_window`）都不会读取或写入错误尺寸/坐标。
- 修复全仓库所有初始 `running: false` 却仅调用 `.restart()` 的 Slint `Timer`，让封面尺寸变化重载、顶栏双击最大化以及各页面防抖定时器按设计生效。

**Non-Goals:**
- 不改动 `winit` 或 `slint` 上游 crate，不引入 Win32 `unsafe` 子类化钩子拦截 `WM_NCCALCSIZE`。
- 不改动 `crates/core/src/images.rs` 的下载、缓存和缩放算法。
- 不拦截最小化态的 `RedrawRequested`（优先保证还原首帧渲染稳定，避免引入跨驱动/平台黑屏风险）。

## Decisions

### 1. 在 `window_chrome.rs` 的 `on_winit_window_event` 拦截最小化态 `Resized` 与 `ScaleFactorChanged`

- **做法**：在 `crates/app/src/window_chrome.rs` 的 `on_winit_window_event` 回调中，仅在 `#[cfg(windows)]` 下对 `WindowEvent::Resized(_)` 和 `WindowEvent::ScaleFactorChanged { .. }` 先查询原生最小化状态 `win.is_minimized().unwrap_or(false)`（Windows 上对应实时 Win32 `IsIconic(hwnd)`）。若为 `true`，直接返回 `EventResult::PreventDefault`，阻止假尺寸和最小化离屏坐标引发的 DPI 抖动进入 Slint；Linux（X11/Wayland）与 macOS 不受该拦截影响，保留 X11 最小化期间 WM 真实改尺寸与 Wayland 的 Slint 最小化状态回退。
- **为什么选这个方案而非过滤 `160x28` 魔数或只在 `cards.rs` 兜底**：
  - 魔数尺寸随 Windows 版本与缩放率变化（`160x28` / `160x31` 等），不如 `IsIconic` 准确；
  - 若只在封面层兜底，最小化时 `AppWindow.width/height`、`Shell.tier`、`panel-shown` 仍会塌缩，导致右侧栏被卸载重挂、列表虚拟化错乱。在 `on_winit_window_event` 入口阻断最干净。
- **还原时的恢复保证**：窗口从任务栏或托盘还原时，Win32 先清除 `WS_MINIMIZE` 再发 `WM_SIZE`（`SIZE_RESTORED` / `SIZE_MAXIMIZED`），此时 `win.is_minimized()` 为 `Some(false)`，事件正常 `Propagate`，Slint 执行 `resize_event` + `window_state_event()`，同时 `window_chrome` 同步最大化状态与 DWM 边框；并在还原 `Resized` 时通过 `win.current_monitor().map(|m| m.scale_factor())` 实时核对目标显示器 DPI（不回放 `winit` 缓存在最小化期间的旧 `win.scale_factor()`），若最小化期间显示器 DPI 真实变更则先向 Slint 补发 `ScaleFactorChanged`。

### 2. 暴露 `window_chrome::is_minimized` 弥补 `PreventDefault` 绕过 `window_state_event()` 的副作用

- **问题**：返回 `EventResult::PreventDefault` 后，`i-slint-backend-winit` 不会执行该次 `Resized` 分支里的 `self.window_state_event()`，因此通过任务栏或系统快捷键最小化时，`slint::Window::is_minimized()` 可能仍滞留为 `false`。
- **做法**：在 `window_chrome.rs` 新增 `pub fn is_minimized(window: &AppWindow) -> bool`：
  - 通过 `window.window().with_winit_window(|win| win.is_minimized())` 读取原生实时最小化状态；
  - 若获取不到（例如返回 `None` 或平台不支持），回退到 `window.window().is_minimized()`。
- **调用方加固**：
  - `crates/app/src/ui.rs` `Ui::record_window`：将 `win.is_minimized()` 替换为 `crate::window_chrome::is_minimized(w)`，防止最小化期间把 `(-32000, -32000)` 写入 `window_state`。
  - `crates/app/src/ui/events.rs` `Ui::check_scale`：若 `!w.window().is_visible() || crate::window_chrome::is_minimized(w)` 直接 `return`，避免最小化或隐藏到托盘期间触发无意义的 DPI 封面重载。

### 3. `CardGridModel::set_layout` 增加非正逻辑尺寸防线（防御纵深）

- **做法**：在 `crates/app/src/cards.rs` 的 `CardGridModel::set_layout` 中，当 `logical.0 <= 0.0 || logical.1 <= 0.0`（或 `!logical.0.is_finite() || !logical.1.is_finite()`）时直接返回，不再将其钳位到 `16.0 x 16.0` 并启动重解码。
- **原因**：组件尚未完成首次布局或极端折叠态时 `card-size` 可能短暂为 `0` 或负值，直接跳过可避免任何场景下把封面洗成 `16x16` 糊图；且纯逻辑可直接在无显示环境中写单元测试覆盖。

### 4. 统一修复全仓库 Slint `Timer.restart()` 空操作模式

- **做法**：将所有初始 `running: false` 的 Slint `Timer` 的 `.restart()` 调用统一改为两行：
  ```slint
  <timer>.running = true;
  <timer>.restart();
  ```
- **状态机验证**（对照 `i-slint-compiler 1.18.1` `generator/rust.rs:1810-1834` 与 `i-slint-core 1.18.1` `timers.rs:166-176`）：
  1. **首次触发**（`running == false`，底层 `id == None`）：`running = true` 经 `ChangeTracker` 触发 `update_timers()` 调用底层 `Timer::start(Repeated, interval, ...)` 分配 slot 并开始计时；同行 `.restart()` 在 slot 分配前为空操作，无副作用。
  2. **防抖期间再次触发**（`running == true`，`id == Some(slot)`）：`running = true` 不变，`.restart()` 调用 `deactivate_timer` + `activate_timer` 重置倒计时。
  3. **触发结束停止后再次触发**（`running == false`，`id == Some(slot)`）：`running = true` 恢复属性，`.restart()` 立即重新激活 slot 设定新截止时间，随后 `update_timers()` 见底层已运行且间隔一致不再重复启动。
  4. **回调触发时**：各 `Timer` 的 `triggered` 回调均已设置 `self.running = false`（`library.slint` 的 `debounce` 通过 `root.commit(...)` 第一行设置 `debounce.running = false`），从而触发 `update_timers()` 调用 `Timer::stop()` 结束单次防抖。
- **覆盖清单（6 个文件、10 个 Timer、13 处调用）**：
  1. `crates/app/ui/app.slint`：`art-timer`（`changed np-art-side`）、`top-search-debounce`（`search-edited`）
  2. `crates/app/ui/fullscreen.slint`：`resize-timer`（`changed side`）
  3. `crates/app/ui/home.slint`：`hero-timer`（`changed hero-art`）
  4. `crates/app/ui/title_bar.slint`：`dbl-timer`（左键点击抬起）
  5. `crates/app/ui/library.slint`：`ListToolbar` 的 `debounce`（`search`、`year-from`、`year-to` 3 处 `edited`）
  6. `crates/app/ui/m032_pages.slint`：`WorksPage` `debounce`、`SeriesPage` `debounce`、`LyricsSearchDialog` `debounce`（`name`、`artist` 2 处 `edited`）
  7. `crates/app/ui/settings.slint`：`hosts-debounce`（`hosts-edit` `edited`）

## Risks / Trade-offs

- [部分平台 `winit::Window::is_minimized()` 返回 `None`（如 Wayland）] -> `unwrap_or(false)` 不会误拦截正常 `Resized`；`window_chrome::is_minimized` 在返回 `None` 时回退到 `window.window().is_minimized()`，跨平台安全降级。
- [最小化期间显示器 DPI 实际被用户在系统设置中修改，而 `ScaleFactorChanged` 被拦截] -> 还原窗口后 1 秒内 `scale_timer` 调用 `check_scale` 会检测到 `w.window().scale_factor()` 变化（或还原时系统重新派发有效缩放/尺寸），仍可自动重载；若还原后未收到新的 `ScaleFactorChanged`，可通过 `window_chrome` 在还原时的 `Resized` 回调里让 `scale_factor` 正常生效（必要时实机验证确认）。
- [8 组原本“静默失效”的输入防抖与顶栏双击恢复生效，可能暴露隐藏的交互细节] -> 逐一核对过每处 `triggered` 回调：均有 `running = false` 止停逻辑，且 `top-search-debounce`、`ListToolbar.debounce`、`WorksPage/SeriesPage/LyricsSearchDialog.debounce`、`hosts-debounce` 均已有取消逻辑（回车/失焦/切页时置 `running = false`）；实机验证时一并回归确认。
