# Tasks

## 1. 核心设置、快捷键与系统托盘能力

- [x] 1.1 在 `crates/core/src/settings.rs` 新增 `MiniWindowState`（`x`、`y`、`always_on_top` 默认 `true`、`show_lyric_sub` 默认 `true`）及 `sanitize()` 校验并挂载到 `Settings.mini_window`，在 `crates/core/src/controller.rs` 新增 `Command::SetMiniWindow(MiniWindowState)` 持久化路径，同时补齐 `settings.rs` 序列化/旧配置兼容/非法坐标回退单元测试，通过 `cargo test -p client-core` 验证。
- [x] 1.2 在 `crates/core/src/shortcuts.rs` 的 `ACTIONS` 追加 `("miniMode", "切换小窗模式", "Ctrl+M")`，补充验证 `merge_defaults()` 升级兼容与冲突保护的单元测试，通过 `cargo test -p client-core` 验证。
- [x] 1.3 在 `crates/os/src/tray.rs` 新增 `TrayAction::ToggleMiniMode`、托盘菜单项（「进入小窗模式 / 切换回主窗口」）与 `Tray::set_mini_mode(bool)` 文案同步方法，通过 `cargo check -p os`（及已安装目标时的 `cargo check -p os --target x86_64-pc-windows-msvc`）验证。

## 2. Slint 图标、主顶壳入口与方案 A1 小窗组件

- [x] 2.1 在 `crates/app/ui/controls.slint` 的 `IconKind` 新增 `pin`、`mini-player` 与 `restore-main` 矢量图标，并在 `crates/app/ui/title_bar.slint` 右侧（`panel-right` 左侧）接入小窗模式切换按钮（已登录常规态与全屏播放器态均显示、未登录/恢复态隐藏、弹窗态禁用），同步更新 `right-w` 与窄窗口搜索框弹性布局计算，通过 `cargo check -p app-ui` 验证。
- [x] 2.2 新增 `crates/app/ui/mini_player.slint` 实现固定宽度 `404px` 的方案 A1 小窗组件：包含 `26px` 极薄 `Theme.chrome` 顶壳（可拖拽热区、应用图标、`ASIO`/`独占`/`Sonos`/格式紧凑状态、置顶/歌词/队列/回主窗/关闭按钮）、`64px` 圆角内嵌播控卡片（`44px` 封面点击回主窗、标题与收藏红心、可点击切换的「实时单句歌词 / 艺人 · 专辑」副行、精简三键播控、滚轮调音量及 1 秒自动淡出音量 HUD、贴底悬停增粗进度条与时间预览）以及 `268px` 双向展开「歌词 / 队列」圆角抽屉（支持 `expand-up` 将抽屉置于顶壳上方、双语/原文切换、手动滚离后显示「回到当前歌词」、双分区队列与相似续播联动及空态回退），通过 `cargo check -p app-ui` 验证。
- [x] 2.3 在 `crates/app/ui/app.slint` 接入 `mini-mode`、`mini-pinned`、`mini-drawer`、`mini-expand-up`、`mini-lyric-sub`、`np-lyric-line` 属性及回调：通过 `if !root.mini-mode:` 与 `if root.logged-in && root.mini-mode:` 互斥挂载主界面与 `MiniPlayer`，动态绑定 `min-width`/`max-width`/`min-height`/`max-height` 与 `resize-border-width`，并处理小窗内 `Esc` 优先收起已打开抽屉，通过 `cargo check -p app-ui` 验证。

## 3. Rust 窗口状态机、几何隔离与事件接线

- [x] 3.1 在 `crates/app/src/window_chrome.rs` 实现零 `unsafe` 的小窗控制与纯函数几何决策：封装 `enter_mini_mode`、`exit_mini_mode`、`set_mini_drawer`、`set_mini_always_on_top`、默认右下角停靠及显示器越界纠偏、贴底向上展开坐标换算与收起态锚点坐标提取，并为双向展开判定与越界纠偏补齐单元测试，通过 `cargo test -p app` 与 `cargo check -p app` 验证。
- [x] 3.2 更新 `crates/app/src/ui.rs`、`crates/app/src/ui/wire.rs`、`crates/app/src/ui/events.rs`、`crates/app/src/ui/shortcuts.rs`、`crates/app/src/system.rs` 与 `crates/app/src/main.rs`：接线顶壳小窗按钮、小窗全部回调、`np-lyric-line` 实时同步、`Ctrl+M` 前置拦截与小窗快捷键、Windows 托盘切换与「打开主窗口」还原、登出自动退出小窗、退出保存双几何状态，并在 `mini-mode` 期间严格阻止 `record_window` 覆写主窗口 `WindowState` 及阻止 `np-art-changed`/`detail-art-changed`/`full-changed` 误重载，通过 `cargo test -p app` 验证。

## 4. 视觉快照回归与全工作区集成验收

- [x] 4.1 扩展 `tools/ui-snapshot` 适配 `AppWindow` 新属性，补充渲染 A1 小窗收起态（暗/亮）、向下歌词抽屉态、向上队列抽屉态、无曲目/纯音乐空态以及含顶壳位置 1 小窗入口的常规与全屏快照，执行 `cargo run --manifest-path tools/ui-snapshot/Cargo.toml -- /tmp` 并核对输出 PNG 无裁剪或错位。
- [x] 4.2 更新 `docs/FEATURES.md` 与 `docs/TASKS.md`（补充小窗模式条目及 **[Win]** 实机验证清单），并运行全工作区质量检查确认全部通过：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --exclude player --exclude app --exclude app-ui`。

## 后续跟进

- 在 Windows 11 实机（100% / 150% DPI、深色 / 浅色 / 跟随系统主题）完成 `docs/TASKS.md` 汇总的 **[Win]** 验收项：常规与最大化主窗口切入/切出还原、顶壳拖动与固定宽度无误触缩放、置顶层级生效、贴近任务栏向上展开按钮不位移、滚轮调音量 HUD、关闭到托盘与重启回主窗口、小窗下登出自动还原登录窗。
- 实机验证通过后运行 `/openspec-verify-change` 与 `/openspec-archive-change` 归档 `mini-player`。
