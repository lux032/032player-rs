# Tasks

## 1. 核心状态机与所见即所播联动（`client-core`）

- [x] 1.1 在 `crates/core/src/controller.rs` 与 `crates/core/src/controller/library.rs` 中新增 `OpenAlbumTracks` 状态、`Command::SetAlbumFavoritesOnly`、`Event::AlbumTracks` 与 `Event::AlbumFavoriteSummary`，在 `open_detail`、切页和登出清理时重置状态，并在 `loaded(Detail)` 初始化全量曲目与初始收藏摘要；通过 `cargo test -p client-core` 验证编译与既有测试通过。
- [x] 1.2 在 `crates/core/src/controller/library.rs` 实现专辑收藏筛选切换、单次筛选会话内的原地保留（`soft_kept`）与跨入口 `favorite_set` 实时同步（含「全部」视图仅发轻量摘要不重建列表、「已收藏」视图软保留与再点恢复、外部新收藏曲目实时加入、切回全部再进时清理 `soft_kept`）；补齐无界面单元测试并用 `cargo test -p client-core` 验证上述全部场景通过。
- [x] 1.3 在 `crates/core/src/controller.rs` 与 `crates/core/src/controller/library.rs` 实现筛选态「所见即所播」：更新 `with_tracks`（`TrackSource::List(TrackList::Detail)` 仅返回有效收藏曲目）、`Command::Play(TrackSource::Track(TrackList::Detail, index))`（按点击曲目重映射队列并跳过其他软取消项，显式点击软取消行也能准确起播）、以及 `Command::PlayAlbumDisc(disc)`（仅播该碟有效收藏曲目，全为软取消时给出提示）；补齐播放、随机、入队、加歌单与多碟播放单测并用 `cargo test -p client-core` 验证通过。

## 2. Slint 专辑页界面与组件扩展（`app-ui` / `app`）

- [x] 2.1 扩展 `crates/app/ui/views.slint` 与 `crates/app/ui/library.slint`：`TrackRow` 新增 `soft-removed: bool`，在 `TrackRowView` 中实现软取消行弱化、常显空心红心与「已取消收藏」徽标；`TrackList` 新增可选 `empty-action-label` / `empty-action()` 支持空态一键恢复；`DetailHeader` 新增可选 `play-label`（默认 `"播放"`）与 `play-enabled`（默认 `true`），且全部新样式使用 `Theme` token 兼容深浅主题；通过 `cargo check -p app-ui` 验证 Slint 编译通过。
- [x] 2.2 在 `crates/app/ui/app.slint` 的 `detail-page`（仅 `detail-page.album`）曲目列顶部新增分段筛选栏（`全部 N` / `已收藏 M`、0 首收藏占位禁用、筛选态统计首数与总时长、软取消提示与「显示全部」恢复入口），并同步绑定 `DetailHeader` 的「播放收藏 (N)」文案与禁用态、筛选空态与窄屏「曲目 / 信息」页签隔离；通过 `cargo check -p app-ui` 验证无 Slint 布局或绑定错误。

## 3. UI 胶水层接入与关联作品徽章保护（`app`）

- [x] 3.1 在 `crates/app/src/ui.rs`、`crates/app/src/ui/wire.rs`、`crates/app/src/ui/actions.rs` 与 `crates/app/src/ui/events.rs` 接入 `SetAlbumFavoritesOnly` 回调、`Event::AlbumTracks` / `Event::AlbumFavoriteSummary` 处理、切页/返回状态重置、筛选切换滚回顶部，以及 `detail_action` 在筛选态下将 `add` / `new-playlist` 源切换为 `TrackSource::List(TrackList::Detail)`；通过 `cargo check -p app` 验证无告警通过。
- [x] 3.2 在 `crates/app/src/ui/m032.rs` 中缓存当前打开专辑的 `AlbumWorks` 关联作品与海报解码结果，并在收到 `Event::AlbumTracks` 重建 `detail_tracks` 后自动回填 `tieup` / `tieup_count` / `tieup_tooltip` / `tieup_works` 与海报图像（切离专辑或登出时清空缓存）；通过 `cargo test -p app`（或对应模块单测）验证缓存回填逻辑与 `cargo check -p app` 通过。

## 4. 快照回归、文档与全量检查

- [ ] 4.1 更新 `tools/ui-snapshot` 专辑页假数据与截图用例，覆盖宽/窄屏、深/浅色主题及「已收藏」筛选态（含软取消行与多碟场景），运行 `cargo run --manifest-path tools/ui-snapshot/Cargo.toml -- /tmp` 检查渲染 PNG 无截断、错位或对比度问题。
- [x] 4.2 同步更新 `docs/FEATURES.md` 与 `docs/TASKS.md`（记录本功能及 **[Win]** 实机验证清单），并运行完整检查命令 `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace --exclude player --exclude app --exclude app-ui` 确认全部通过。
