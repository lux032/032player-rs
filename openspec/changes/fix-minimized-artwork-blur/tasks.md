# Tasks

## 1. 窗口最小化伪尺寸拦截与状态保护

- [ ] 1.1 在 `crates/app/src/window_chrome.rs` 的 `on_winit_window_event` 中拦截原生最小化态（`win.is_minimized() == Some(true)`）的 `WindowEvent::Resized` 与 `WindowEvent::ScaleFactorChanged`（返回 `EventResult::PreventDefault`），并新增 `pub fn is_minimized(window: &AppWindow) -> bool` 实时读取原生最小化态（回退到 `window.window().is_minimized()`）；通过 `cargo check -p app` 验证无编译警告。
- [ ] 1.2 在 `crates/app/src/ui.rs` 的 `Ui::record_window` 与 `crates/app/src/ui/events.rs` 的 `Ui::check_scale` 中改用 `window_chrome::is_minimized(w)` 判断最小化状态，最小化或不可见时跳过几何记录与 DPI 封面重载；通过 `cargo clippy --workspace --all-targets -- -D warnings` 验证。
- [ ] 1.3 在 `crates/app/src/cards.rs` 的 `CardGridModel::set_layout` 中忽略非正或非有限的逻辑尺寸（`logical.0 <= 0.0 || logical.1 <= 0.0`），避免异常塌缩尺寸将封面钳位成 `16x16` 重解码；在 `crates/app/src/cards.rs` 补充对应行为测试或校验 `cargo check -p app --tests` 与无界面测试通过。

## 2. 全仓库 Slint Timer.restart() 修复

- [x] 2.1 修复封面重载相关的 3 个 Slint `Timer`（在 `.restart()` 前设置 `.running = true`）：`crates/app/ui/app.slint` 的 `art-timer`、`crates/app/ui/fullscreen.slint` 的 `resize-timer`、`crates/app/ui/home.slint` 的 `hero-timer`；通过 `cargo check -p app-ui` 验证 Slint 编译通过。
- [x] 2.2 修复顶栏双击与各页面搜索/输入防抖的 7 个 Slint `Timer`（共 10 处 `.restart()` 调用，均改为先置 `.running = true` 再 `.restart()`）：`crates/app/ui/title_bar.slint` 的 `dbl-timer`、`crates/app/ui/app.slint` 的 `top-search-debounce`、`crates/app/ui/library.slint` 的 `ListToolbar.debounce`（3 处）、`crates/app/ui/m032_pages.slint` 的 `WorksPage.debounce` / `SeriesPage.debounce` / `LyricsSearchDialog.debounce`（共 4 处）、`crates/app/ui/settings.slint` 的 `hosts-debounce`；通过全局搜索确认仓库内不再存在初始 `running: false` 却裸调 `.restart()` 的 Slint `Timer`，并验证 `cargo check -p app-ui` 通过。

## 3. 集成检查与验证

- [ ] 3.1 运行仓库全套无显示静态与单元测试检查：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --exclude player --exclude app --exclude app-ui`，以及 `cargo run --manifest-path tools/ui-snapshot/Cargo.toml -- /tmp` 确认界面快照渲染正常无回归。
- [ ] 3.2 **[Win]** 在 Windows 环境下实机验证并在 `docs/TASKS.md` 记录结果：
  - 专辑页最小化等待超过 1 秒再还原，首帧所有专辑封面直接清晰，无“先模糊再变清晰”的闪烁；
  - 最小化期间触发切歌（自动切歌或托盘/媒体键切歌），还原窗口后右侧「正在播放」栏大封面清晰，不再永久模糊；
  - 正常拖动窗口尺寸、跨断点缩放或拖动右栏宽度后，右侧大封面、全屏大封面与主页聚焦卡封面在 200ms 后按新尺寸清晰刷新；
  - 双击顶栏空白区可正常切换最大化/还原，顶栏与列表搜索输入停止后自动防抖触发搜索；
  - 最小化后通过托盘退出再重启，窗口恢复至最小化前的正常位置与尺寸，不落到屏幕外。

## Workflow follow-up

- 在所有检查与实机验证完成后，运行 `/openspec-archive-change` 归档 `fix-minimized-artwork-blur` 并同步 `window-frame` 规范。
