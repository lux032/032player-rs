# Proposal

## Why

在 Windows 非整数 DPI 缩放（特别是 125% / 175%，或非对齐窗口宽度的 150%）下，全屏播放器右侧「接下来播放」卡片内的全部标题、图标、曲目文字与封面整体发虚。原因是 `QueuePanel` 在 `stage` 模式下同时启用了 `border-radius: 14px` 与 `clip: true`，触发 Slint 1.18 FemtoVG 渲染器 `visit_clip` 的离屏 FBO 路径（默认 `GL_LINEAR` 双线性采样，且回贴画布时未做 `align_canvas_during` 像素对齐），而其定位 `side-y: 74px`（及窄屏 `pane-y: 94px`、未对齐的 `side-x`）落在 `0.5phx` 半像素位置，导致整张卡片发生 50%/50% 垂直/水平模糊。

## What Changes

- 移除全屏 `QueuePanel` 外层不必要的圆角 `clip: true`，改由内部列表容器已有的矩形硬件裁剪（无圆角、不建离屏 FBO）配合安全内边距与底部渐隐遮罩保证圆角边缘整洁，彻底消除整张卡片的离屏纹理重采样模糊。
- 在 `fullscreen.slint` 中将 `side-x`、`side-y`、`pane-x`、`pane-y` 对齐至整物理像素（`round(... / 1phx) * 1phx`）。
- 在 `queue_lyrics.slint` 中将 `locate()` 计算的 `list.content-y` 对齐至整物理像素，防止定位停在半像素引起行内圆角小封面发虚。
- 兜底加固其他带圆角 `clip: true` 的大容器坐标对齐：窄屏 `top-bar-h`、侧栏拖动宽度 `sidebar-width` 与右栏拖动宽度 `panel-w` 对齐至 `1phx`，避免窄屏或拖动边栏后主页与右栏踩到同类 `visit_clip` 半像素模糊问题。
- 明确不在本次变更范围内：全屏队列已播曲目（`is-played`）的 `opacity: 0.44` 降暗视觉与「相似续播」分隔条亮度策略保持现状，后续如有需要另行讨论调整。

## Capabilities

### New Capabilities
- 无（本变更属于纯渲染清晰度缺陷修复，不新增功能能力）。

### Modified Capabilities
- 无（不改变现有规格的外部行为契约；已在 `.openspec.yaml` 设置 `skip_specs: true`）。

## Impact

- 受影响文件：
  - `crates/app/ui/queue_lyrics.slint`
  - `crates/app/ui/fullscreen.slint`
  - `crates/app/ui/app.slint`（`top-bar-h`、侧栏/右栏宽度对齐）
- 不涉及 Rust 业务接口、服务端协议或第三方依赖改动。
- 可通过 `tools/ui-snapshot` 回归渲染截图与 Windows 125% / 150% / 175% DPI 实机对比验证。
