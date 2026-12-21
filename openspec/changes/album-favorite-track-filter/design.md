# Design

## Context

`032player-rs` 遵循 `core -> {api, session, lyrics, sonos}` 与 `app -> {app-ui, core, player, os}` 的单向分层架构。`client-core` 持有曲库与播放状态并通过 `Command` / `Event` 与 Slint UI 线程通信；无界面 crate 必须支持在无 libmpv 和无显示环境下运行 `cargo test`。

当前专辑详情页的相关实现约束如下（动机见 `proposal.md`）：
- `client.album(id)` 返回的每个 `api::Track` 均已自带 `is_favorite: bool`，筛选无需新增服务端请求或能力位。
- 专辑详情页与歌单详情页在 `crates/app/ui/app.slint` 中共用 `detail-page` 布局，通过 `detail-page.album` 区分；曲目点击、头部播放/随机/加入队列以及多碟 `PlayAlbumDisc` 均依赖 `TrackList::Detail`，唯独头部「添加到歌单 / 新建歌单」目前固定传入 `TrackSource::Album(a.id)`（走服务端整专追加接口）。
- 专辑关联作品（`Event::AlbumWorks`）在 `Event::Detail` 之后异步到达，并在 `crates/app/src/ui/m032.rs` 中直接遍历 `self.detail_tracks` 回填 `tieup` / `tieup_works` 与海报图片绑定。
- 代码库已有同类筛选先例：`Core::filter_artist_credits`（`crates/core/src/controller/library.rs`）由 `core` 持有全量曲目并按筛选条件更新对应 `TrackList`，确保播放队列与当前展示一致。

## Goals / Non-Goals

**Goals:**
- 在 `client-core` 中集中管理专辑曲目筛选状态、软保留取消集合与「所见即所播」解析逻辑，使所有播放、队列、歌单与跨入口收藏同步行为均可被无界面单元测试覆盖。
- 保持 `TrackList::Detail` 与 UI 展示行 1:1 下标一致，避免右键菜单、查看信息、开启相似电台、单曲起播等行级操作发生索引错位。
- 在 UI 层实现无跳动的曲目区分段筛选栏、清晰的原地防误触视觉态，并保护异步到达的 `AlbumWorks` 关联作品徽章与海报绑定。

**Non-Goals:**
- 不为歌单详情页、艺人页、作品页、系列页或专辑列表页增加同类曲目筛选。
- 不持久化专辑内筛选开关到 `settings.json` 或导航历史栈（每次打开或切换专辑均重置为「全部」）。
- 不修改 `crates/api` 或 032 服务端接口。

## Decisions

### 1. 状态归属：由 `client-core` 维护全量专辑曲目与筛选状态

在 `Core` 上新增仅在打开专辑详情页时有效的状态结构：

```rust
struct OpenAlbumTracks {
    album_id: i64,
    tracks: Vec<api::Track>,
    favorites_only: bool,
    soft_kept: HashSet<i64>,
}
```

- **原因**：`Core` 是播放队列、多碟播放、`favorite_set` 收藏同步以及 `TrackList::Detail` 的唯一事实来源。将筛选状态放在 `Core`，可以保证在播放条或右侧栏点红心、执行播放/随机/加队列/加歌单时状态天然一致，且不依赖 UI 即可完整单测。
- **替代方案**：纯 UI 层过滤 `detail_tracks`。缺点是点击某行或头部按钮时 `TrackList::Detail` 仍为全量曲目，必须额外设计一套按曲目 ID 列表播放/入队的命令体系，且无法复用于多碟播放与跨视图收藏同步，复杂度更高。

### 2. 索引一致性与「原地保留」的读写分离

当 `favorites_only == true` 时，维护两个清晰派生视图：
- **可见列表（写入 `TrackList::Detail` 并推送给 UI）**：`tracks.iter().filter(|t| t.is_favorite || soft_kept.contains(&t.id))`。
- **有效收藏列表（用于批量操作）**：`tracks.iter().filter(|t| t.is_favorite)`。

各操作解析规则如下：
- **行级单曲操作**（收藏切换、查看信息、开启相似电台、同名版本、单曲加入歌单/下一首/末尾）：直接按行下标读 `TrackList::Detail`，因为 `TrackList::Detail` 与 UI 列表严格 1:1 对齐，零错位风险。
- **单曲双击 / 行播放钮**（`Command::Play(TrackSource::Track(TrackList::Detail, index))`）：在 `favorites_only == true` 时，从可见列表取出 `clicked_id = visible[index].id`，构造队列 `visible.filter(|t| t.is_favorite || t.id == clicked_id)`，并定位 `clicked_id` 在新队列中的起始下标。这样点选有效收藏曲目会自动跳过其他软取消行，而显式点击软取消行也能准确起播该曲。
- **批量操作**（头部播放、随机播放、下一首播放、添加到队列末尾、添加到歌单、新建歌单）：当 `favorites_only == true` 时，`app` 将 `detail_action` 的 `add_source` 由 `TrackSource::Album(id)` 切为 `TrackSource::List(TrackList::Detail)`；`Core::with_tracks` 在解析 `TrackSource::List(TrackList::Detail)` 且 `favorites_only == true` 时，直接返回**有效收藏列表**（严格排除 `soft_kept` 中的已取消项）。
- **多碟播放**（`Command::PlayAlbumDisc(disc)`）：`favorites_only == true` 时按 `t.is_favorite && t.disc_number.max(1) == disc` 过滤；若结果为空，发出友好提示（`Event::Notice("当前碟片没有已收藏的曲目")`）而不回退播整碟。

### 3. 协议与增量更新策略（避免「全部」视图下点红心闪烁）

新增最小协议面：
- `Command::SetAlbumFavoritesOnly { album_id: i64, favorites_only: bool }`：校验 `open_album_tracks.album_id == album_id` 后切换开关、清空 `soft_kept`、重建 `TrackList::Detail` 并推送 `Event::AlbumTracks`。
- `Event::AlbumTracks { album_id, favorites_only, total, favorite_count, favorite_duration, soft_removed_ids, tracks }`：用于切换筛选开关，或在 `favorites_only == true` 且发生同专辑曲目收藏变化时刷新可见行与摘要。
- `Event::AlbumFavoriteSummary { album_id, favorite_count, favorite_duration }`（或由 `Event::Detail` 附带初始计数 + `favorite_set` 在 `favorites_only == false` 时仅发送轻量计数更新）：当处于「全部」视图并切换某行红心时，已有 `Event::Favorite` 原地修改该行 `row.favorite`，再配合轻量摘要更新即可刷新「已收藏 M」数字与时长，**不重建 `detail_tracks` VecModel、不重置滚动位置、不触发任何重绘闪烁**。

`favorite_duration` 复用 `client_core::format::format_duration_ms`（或现有专辑总时长格式函数），保证与专辑头部时长口径一致。

### 4. `AlbumWorks` 关联作品徽章与海报绑定缓存

`crates/app/src/ui/m032.rs` 中当前在收到 `Event::AlbumWorks` 时遍历 `self.detail_tracks` 一次性贴上 `tieup` / `tieup_count` / `tieup_tooltip` / `tieup_works` 并通过 `Bind::AlbumWorks` 绑定海报图片。

为防止切换筛选或异步乱序导致徽章丢失：
- 在 `M032State` 中缓存当前专辑的 `album_works_cache: Option<CachedAlbumWorks>`（含 `album_id`、`works`、`tieups` 与海报 `Image` 映射），在切换路由离开该专辑或登出时清空。
- 抽取 `apply_album_tieups(&self, w: &AppWindow)`：
  1. 收到 `Event::AlbumWorks` 时先写入缓存，再对当前 `detail_tracks` 执行回填并注册海报回调（回调同时写入缓存和当前 `detail_tracks`）。
  2. 收到 `Event::AlbumTracks` 重建 `self.detail_tracks` 后，立即调用 `apply_album_tieups` 从缓存补齐 `tieup` 字段与已加载海报（未加载完的海报继续由同一 `Bind::AlbumWorks` 回调按 `track.id` / `work_id` 回填）。

### 5. UI 布局与组件边界

- **筛选栏位置**：在 `crates/app/ui/app.slint` 的 `detail-page` 内，放置于 `body` 左侧曲目列容器内、`TrackList` 之上（仅 `detail-page.album` 显示）。这样在宽屏下自然对齐左侧曲目列宽度、不挤占右侧 `AlbumInspector`；在窄屏（`!detail-page.side && detail-page.has-info`）切换到「信息」页签时随曲目区一同隐藏。
- **0 收藏占位稳定性**：筛选栏在专辑加载完成后始终渲染，「已收藏 0」处于 `enabled: false` 状态，避免首次收藏单曲时插入 40px 工具栏导致列表在鼠标下方突然下跳。
- **头部播放按钮与空态**：
  - `DetailHeader` 新增可选属性 `play-label: string`（默认 `"播放"`）与 `play-enabled: bool`（默认 `true`），保证歌单/艺人等其他详情页零回归。专辑筛选态下 `play-label` 为 `"播放收藏 (" + root.album-fav-count + ")"`，当 `album-fav-count == 0` 时禁用播放、随机及加入歌单按钮。
  - `TrackList` 新增可选 `empty-action-label: string` 与 `empty-action()` 回调；筛选态空列表显示「这张专辑里还没有收藏的单曲」及「显示全部曲目」按钮。
- **软取消行样式**：`TrackRow` 新增 `soft-removed: bool` 字段；`TrackRowView` 在 `track.soft-removed` 为真时将行内容透明度降至约 `0.58`、保持空心红心常显（便于一键点回），并在标题后展示中性样式的「已取消收藏」徽标。

## Risks / Trade-offs

- **[Risk] `detail_tracks` 重建时丢弃或重复注册 `AlbumWorks` 图片绑定** → Mitigation：将作品海报解码结果与 `Bind::AlbumWorks` 绑定在 `AlbumWorks` 到达时注册一次，回调更新缓存并遍历当前 `detail_tracks` 按 `work_id` 回填；切换筛选时仅同步读取缓存已解码的 `Image`，不重复发起图片请求。
- **[Risk] `TrackList` 与筛选栏并存于 `body` 的显式几何区域时高度计算回归** → Mitigation：将 `body` 左侧改为单块明确定位的 `VerticalLayout`（`x: 0; y: 0; width: ...; height: body.height`），内部放筛选栏（`vertical-stretch: 0`）+ `TrackList`（`vertical-stretch: 1`），并用 `ui-snapshot` 在 2300x1190、1600x900、1280x800 三档验证坐标与截断。
- **[Risk] 筛选态下用户在播放条取消当前播放曲目的收藏，随后切回全部再进已收藏** → Mitigation：所有收藏变更统一经 `Core::favorite_set` 驱动 `open_album_tracks`，跨入口保持与行内点击完全相同的 `soft_kept` 和计数语义。
- **[Risk] 筛选态下点击「添加到歌单」改为客户端按曲目 ID 追加，与整专追加服务端去重提示行为需保持一致** → Mitigation：`Core::fetched` 中 `Intent::AddToPlaylist` 已走 `client.append_to_playlist(playlist_id, &ids)` 并复用 `added_notice`，且当 `ids` 为空时直接返回，无需新接口。
