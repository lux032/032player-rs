# Design

## Context

参见 `proposal.md` 的背景说明。当前客户端在 Windows 上使用 Slint 1.18 的 `renderer-femtovg`（OpenGL）渲染：

- `i-slint-renderer-femtovg` 中 `visit_clip` 在 `clip: true` 且 `border-radius > 0` 时无法使用硬件矩形 scissor，而是通过 `render_layer` 将整个子树画入 `Texture::new_empty_on_gpu`（默认 `GL_LINEAR` 滤波）离屏 FBO，再以 `canvas.fill_path` 贴回画布。
- 与 `draw_glyph_run`、`render_and_blend_layer` 不同，`visit_clip` 回贴离屏纹理时没有调用 `align_canvas_during`。只要元素在物理像素坐标上存在小数偏移（典型为 `.5phx`），整块内容就会经过 50%/50% 双线性插值，造成文字、图标、封面整体发虚。
- 宽屏下主页 `pages` 位于 `(248px, 56px)`、`FullScreenPlayer` 位于 `(8px, 56px)`，坐标都是 8 的倍数，在 100%/125%/150%/175%/200% DPI 下恰好为整物理像素；而全屏右侧 `QueuePanel` 在 `stage: true` 模式下同时带有 `border-radius: 14px; clip: true;` 且 `side-y: 74px`（窄屏 `pane-y: 94px`），在 125% / 175% DPI 下精确落在 `.5phx`，成为全屏页发虚的直接诱因。

## Goals / Non-Goals

**Goals:**
- 让全屏「接下来播放」卡片在任意系统 DPI（100% / 125% / 150% / 175% / 200%）和任意窗口尺寸下，文字、图标与封面均原生锐利渲染。
- 消除 `QueuePanel` 外层不必要的离屏 FBO 开销与双线性重采样风险。
- 为其他仍保留圆角 `clip: true` 的壳层容器与队列定位坐标补齐 `1phx` 物理像素对齐，防止窄屏或拖动边栏时复现同类问题。

**Non-Goals:**
- 不修改第三方 `i-slint-renderer-femtovg` 源码或切换渲染后端（如 Skia）。
- 不调整全屏队列已播曲目（`is-played`）的 `opacity: 0.44` 降暗策略与「相似续播」分隔条样式。
- 不改变「一体外壳画布」的视觉规范（圆角半径、边距、主题色与交互保持一致）。

## Decisions

### 1. 移除 `QueuePanel` 外层 `clip: root.stage`，改用内层矩形裁剪 + 边界留白
- **决策**：在 `crates/app/ui/queue_lyrics.slint` 中保留外层 `QueuePanel` 的 `border-radius: root.stage ? 14px : 0px` 与 `1px` 边框，去掉外层 `clip: root.stage`。在 `root.stage` 模式下，为内容布局增加 `1px` 左/右/顶内边距与 `10px` 底部留白，由既有的内层列表 `Rectangle { vertical-stretch: 1; clip: true; }`（无圆角，走硬件 scissor）及底部 `22px` 渐隐遮罩完成裁剪。
- **依据**：在 `border-radius: 14px` 下，距底边 `10px` 处圆角内缩仅约 `0.58px`（小于 `1px` 边框），且列表行自带左右 `10px` 卡片内缩、底部渐隐遮罩底色与卡片背景 `Theme.stage-panel` 一致，不会出现任何内容冲出圆角或盖住边框的视觉缺陷；同时彻底绕开 `visit_clip` 离屏 FBO，使文字、图标和封面直接走主路径渲染。
- **备选方案**：仅保留 `clip: root.stage` 并对齐 `side-x`/`side-y`。放弃原因：仍会白白维护一张全高离屏 FBO，且若父级 `FullScreenPlayer` 或未来布局出现任意子像素偏移，整张卡片依然会再次整体变糊。

### 2. 全屏与壳层关键容器坐标统一按 `1phx` 对齐
- **决策**：
  - `crates/app/ui/fullscreen.slint`：`side-x`、`side-y`、`pane-x`、`pane-y` 均使用 `round(... / 1phx) * 1phx`。
  - `crates/app/ui/queue_lyrics.slint`：`locate()` 计算的 `list.content-y` 对齐至 `1phx`（`round(... / 1phx) * 1phx`），避免定位停在半像素引起行内 `border-radius: 7px; clip: true` 的 48px 封面发虚。
  - `crates/app/ui/app.slint`：`top-bar-h`、`nav-w`、`panel-w` 以及右侧停靠/浮层面板的 `x` 坐标对齐至 `1phx`，确保 `pages`、`NowPlayingPanel`、`FullScreenPlayer` 在窄屏（`46px` 顶栏）和用户拖动侧栏/右栏宽度后仍严格落在整物理像素。
- **依据**：项目已在 `fullscreen.slint`、`queue_lyrics.slint`、`library.slint`、`app.slint` 多处使用 `round(... / 1phx) * 1phx` 对齐封面尺寸，复用同一惯用法零额外依赖、编译期确定且跨平台有效。
- **备选方案**：手动把 `74px` 改成 `72px`、`46px` 改成 `48px` 等 4 的倍数。放弃原因：只解决固定常量，无法覆盖 `side-x`、`pane-x`、拖动后的 `sidebar-width`/`panel-w` 以及动态窗口尺寸下的小数物理像素；而 `round(... / 1phx) * 1phx` 在 100% DPI 下完全等价原值，在 125%/150%/175% 下自动取最近物理像素（误差 <= 0.5px，肉眼无感）。

### 3. 保留 `FullScreenPlayer` 外层 `clip: true` 但确保其坐标严格对齐
- **决策**：本次保持 `FullScreenPlayer` 的 `border-radius: 10px; clip: true;`（遵循既有 `window-frame` 单画布圆角规范并防止封面大阴影 `drop-shadow-blur: 60px` 在窄/矮窗溢出画布），通过 `top-bar-h` 对齐 `1phx` 与 `x: 8px`（在所有标准 DPI 均为整物理像素）保证其回贴不发虚。

## Risks / Trade-offs

- [风险] 去掉 `QueuePanel` 外层 `clip: root.stage` 后，极端窄或有滚动条时底部内容可能贴近 14px 圆角。 -> 缓解：在 `stage` 模式下为外层 `VerticalLayout` 设置 `padding-bottom: 10px`（搭配左右 `1px` 内边距），并在 `tools/ui-snapshot` 生成全屏宽/窄屏暗亮主题截图逐一核对四角与边线。
- [风险] `round(... / 1phx) * 1phx` 使 `side-y` 在 125% / 175% 下与左栏 `y: 74px` 最多相差 `0.5phx`（约 0.3~0.4 逻辑像素）。 -> 缓解：左栏顶部 `y` 与 `lyrics-y` 同步对齐 `1phx`（或统一复用对齐后的 `stage-top`），三栏顶边依然严丝合缝对齐。
- [风险] 列表内行封面仍使用 `border-radius: 7px; clip: true;`，若列表上方 `1px` 分隔线在 125%/150% 下产生非整物理像素高度，封面仍可能存在轻微垂直偏移。 -> 缓解：在 `queue_lyrics.slint` 中将该分隔线容器高度或列表上方留白也按 `1phx` 对齐（`max(1phx, round(1px / 1phx) * 1phx)`），确保列表起点的 `y` 也是整物理像素。
