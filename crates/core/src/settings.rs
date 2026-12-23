//! User settings in `settings.json`. Missing or corrupt files and fields
//! fall back to defaults.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::queue::Repeat;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// 0-100.
    pub volume: f64,
    /// mpv `audio-device`; `None` = system default (`auto`).
    pub audio_device: Option<String>,
    /// WASAPI exclusive mode (`audio-exclusive`).
    pub exclusive: bool,
    /// Prefer ASIO output when `exclusive` is enabled and available.
    pub asio: bool,
    /// User-selected ASIO driver CLSID.
    pub asio_driver: Option<String>,
    /// Per-driver ASIO output port settings keyed by CLSID.
    pub asio_profiles: BTreeMap<String, AsioProfile>,
    pub right_panel: RightPanel,
    /// Left sidebar width in logical px (dragged by its right edge).
    pub sidebar_width: f32,
    /// Main window size when it was last closed.
    pub window: WindowState,
    /// Mini-player position and preferences, isolated from [`Self::window`].
    pub mini_window: MiniWindowState,
    pub repeat: Repeat,
    pub shuffle: bool,
    /// Closing the window hides it to the tray (Windows).
    pub close_to_tray: bool,
    /// 300 ms volume fade on play / pause (`audioFadeOnStatusChange`).
    pub fade_on_pause: bool,
    /// Client-side loudness normalization backed by server EBU R128 metadata.
    pub loudness: LoudnessSettings,
    /// Auto-append 032 similar tracks when approaching the end of the queue.
    pub auto_play_similar: bool,
    /// 032 Dark / Light or the system's choice.
    pub theme: ThemeMode,
    /// Stream a transcode instead of the original file (`None`: original,
    /// the bit-perfect default). Ignored when the server cannot.
    pub transcode: Option<api::Transcode>,
    pub lyrics: LyricsSettings,
    pub shortcuts: crate::shortcuts::Shortcuts,
    /// Sonos output (MusicBridge).
    pub cast: CastSettings,
    /// One-time layout migration version (0 = legacy pre-v3 defaults, 1 = migrated).
    #[serde(default)]
    pub layout_version: u32,
}

/// Exclusive audio output mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExclusiveMode {
    #[default]
    Off,
    Wasapi,
    Asio,
}

/// Per-driver ASIO configuration persisted by CLSID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AsioProfile {
    /// Selected stereo output channel pair `[left, right]` (0-based indices).
    pub channel_pair: [usize; 2],
}

impl Default for AsioProfile {
    fn default() -> Self {
        Self {
            channel_pair: [0, 1],
        }
    }
}

impl AsioProfile {
    fn sanitize(&mut self) {
        if self.channel_pair[0] == self.channel_pair[1] {
            self.channel_pair = [0, 1];
        }
    }
}

/// Sonos hi-res lossless (> 48 kHz) tracks (MusicBridge `SonosHiResTranscodeMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CastHiRes {
    /// Live MP3 320k from the server (recommended: starts at once).
    #[default]
    Mp3,
    /// FLAC at 48 kHz from the server cache (the first play waits for it).
    Flac48,
    /// The original file (some speakers cannot play it).
    Original,
}

/// Sonos Opus tracks (MusicBridge `OpusTranscodeMode`; Sonos has no Opus).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CastOpus {
    /// Live MP3 320k.
    #[default]
    Mp3,
    /// FLAC from the server cache.
    Flac,
}

/// A Sonos room chosen as the output, remembered across restarts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CastRoomSetting {
    /// Coordinator UUID.
    pub id: String,
    pub name: String,
    /// `http://ip:1400` when last seen (refreshed by discovery).
    pub base_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CastSettings {
    /// The selected room; `None`: this computer.
    pub room: Option<CastRoomSetting>,
    pub hires: CastHiRes,
    pub opus: CastOpus,
    /// Speaker addresses probed besides SSDP (`192.168.1.30`, comma or
    /// space separated), for networks where discovery does not get through.
    pub hosts: String,
}

/// The right "now playing" panel: the current track over 歌词 | 队列 tabs
/// (v3 redesign). `queue`, `lyrics`, `lyrics_first` and `split` described
/// the earlier stacked layout (Electron `sidebar-play-queue`); they are
/// still read and written so older files round-trip, but nothing uses them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RightPanel {
    /// The player bar's lyrics / queue buttons open and close the panel.
    pub open: bool,
    /// The queue tab is selected (else lyrics).
    pub queue_tab: bool,
    pub queue: bool,
    pub lyrics: bool,
    pub lyrics_first: bool,
    pub split: f32,
    /// Width in logical px (wide windows).
    pub width: f32,
}

/// Layout migration version; older files without `layoutVersion` migrate once.
const LAYOUT_VERSION: u32 = 1;
/// Default panel width before the redesign; legacy files still holding it
/// get migrated once to the new default.
const OLD_PANEL_WIDTH: f32 = 360.0;
/// Default sidebar width before the redesign (see [`OLD_PANEL_WIDTH`]).
const OLD_SIDEBAR_WIDTH: f32 = 210.0;

impl Default for RightPanel {
    fn default() -> Self {
        Self {
            open: true,
            queue_tab: false,
            queue: true,
            lyrics: true,
            lyrics_first: false,
            split: 0.5,
            width: 420.0,
        }
    }
}

impl RightPanel {
    fn sanitize(&mut self, migrate_legacy: bool) {
        let d = Self::default();
        if migrate_legacy && (self.width - OLD_PANEL_WIDTH).abs() < 0.01 {
            self.width = d.width;
        }
        self.split = if self.split.is_finite() {
            self.split.clamp(0.15, 0.85)
        } else {
            d.split
        };
        self.width = if self.width.is_finite() {
            self.width.clamp(260.0, 720.0)
        } else {
            d.width
        };
    }
}

/// Option A1 compact mini-player dimensions (logical px).
pub const MINI_WIDTH_LOGICAL: f32 = 404.0;
pub const MINI_COLLAPSED_HEIGHT_LOGICAL: f32 = 96.0;
pub const MINI_EXPANDED_HEIGHT_LOGICAL: f32 = 370.0;
pub const MINI_DRAWER_DELTA_LOGICAL: f32 =
    MINI_EXPANDED_HEIGHT_LOGICAL - MINI_COLLAPSED_HEIGHT_LOGICAL;
const MINI_TOP_BAR_LOGICAL: f32 = 26.0;
/// Conservative taskbar reserve (logical px) when OS work area is not queried
/// via `unsafe` platform APIs.
const TASKBAR_RESERVE_LOGICAL: f32 = 56.0;
const SCREEN_MARGIN_LOGICAL: f32 = 18.0;

/// Physical monitor bounding rectangle (outer coordinates, physical px)
/// paired with that monitor's live DPI scale factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale_factor: f32,
}

impl MonitorRect {
    /// Returns a finite DPI scale factor clamped to at least `1.0`.
    #[must_use]
    pub fn effective_scale(self) -> f32 {
        if self.scale_factor.is_finite() {
            self.scale_factor.max(1.0)
        } else {
            1.0
        }
    }
}

/// Planned outer vertical geometry when expanding the mini-player drawer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawerExpansion {
    /// `true` when the drawer opens above the 26px top bar.
    pub expand_up: bool,
    /// Target outer top-left Y coordinate (physical px) while expanded.
    pub visual_y: i32,
    /// Exact upward shift (`anchor_y - visual_y`, physical px) to add back
    /// when collapsing or extracting the collapsed mini-bar anchor.
    pub shift_y: i32,
}

fn scaled_px(logical: f32, scale: f32) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    let px = (logical * scale.max(1.0)).round() as i32;
    px
}

/// Main window size (logical px), position (outer top-left, physical px;
/// `None`: let the system place it), both from before maximizing, and
/// whether it was maximized.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1280.0,
            height: 800.0,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

impl WindowState {
    /// At least the window's minimum size (960 x 600), at most 8K.
    pub fn sanitize(&mut self) {
        let d = Self::default();
        let fix = |v: f32, min: f32, default: f32| {
            if v.is_finite() {
                v.clamp(min, 7680.0)
            } else {
                default
            }
        };
        self.width = fix(self.width, 960.0, d.width);
        self.height = fix(self.height, 600.0, d.height);
        // Both or neither; absurd values (e.g. a minimized window's
        // -32000 on Windows) fall back to the system placement.
        let sane = |v: Option<i32>| v.filter(|v| (-20_000..=40_000).contains(v));
        if let (Some(x), Some(y)) = (sane(self.x), sane(self.y)) {
            (self.x, self.y) = (Some(x), Some(y));
        } else {
            (self.x, self.y) = (None, None);
        }
    }

    /// Checks whether a normal main-window outer position is still reachable on
    /// any connected monitor (evaluated using each candidate monitor's own DPI
    /// scale) and falls back to centering on `fallback_monitor`.
    #[must_use]
    pub fn resolve_position(
        saved: (i32, i32),
        logical_width: f32,
        logical_height: f32,
        monitors: &[MonitorRect],
        fallback_monitor: Option<MonitorRect>,
    ) -> (i32, i32) {
        let (x, y) = saved;
        let reachable = monitors.iter().any(|m| {
            let scale = m.effective_scale();
            let width_px = scaled_px(logical_width, scale);
            let title_bar_px = scaled_px(46.0, scale);
            let min_overlap_px = scaled_px(100.0, scale);
            let min_v_overlap_px = scaled_px(16.0, scale);
            let taskbar_px = scaled_px(TASKBAR_RESERVE_LOGICAL, scale);
            let work_bottom = (m.y + m.height - taskbar_px).max(m.y + title_bar_px);
            let v_overlap = (y + title_bar_px).min(work_bottom) - y.max(m.y);
            let h_overlap = (x + width_px).min(m.x + m.width) - x.max(m.x);
            v_overlap >= min_v_overlap_px && h_overlap >= min_overlap_px
        });
        if reachable {
            return saved;
        }
        if let Some(m) = fallback_monitor.or_else(|| monitors.first().copied()) {
            let scale = m.effective_scale();
            let width_px = scaled_px(logical_width, scale);
            let height_px = scaled_px(logical_height, scale);
            let cx = m.x + (m.width - width_px).max(0) / 2;
            let cy = m.y + (m.height - height_px).max(0) / 2;
            return (cx, cy);
        }
        saved
    }
}

/// Persisted anchor position (outer top-left of the collapsed mini bar,
/// physical px) and preferences of the compact mini-player window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MiniWindowState {
    pub x: Option<i32>,
    pub y: Option<i32>,
    /// Keep the mini-player above other windows (`AlwaysOnTop`).
    pub always_on_top: bool,
    /// Show the live single-line synced lyric in the subtitle row when available.
    pub show_lyric_sub: bool,
}

impl Default for MiniWindowState {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            always_on_top: true,
            show_lyric_sub: true,
        }
    }
}

impl MiniWindowState {
    /// Rejects partial or absurd coordinates (e.g. minimized Windows `-32000`).
    pub fn sanitize(&mut self) {
        let sane = |v: Option<i32>| v.filter(|v| (-20_000..=40_000).contains(v));
        if let (Some(x), Some(y)) = (sane(self.x), sane(self.y)) {
            (self.x, self.y) = (Some(x), Some(y));
        } else {
            (self.x, self.y) = (None, None);
        }
    }

    /// Returns whether a saved collapsed mini-bar anchor `(x, y)` keeps a
    /// usable portion of its 26px drag strip reachable inside at least one
    /// connected monitor's safe work area (evaluated at that monitor's DPI).
    #[must_use]
    pub fn anchor_reachable(x: i32, y: i32, monitors: &[MonitorRect]) -> bool {
        monitors.iter().any(|m| {
            let scale = m.effective_scale();
            let w = scaled_px(MINI_WIDTH_LOGICAL, scale);
            let bar_h = scaled_px(MINI_TOP_BAR_LOGICAL, scale);
            let min_h_overlap = scaled_px(80.0, scale);
            let min_v_overlap = scaled_px(16.0, scale);
            let taskbar = scaled_px(TASKBAR_RESERVE_LOGICAL, scale);
            let work_bottom = (m.y + m.height - taskbar).max(m.y + bar_h);
            let v_overlap = (y + bar_h).min(work_bottom) - y.max(m.y);
            let h_overlap = (x + w).min(m.x + m.width) - x.max(m.x);
            v_overlap >= min_v_overlap && h_overlap >= min_h_overlap
        })
    }

    /// Default bottom-right anchor inside `monitor`, leaving headroom for the
    /// taskbar at `monitor`'s own DPI scale.
    #[must_use]
    pub fn default_anchor(monitor: MonitorRect) -> (i32, i32) {
        let scale = monitor.effective_scale();
        let w = scaled_px(MINI_WIDTH_LOGICAL, scale);
        let h = scaled_px(MINI_COLLAPSED_HEIGHT_LOGICAL, scale);
        let margin = scaled_px(SCREEN_MARGIN_LOGICAL, scale);
        let taskbar = scaled_px(TASKBAR_RESERVE_LOGICAL, scale);
        let x = (monitor.x + monitor.width - w - margin).max(monitor.x + margin);
        let y = (monitor.y + monitor.height - taskbar - h - margin).max(monitor.y + margin);
        (x, y)
    }

    /// Resolves the target collapsed mini-bar anchor from an optional saved
    /// coordinate, falling back to `fallback_monitor`'s bottom-right corner.
    #[must_use]
    pub fn resolve_anchor(
        saved: Option<(i32, i32)>,
        monitors: &[MonitorRect],
        fallback_monitor: Option<MonitorRect>,
    ) -> Option<(i32, i32)> {
        if let Some((x, y)) = saved
            && Self::anchor_reachable(x, y, monitors)
        {
            return Some((x, y));
        }
        fallback_monitor
            .or_else(|| monitors.first().copied())
            .map(Self::default_anchor)
    }

    /// Decides whether expanding the mini drawer from collapsed anchor `anchor_y`
    /// should grow upward (drawer above the 26px top bar so the clicked button
    /// and player card stay pinned). Records the exact `shift_y` so clamped
    /// upward expansion round-trips back to the original anchor on collapse.
    #[must_use]
    pub fn plan_drawer_expansion(anchor_y: i32, monitor: MonitorRect) -> DrawerExpansion {
        let scale = monitor.effective_scale();
        let collapsed_h = scaled_px(MINI_COLLAPSED_HEIGHT_LOGICAL, scale);
        let delta_h = scaled_px(MINI_DRAWER_DELTA_LOGICAL, scale);
        let taskbar = scaled_px(TASKBAR_RESERVE_LOGICAL, scale);
        let pad = scaled_px(8.0, scale);
        let work_bottom = monitor.y + monitor.height - taskbar;
        let space_below = work_bottom - (anchor_y + collapsed_h);
        if space_below >= delta_h + pad {
            DrawerExpansion {
                expand_up: false,
                visual_y: anchor_y,
                shift_y: 0,
            }
        } else {
            let visual_y = (anchor_y - delta_h).max(monitor.y);
            DrawerExpansion {
                expand_up: true,
                visual_y,
                shift_y: anchor_y - visual_y,
            }
        }
    }

    /// Converts the window's current outer position back into the collapsed
    /// 96px mini-bar anchor coordinate using the `shift_y` from
    /// [`Self::plan_drawer_expansion`].
    #[must_use]
    pub fn collapsed_anchor_from_outer(x: i32, y: i32, shift_y: i32) -> (i32, i32) {
        (x, y + shift_y)
    }
}

/// Default left sidebar width (logical px).
pub const SIDEBAR_WIDTH: f32 = 248.0;

/// Sidebar width limits (Electron allows dragging between these).
pub fn sidebar_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(180.0, 400.0)
    } else {
        SIDEBAR_WIDTH
    }
}

/// Color scheme of the app. Dark by default (the user's choice).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeMode {
    /// Follow the system light / dark setting.
    System,
    #[default]
    Dark,
    Light,
}

/// How translated lyrics show (`lyrics.translationDisplayMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TranslationMode {
    /// The translation under each line.
    #[default]
    Bilingual,
    /// The translation instead of the original (same timing).
    Translated,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LyricsSettings {
    /// `targetLanguage` of the server translation (zh-Hans / zh-Hant / en).
    pub translation_language: String,
    pub translation_mode: TranslationMode,
    /// Translate as soon as lyrics load (server translation enabled).
    pub auto_translate: bool,
}

impl Default for LyricsSettings {
    fn default() -> Self {
        Self {
            translation_language: "zh-Hans".into(),
            translation_mode: TranslationMode::Bilingual,
            auto_translate: false,
        }
    }
}

/// Reference loudness target preset (LUFS).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoudnessTarget {
    /// Automatically follow the server's library median LUFS (clamped to [-16, -8],
    /// falling back to -11 LUFS when unavailable) so median tracks stay near 0 dB.
    #[default]
    LibraryMedian,
    /// -11 LUFS: high fixed target close to modern pop / ACG masters.
    Loud,
    /// -14 LUFS: streaming standard balance between loudness and headroom.
    Standard,
    /// -18 LUFS: dynamic-first reference for wide-DR orchestral / OST libraries.
    Dynamic,
}

/// Safe clamp range for [`LoudnessTarget::LibraryMedian`] (LUFS).
pub const LIBRARY_MEDIAN_MIN_LUFS: f64 = -16.0;
pub const LIBRARY_MEDIAN_MAX_LUFS: f64 = -8.0;

impl LoudnessTarget {
    /// Fixed fallback target in LUFS (or the preset's fixed value).
    #[must_use]
    pub const fn lufs(self) -> f64 {
        match self {
            Self::LibraryMedian | Self::Loud => -11.0,
            Self::Standard => -14.0,
            Self::Dynamic => -18.0,
        }
    }

    /// Effective target in LUFS given the server's optional library median.
    #[must_use]
    pub fn effective_lufs(self, library_median_lufs: Option<f64>) -> f64 {
        match self {
            Self::LibraryMedian => library_median_lufs
                .filter(|v| v.is_finite())
                .map_or(-11.0, |m| {
                    m.clamp(LIBRARY_MEDIAN_MIN_LUFS, LIBRARY_MEDIAN_MAX_LUFS)
                }),
            Self::Loud => -11.0,
            Self::Standard => -14.0,
            Self::Dynamic => -18.0,
        }
    }
}

/// How loudness metadata is chosen per track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoudnessMode {
    /// Album loudness for sequential same-album playback; track loudness otherwise.
    #[default]
    Smart,
    /// Always normalize per track.
    Track,
    /// Prefer album loudness (falling back to track loudness when absent).
    Album,
}

/// How positive gain approaching 0 dBFS is protected from clipping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PeakProtection {
    /// Allow up to 3.5 dB of transient lookahead soft-knee limiting at -1 dBTP.
    #[default]
    SoftLimiter,
    /// Allow up to 6.0 dB of lookahead limiting at -1 dBTP so quieter tracks
    /// stay closer to hot-library targets without turning up hardware gain.
    StrongLimiter,
    /// Strictly linear scaling with zero limiting (never exceeds -1 dBTP).
    StrictLinear,
}

impl PeakProtection {
    /// Maximum allowed transient gain reduction in dB.
    #[must_use]
    pub const fn max_gr_db(self) -> f64 {
        match self {
            Self::SoftLimiter => 3.5,
            Self::StrongLimiter => 6.0,
            Self::StrictLinear => 0.0,
        }
    }

    /// Whether lookahead peak limiting may engage when peaks exceed the ceiling.
    #[must_use]
    pub const fn uses_limiter(self) -> bool {
        !matches!(self, Self::StrictLinear)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LoudnessSettings {
    pub enabled: bool,
    pub target: LoudnessTarget,
    pub mode: LoudnessMode,
    pub peak_mode: PeakProtection,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 100.0,
            audio_device: None,
            exclusive: false,
            asio: false,
            asio_driver: None,
            asio_profiles: BTreeMap::new(),
            right_panel: RightPanel::default(),
            sidebar_width: SIDEBAR_WIDTH,
            window: WindowState::default(),
            mini_window: MiniWindowState::default(),
            repeat: Repeat::Off,
            shuffle: false,
            close_to_tray: false,
            fade_on_pause: true,
            loudness: LoudnessSettings::default(),
            auto_play_similar: true,
            theme: ThemeMode::Dark,
            transcode: None,
            lyrics: LyricsSettings::default(),
            shortcuts: crate::shortcuts::Shortcuts::default(),
            cast: CastSettings::default(),
            layout_version: LAYOUT_VERSION,
        }
    }
}

impl Settings {
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join("settings.json")
    }

    /// Effective exclusive mode persisted in settings.
    #[must_use]
    pub fn exclusive_mode(&self) -> ExclusiveMode {
        match (self.exclusive, self.asio) {
            (false, _) => ExclusiveMode::Off,
            (true, false) => ExclusiveMode::Wasapi,
            (true, true) => ExclusiveMode::Asio,
        }
    }

    /// Preferred exclusive backend remembered across on/off toggles.
    #[must_use]
    pub fn preferred_exclusive_mode(&self) -> ExclusiveMode {
        if self.asio {
            ExclusiveMode::Asio
        } else {
            ExclusiveMode::Wasapi
        }
    }

    /// Updates `exclusive` and `asio` flags from `mode`.
    /// Turning exclusive off preserves `asio` as the preferred backend.
    pub fn set_exclusive_mode(&mut self, mode: ExclusiveMode) {
        match mode {
            ExclusiveMode::Off => {
                self.exclusive = false;
            }
            ExclusiveMode::Wasapi => {
                self.exclusive = true;
                self.asio = false;
            }
            ExclusiveMode::Asio => {
                self.exclusive = true;
                self.asio = true;
            }
        }
    }

    /// Returns the saved stereo channel pair `(left, right)` for `clsid`.
    #[must_use]
    pub fn asio_channel_pair(&self, clsid: &str) -> (usize, usize) {
        let key = normalize_asio_clsid(clsid);
        self.asio_profiles
            .get(&key)
            .or_else(|| {
                self.asio_profiles
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(&key))
                    .map(|(_, v)| v)
            })
            .filter(|p| p.channel_pair[0] != p.channel_pair[1])
            .map_or((0, 1), |p| (p.channel_pair[0], p.channel_pair[1]))
    }

    /// Saves the selected stereo channel pair `(left, right)` for `clsid`.
    pub fn set_asio_channel_pair(&mut self, clsid: &str, left: usize, right: usize) {
        if left == right {
            return;
        }
        let key = normalize_asio_clsid(clsid);
        if key.is_empty() {
            return;
        }
        self.asio_profiles
            .retain(|k, _| k == &key || !k.eq_ignore_ascii_case(&key));
        let profile = self.asio_profiles.entry(key).or_default();
        profile.channel_pair = [left, right];
    }

    /// Reads `settings.json` in `data_dir`; backs up corrupt files and falls
    /// back to defaults when missing or corrupt.
    pub fn load(data_dir: &Path) -> Self {
        let path = Self::path(data_dir);
        let mut settings: Self = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(parsed) => parsed,
                Err(e) => {
                    let backup = data_dir.join("settings.json.bak");
                    tracing::warn!(
                        error = %e,
                        path = %path.display(),
                        backup = %backup.display(),
                        "corrupt settings.json; backing up and resetting to defaults"
                    );
                    if let Err(copy_err) = fs::copy(&path, &backup) {
                        tracing::warn!(error = %copy_err, "failed to back up corrupt settings.json");
                    }
                    Self::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "could not read settings.json");
                Self::default()
            }
        };
        let migrate_legacy = settings.layout_version < LAYOUT_VERSION;
        if !settings.volume.is_finite() {
            settings.volume = 100.0;
        }
        settings.volume = settings.volume.clamp(0.0, 100.0);
        settings.right_panel.sanitize(migrate_legacy);
        if migrate_legacy && (settings.sidebar_width - OLD_SIDEBAR_WIDTH).abs() < 0.01 {
            settings.sidebar_width = SIDEBAR_WIDTH;
        }
        settings.sidebar_width = sidebar_width(settings.sidebar_width);
        settings.layout_version = LAYOUT_VERSION;
        settings.window.sanitize();
        settings.mini_window.sanitize();
        settings.shortcuts.merge_defaults();
        settings.audio_device = settings
            .audio_device
            .filter(|d| !d.is_empty() && d != "auto");
        settings.asio_driver = settings
            .asio_driver
            .map(|s| normalize_asio_clsid(&s))
            .filter(|s| !s.is_empty());
        let mut normalized_profiles = BTreeMap::new();
        for (clsid, mut profile) in std::mem::take(&mut settings.asio_profiles) {
            let key = normalize_asio_clsid(&clsid);
            if key.is_empty() {
                continue;
            }
            profile.sanitize();
            normalized_profiles.insert(key, profile);
        }
        settings.asio_profiles = normalized_profiles;
        settings
    }

    /// Writes atomically (temp file + rename).
    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
        let path = Self::path(data_dir);
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })
    }
}

fn normalize_asio_clsid(clsid: &str) -> String {
    clsid.trim().to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_tolerates_bad_files() {
        let dir = std::env::temp_dir().join(format!("032player-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(Settings::load(&dir), Settings::default());

        let settings = Settings {
            volume: 42.0,
            audio_device: Some("wasapi/{x}".into()),
            exclusive: true,
            asio: true,
            asio_driver: Some("{TEST-ASIO-CLSID}".into()),
            asio_profiles: BTreeMap::from([(
                "{TEST-ASIO-CLSID}".into(),
                AsioProfile {
                    channel_pair: [2, 3],
                },
            )]),
            right_panel: RightPanel {
                open: false,
                queue_tab: true,
                queue: true,
                lyrics: false,
                lyrics_first: true,
                split: 0.3,
                width: 420.0,
            },
            sidebar_width: 260.0,
            window: WindowState {
                width: 1600.0,
                height: 1000.0,
                x: Some(-1800),
                y: Some(40),
                maximized: true,
            },
            mini_window: MiniWindowState {
                x: Some(1480),
                y: Some(920),
                always_on_top: false,
                show_lyric_sub: false,
            },
            repeat: Repeat::One,
            shuffle: true,
            close_to_tray: true,
            fade_on_pause: false,
            loudness: LoudnessSettings {
                enabled: true,
                target: LoudnessTarget::Standard,
                mode: LoudnessMode::Album,
                peak_mode: PeakProtection::StrictLinear,
            },
            auto_play_similar: false,
            theme: ThemeMode::Light,
            shortcuts: crate::shortcuts::Shortcuts::default(),
            transcode: Some(api::Transcode::Mp3(320)),
            lyrics: LyricsSettings {
                translation_language: "en".into(),
                translation_mode: TranslationMode::Translated,
                auto_translate: true,
            },
            cast: CastSettings {
                room: Some(CastRoomSetting {
                    id: "RINCON_X".into(),
                    name: "客厅".into(),
                    base_url: "http://10.0.0.2:1400".into(),
                }),
                hires: CastHiRes::Flac48,
                opus: CastOpus::Flac,
                hosts: "10.0.0.2".into(),
            },
            layout_version: LAYOUT_VERSION,
        };
        settings.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), settings);

        fs::write(
            Settings::path(&dir),
            br#"{"volume": 250, "audioDevice": "auto"}"#,
        )
        .unwrap();
        let loaded = Settings::load(&dir);
        assert_eq!(loaded.volume, 100.0);
        assert_eq!(loaded.audio_device, None);
        assert_eq!(loaded.right_panel, RightPanel::default());

        fs::write(
            Settings::path(&dir),
            br#"{"rightPanel": {"split": 3, "width": 10}}"#,
        )
        .unwrap();
        let loaded = Settings::load(&dir).right_panel;
        assert_eq!((loaded.split, loaded.width), (0.85, 260.0));

        fs::write(Settings::path(&dir), br#"{"sidebarWidth": 900}"#).unwrap();
        assert_eq!(Settings::load(&dir).sidebar_width, 400.0);

        // The old defaults move to the redesign's (248 / 420); dragged
        // widths stay, and the old stacked-panel fields are ignored.
        fs::write(
            Settings::path(&dir),
            br#"{"sidebarWidth": 210, "rightPanel": {"width": 360, "split": 0.3, "lyricsFirst": true}}"#,
        )
        .unwrap();
        let loaded = Settings::load(&dir);
        assert_eq!(loaded.sidebar_width, SIDEBAR_WIDTH);
        assert_eq!(loaded.right_panel.width, 420.0);
        assert!(!loaded.right_panel.queue_tab);
        fs::write(
            Settings::path(&dir),
            br#"{"sidebarWidth": 230, "rightPanel": {"width": 500}}"#,
        )
        .unwrap();
        let loaded = Settings::load(&dir);
        assert_eq!(
            (loaded.sidebar_width, loaded.right_panel.width),
            (230.0, 500.0)
        );

        fs::write(
            Settings::path(&dir),
            br#"{"window": {"width": 100, "height": 1e9}}"#,
        )
        .unwrap();
        let w = Settings::load(&dir).window;
        assert_eq!((w.width, w.height, w.maximized), (960.0, 7680.0, false));
        assert_eq!((w.x, w.y), (None, None));

        fs::write(
            Settings::path(&dir),
            br#"{"window": {"x": -32000, "y": -32000}}"#,
        )
        .unwrap();
        let w = Settings::load(&dir).window;
        assert_eq!((w.x, w.y), (None, None));

        fs::write(Settings::path(&dir), br#"{"window": {"x": 120}}"#).unwrap();
        assert_eq!(Settings::load(&dir).window.x, None);

        // Mini-window state defaults cleanly when absent in legacy files and
        // drops partial or out-of-range coordinates.
        fs::write(Settings::path(&dir), br#"{"volume": 80}"#).unwrap();
        assert_eq!(Settings::load(&dir).mini_window, MiniWindowState::default());

        fs::write(
            Settings::path(&dir),
            br#"{"miniWindow": {"x": -32000, "y": -32000, "alwaysOnTop": false, "showLyricSub": false}}"#,
        )
        .unwrap();
        let mini = Settings::load(&dir).mini_window;
        assert_eq!(
            mini,
            MiniWindowState {
                x: None,
                y: None,
                always_on_top: false,
                show_lyric_sub: false,
            }
        );

        fs::write(Settings::path(&dir), br#"{"miniWindow": {"x": 500}}"#).unwrap();
        let mini = Settings::load(&dir).mini_window;
        assert_eq!((mini.x, mini.y), (None, None));
        assert!(mini.always_on_top);
        assert!(mini.show_lyric_sub);

        fs::write(Settings::path(&dir), b"nope").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        assert_eq!(fs::read(dir.join("settings.json.bak")).unwrap(), b"nope");

        // Once migrated (layoutVersion >= 1), explicit 210 / 360 widths are preserved.
        let custom = Settings {
            sidebar_width: OLD_SIDEBAR_WIDTH,
            right_panel: RightPanel {
                width: OLD_PANEL_WIDTH,
                ..RightPanel::default()
            },
            ..Settings::default()
        };
        custom.save(&dir).unwrap();
        let reloaded = Settings::load(&dir);
        assert_eq!(
            (reloaded.sidebar_width, reloaded.right_panel.width),
            (OLD_SIDEBAR_WIDTH, OLD_PANEL_WIDTH)
        );

        // ASIO driver CLSIDs and profile keys normalize case-insensitively without duplicates.
        fs::write(
            Settings::path(&dir),
            br#"{
                "asioDriver": " {d323b478-a475-b063-6a36-197faf1d0689} ",
                "asioProfiles": {
                    "{d323b478-a475-b063-6a36-197faf1d0689}": { "channelPair": [2, 3] }
                }
            }"#,
        )
        .unwrap();
        let mut mixed = Settings::load(&dir);
        assert_eq!(
            mixed.asio_driver.as_deref(),
            Some("{D323B478-A475-B063-6A36-197FAF1D0689}")
        );
        assert_eq!(
            mixed.asio_channel_pair("{D323B478-A475-B063-6A36-197FAF1D0689}"),
            (2, 3)
        );
        assert_eq!(
            mixed.asio_channel_pair("{d323b478-a475-b063-6a36-197faf1d0689}"),
            (2, 3)
        );
        mixed.set_asio_channel_pair("{d323b478-a475-b063-6a36-197faf1d0689}", 4, 5);
        assert_eq!(mixed.asio_profiles.len(), 1);
        assert_eq!(
            mixed.asio_channel_pair("{D323B478-A475-B063-6A36-197FAF1D0689}"),
            (4, 5)
        );

        // Turning exclusive off remembers the preferred backend (WASAPI or ASIO).
        let mut pref = Settings::default();
        assert_eq!(pref.preferred_exclusive_mode(), ExclusiveMode::Wasapi);
        pref.set_exclusive_mode(ExclusiveMode::Asio);
        assert_eq!(pref.exclusive_mode(), ExclusiveMode::Asio);
        assert_eq!(pref.preferred_exclusive_mode(), ExclusiveMode::Asio);
        pref.set_exclusive_mode(ExclusiveMode::Off);
        assert_eq!(pref.exclusive_mode(), ExclusiveMode::Off);
        assert_eq!(pref.preferred_exclusive_mode(), ExclusiveMode::Asio);
        pref.set_exclusive_mode(ExclusiveMode::Wasapi);
        assert_eq!(pref.exclusive_mode(), ExclusiveMode::Wasapi);
        assert_eq!(pref.preferred_exclusive_mode(), ExclusiveMode::Wasapi);
        pref.set_exclusive_mode(ExclusiveMode::Off);
        assert_eq!(pref.exclusive_mode(), ExclusiveMode::Off);
        assert_eq!(pref.preferred_exclusive_mode(), ExclusiveMode::Wasapi);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mini_window_geometry_reachability_expansion_and_recovery() {
        const MONITOR_1080P: MonitorRect = MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale_factor: 1.0,
        };
        const MONITOR_4K_150: MonitorRect = MonitorRect {
            x: 0,
            y: 0,
            width: 3840,
            height: 2160,
            scale_factor: 1.5,
        };
        let monitors = [MONITOR_1080P];

        assert!(MiniWindowState::anchor_reachable(1498, 910, &monitors));
        assert!(MiniWindowState::anchor_reachable(-300, 100, &monitors));
        assert!(!MiniWindowState::anchor_reachable(2400, 400, &monitors));
        assert!(!MiniWindowState::anchor_reachable(500, -40, &monitors));
        // Reject anchors obscured by the taskbar or peeking by only 1px.
        assert!(!MiniWindowState::anchor_reachable(500, 1060, &monitors));
        assert!(!MiniWindowState::anchor_reachable(500, 1020, &monitors));
        assert!(!MiniWindowState::anchor_reachable(500, -25, &monitors));
        assert!(MiniWindowState::anchor_reachable(500, 1008, &monitors));

        // Mixed-DPI multi-monitor reachability uses each candidate monitor's own DPI.
        let mixed = [
            MonitorRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
                scale_factor: 1.5,
            },
            MonitorRect {
                x: 1920,
                y: 0,
                width: 1920,
                height: 1080,
                scale_factor: 1.0,
            },
        ];
        // On a 150% monitor (606px wide), x = -380 keeps 226px visible (>= 120px).
        assert!(MiniWindowState::anchor_reachable(-380, 400, &mixed));
        // On a 100% monitor (404px wide), x = -380 only keeps 24px visible (< 80px).
        assert!(!MiniWindowState::anchor_reachable(-380, 400, &monitors));

        let dual = [
            MonitorRect {
                x: -1920,
                y: 0,
                width: 1920,
                height: 1080,
                scale_factor: 1.0,
            },
            MONITOR_1080P,
        ];
        assert!(MiniWindowState::anchor_reachable(-500, 800, &dual));

        // Default bottom-right anchor leaves taskbar clearance at 100% and 150% DPI.
        let (x, y) = MiniWindowState::default_anchor(MONITOR_1080P);
        assert_eq!((x, y), (1920 - 404 - 18, 1080 - 56 - 96 - 18));
        let (x4, y4) = MiniWindowState::default_anchor(MONITOR_4K_150);
        assert_eq!((x4, y4), (3840 - 606 - 27, 2160 - 84 - 144 - 27));

        // Upper screen opens downward; bottom-right opens upward with exact round-trip.
        let plan = MiniWindowState::plan_drawer_expansion(40, MONITOR_1080P);
        assert_eq!(
            plan,
            DrawerExpansion {
                expand_up: false,
                visual_y: 40,
                shift_y: 0,
            }
        );
        assert_eq!(
            MiniWindowState::collapsed_anchor_from_outer(1400, plan.visual_y, plan.shift_y),
            (1400, 40)
        );

        let plan = MiniWindowState::plan_drawer_expansion(y, MONITOR_1080P);
        assert_eq!(
            plan,
            DrawerExpansion {
                expand_up: true,
                visual_y: y - 274,
                shift_y: 274,
            }
        );
        assert_eq!(
            MiniWindowState::collapsed_anchor_from_outer(x, plan.visual_y, plan.shift_y),
            (x, y)
        );

        let plan4 = MiniWindowState::plan_drawer_expansion(y4, MONITOR_4K_150);
        assert_eq!(
            plan4,
            DrawerExpansion {
                expand_up: true,
                visual_y: y4 - 411,
                shift_y: 411,
            }
        );
        assert_eq!(
            MiniWindowState::collapsed_anchor_from_outer(x4, plan4.visual_y, plan4.shift_y),
            (x4, y4)
        );

        // Short display clamps upward expansion to monitor top AND round-trips
        // cleanly back to the original anchor on collapse/save (including drags).
        let short = MonitorRect {
            x: 0,
            y: 100,
            width: 1280,
            height: 360,
            scale_factor: 1.0,
        };
        let clamped = MiniWindowState::plan_drawer_expansion(250, short);
        assert_eq!(
            clamped,
            DrawerExpansion {
                expand_up: true,
                visual_y: 100,
                shift_y: 150,
            }
        );
        assert_eq!(
            MiniWindowState::collapsed_anchor_from_outer(600, clamped.visual_y, clamped.shift_y),
            (600, 250)
        );
        // Dragging the clamped expanded window by (+40, +20) shifts the restored anchor equally.
        assert_eq!(
            MiniWindowState::collapsed_anchor_from_outer(
                640,
                clamped.visual_y + 20,
                clamped.shift_y
            ),
            (640, 270)
        );

        // Off-screen or taskbar-obscured saved mini anchor falls back to bottom-right.
        assert_eq!(
            MiniWindowState::resolve_anchor(Some((300, 200)), &monitors, Some(MONITOR_1080P)),
            Some((300, 200))
        );
        assert_eq!(
            MiniWindowState::resolve_anchor(Some((3000, 200)), &monitors, Some(MONITOR_1080P)),
            Some((x, y))
        );
        assert_eq!(
            MiniWindowState::resolve_anchor(Some((500, 1060)), &monitors, Some(MONITOR_1080P)),
            Some((x, y))
        );

        // Main window reachability uses destination monitor DPI and recenters on fallback.
        assert_eq!(
            WindowState::resolve_position((100, 80), 1280.0, 800.0, &monitors, Some(MONITOR_1080P)),
            (100, 80)
        );
        assert_eq!(
            WindowState::resolve_position(
                (2500, 80),
                1280.0,
                800.0,
                &monitors,
                Some(MONITOR_1080P)
            ),
            (320, 140)
        );
        // Mixed-DPI main window: valid on 150% monitor (width 1920px at x = -1750 leaves 170px >= 150px).
        assert_eq!(
            WindowState::resolve_position((-1750, 80), 1280.0, 800.0, &mixed, Some(MONITOR_1080P)),
            (-1750, 80)
        );
        assert_eq!(
            WindowState::resolve_position(
                (-1750, 80),
                1280.0,
                800.0,
                &monitors,
                Some(MONITOR_1080P)
            ),
            (320, 140)
        );
    }
}
