# Tasks

## 1. 消除全屏队列卡片离屏圆角裁剪与对齐队列定位

- [x] 1.1 在 `crates/app/ui/queue_lyrics.slint` 中移除 `QueuePanel` 外层的 `clip: root.stage`，为 `root.stage` 模式下的外层 `VerticalLayout` 增加左右/顶 `1px` 与底部 `10px` 安全内边距，并将列表上方分隔线容器高度对齐 `1phx`（`max(1phx, round(1px / 1phx) * 1phx)`）；使用 `cargo check -p app-ui` 验证 Slint 编译通过。
- [x] 1.2 在 `crates/app/ui/queue_lyrics.slint` 的 `locate()` 中将计算的 `list.content-y` 用 `round(... / 1phx) * 1phx` 对齐整物理像素；使用 `cargo check -p app-ui` 验证编译通过。

## 2. 对齐全屏与窗口壳层圆角容器坐标至物理像素

- [x] 2.1 在 `crates/app/ui/fullscreen.slint` 中将宽屏三栏顶边 `side-y` / `lyrics-y` / 左栏 `y` 以及 `side-x`、`pane-x`、`pane-y` 统一用 `round(... / 1phx) * 1phx` 对齐至整物理像素；使用 `cargo check -p app-ui` 验证编译通过。
- [x] 2.2 在 `crates/app/ui/app.slint` 中将 `top-bar-h`、`nav-w`、`panel-w` 及右栏外层 `right.x` 对齐至 `1phx`，并在 `docs/TASKS.md` 记录本次修复与 Windows 125% / 150% / 175% DPI 实机验证项；使用 `cargo check -p app-ui` 验证编译通过。

## 3. 回归验证与快照检查

- [x] 3.1 运行 `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace --exclude player --exclude app --exclude app-ui`，确认全部检查通过且无警告。
- [x] 3.2 运行 `cargo run --manifest-path tools/ui-snapshot/Cargo.toml -- /tmp` 生成全屏宽屏、窄屏及深/浅主题渲染快照，目检「接下来播放」卡片四角边界、底部渐隐遮罩与列表排版无溢出或压边。

## 4. v0.2.39 根因闭环与实机验证

- [x] 4.1 移除 `crates/app/ui/fullscreen.slint` 外层圆角 `clip: true` 改用内层矩形硬件 scissor 并对齐 `pad-x`/`tools-x`/`tools-y`；在 `nowplaying.slint` 与 `app.slint` 圆角画布首子元素补齐 `(0, 0)` `1phx` 同底色原点锚点。
- [x] 4.2 在 `crates/app/src/ui.rs` 与 `events.rs` 实现预乘 RGBA 队列封面圆角预切 `round_image_corners`（含单测），移除 `queue_lyrics.slint` 每行封面 `clip: true` 并对齐图标居中、分隔条/尾卡行高与整数字号；通过 `gpt-6.2-sol` 审查、CI 全量验证与 Windows 150% DPI `v0.2.39` 实机验收。
