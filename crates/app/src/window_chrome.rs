//! Frameless window chrome controls, focus/maximize tracking, compact mini-player
//! geometry/always-on-top transitions, and safe Windows 11 DWM border/corner
//! synchronization via `winit` (zero `unsafe`).

use std::cell::RefCell;
use std::time::{Duration, Instant};

use client_core::{
    MINI_COLLAPSED_HEIGHT_LOGICAL, MINI_EXPANDED_HEIGHT_LOGICAL, MINI_WIDTH_LOGICAL,
    MiniWindowState, MonitorRect, ThemeMode, WindowState,
};
use slint::ComponentHandle;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};

use crate::AppWindow;

const MAIN_MIN_WIDTH_LOGICAL: f32 = 960.0;
const MAIN_MIN_HEIGHT_LOGICAL: f32 = 600.0;
/// Upper bound for holding a pending main-window restore guard if the window
/// manager never confirms the requested size/maximize transition.
const RESTORE_GUARD_TIMEOUT: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, Debug)]
struct PendingMiniEnter {
    generation: u64,
    anchor: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug)]
struct PendingMainRestore {
    target: WindowState,
    target_monitor: Option<MonitorRect>,
    deadline: Instant,
}

#[derive(Default)]
struct ChromeState {
    generation: u64,
    /// Exact vertical offset (`anchor_y - visual_y`, physical px) applied when
    /// expanding the mini drawer upward. Restored on collapse or anchor save.
    drawer_shift_y: i32,
    /// Monitor on which the main window was maximized prior to entering mini
    /// mode (may differ from the saved normal-window coordinates).
    maximized_monitor: Option<MonitorRect>,
    pending_enter_mini: Option<PendingMiniEnter>,
    pending_exit_main: Option<PendingMainRestore>,
}

thread_local! {
    static CHROME_STATE: RefCell<ChromeState> = RefCell::new(ChromeState::default());
}

fn monitor_rect(m: &winit::monitor::MonitorHandle) -> MonitorRect {
    let pos = m.position();
    let size = m.size();
    #[allow(clippy::cast_possible_truncation)]
    let scale_factor = m.scale_factor() as f32;
    MonitorRect {
        x: pos.x,
        y: pos.y,
        width: i32::try_from(size.width).unwrap_or(i32::MAX),
        height: i32::try_from(size.height).unwrap_or(i32::MAX),
        scale_factor,
    }
}

fn scaled_px(logical: f32, scale: f32) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    let px = (logical * scale.max(1.0)).round() as i32;
    px
}

fn find_matching_monitor(target: MonitorRect, monitors: &[MonitorRect]) -> Option<MonitorRect> {
    monitors
        .iter()
        .copied()
        .find(|m| {
            m.x == target.x
                && m.y == target.y
                && m.width == target.width
                && m.height == target.height
        })
        .or_else(|| {
            // Fallback: monitor still containing the center of the previous monitor.
            let cx = target.x + target.width / 2;
            let cy = target.y + target.height / 2;
            monitors
                .iter()
                .copied()
                .find(|m| cx >= m.x && cx < m.x + m.width && cy >= m.y && cy < m.y + m.height)
        })
}

/// Returns true while a main-window restoration from mini mode is still in
/// flight so `Ui::record_window` does not overwrite the authoritative saved
/// `WindowState` with transient bounds or an unconfirmed maximize flag.
pub fn is_restoring_main() -> bool {
    CHROME_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if let Some(pending) = state.pending_exit_main {
            if Instant::now() < pending.deadline {
                return true;
            }
            state.pending_exit_main = None;
        }
        false
    })
}

/// Builds the Slint backend selector with pre-creation window attributes so
/// Windows 11 applies rounded corners, shadow, and theme-matched border color
/// before the first frame paints.
pub fn backend_selector(theme: ThemeMode, maximized: bool) -> slint::BackendSelector {
    #[cfg(windows)]
    {
        use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
        let initial_border = match theme {
            ThemeMode::Dark if !maximized => Some(windows_border_color(true, true)),
            ThemeMode::Light if !maximized => Some(windows_border_color(false, true)),
            // For System theme (unknown before creation) or maximized windows,
            // defer coloring until `install` reads the live OS theme and state.
            _ => None,
        };
        let corners = if maximized {
            CornerPreference::DoNotRound
        } else {
            CornerPreference::Round
        };
        slint::BackendSelector::new().with_winit_window_attributes_hook(move |attrs| {
            let attrs = attrs
                .with_corner_preference(corners)
                .with_undecorated_shadow(!maximized);
            match initial_border {
                Some(color) => attrs.with_border_color(Some(color)),
                None => attrs,
            }
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (theme, maximized);
        slint::BackendSelector::new()
    }
}

/// Wires custom title bar actions and observes native winit window events.
/// Call after `window.show()`.
pub fn install(window: &AppWindow) {
    #[cfg(target_os = "macos")]
    window.set_disable_client_resize(true);

    let weak = window.as_weak();
    window.on_window_drag(move || {
        if let Some(w) = weak.upgrade() {
            w.window().with_winit_window(|win| {
                if w.get_mini_mode() && !win.is_maximized() {
                    CHROME_STATE.with(|cell| cell.borrow_mut().pending_enter_mini = None);
                }
                let _ = win.drag_window();
            });
        }
    });

    let weak = window.as_weak();
    window.on_window_minimize(move || {
        if let Some(w) = weak.upgrade() {
            // On Windows we suppress minimized `Resized` events, which can
            // leave Slint's cached `minimized` flag stale; invoke `winit`
            // directly there. On Linux/Wayland (`is_minimized() == None`),
            // keep using Slint's setter so its cached fallback state updates.
            #[cfg(windows)]
            if w.window()
                .with_winit_window(|win| win.set_minimized(true))
                .is_some()
            {
                return;
            }
            w.window().set_minimized(true);
        }
    });

    let weak = window.as_weak();
    window.on_window_toggle_maximize(move || {
        if let Some(w) = weak.upgrade() {
            if w.get_mini_mode() {
                return;
            }
            // Read the confirmed maximized state and request a toggle without
            // optimistically flipping the UI icon before the WM confirms it.
            let next = !w.get_window_maximized();
            w.window().set_maximized(next);
            sync(&w);
        }
    });

    let weak = window.as_weak();
    window.on_window_close(move || {
        if let Some(w) = weak.upgrade() {
            crate::system::close_or_hide(&w);
        }
    });

    let weak = window.as_weak();
    window
        .window()
        .on_winit_window_event(move |slint_win, event| {
            if let Some(w) = weak.upgrade() {
                match event {
                    winit::event::WindowEvent::Focused(focused) => {
                        if w.get_window_active() != *focused {
                            w.set_window_active(*focused);
                        }
                        slint_win.with_winit_window(|win| sync_from_winit(win, &w, None));
                    }
                    winit::event::WindowEvent::Resized(_) => {
                        #[cfg(windows)]
                        if is_winit_minimized(slint_win) {
                            return EventResult::PreventDefault;
                        }
                        #[cfg(windows)]
                        sync_scale_factor_if_needed(slint_win);
                        slint_win.with_winit_window(|win| {
                            reconcile_transitions_on_resize(win, &w);
                            if sync_maximized_state(win, &w) {
                                apply_platform_chrome(win, &w, None);
                            }
                        });
                    }
                    winit::event::WindowEvent::ScaleFactorChanged { .. } => {
                        #[cfg(windows)]
                        if is_winit_minimized(slint_win) {
                            return EventResult::PreventDefault;
                        }
                        slint_win.with_winit_window(|win| {
                            if sync_maximized_state(win, &w) {
                                apply_platform_chrome(win, &w, None);
                            }
                        });
                    }
                    winit::event::WindowEvent::ThemeChanged(theme) => {
                        slint_win
                            .with_winit_window(|win| apply_platform_chrome(win, &w, Some(*theme)));
                    }
                    _ => {}
                }
            }
            EventResult::Propagate
        });

    sync(window);
}

fn current_mini_height(w: &AppWindow) -> f32 {
    if w.get_mini_drawer() != 0 {
        MINI_EXPANDED_HEIGHT_LOGICAL
    } else {
        MINI_COLLAPSED_HEIGHT_LOGICAL
    }
}

fn reconcile_transitions_on_resize(win: &winit::window::Window, w: &AppWindow) {
    if w.get_mini_mode() {
        let pending = CHROME_STATE.with(|cell| {
            let state = cell.borrow();
            state.pending_enter_mini.map(|p| (p, state.drawer_shift_y))
        });
        if let Some((pending, shift_y)) = pending
            && !win.is_maximized()
        {
            let target_h = current_mini_height(w);
            let logical = win.inner_size().to_logical::<f32>(win.scale_factor());
            let settled = (logical.width - MINI_WIDTH_LOGICAL).abs() <= 2.0
                && (logical.height - target_h).abs() <= 2.0;
            if settled {
                CHROME_STATE.with(|cell| {
                    let mut state = cell.borrow_mut();
                    if state
                        .pending_enter_mini
                        .is_some_and(|p| p.generation == pending.generation)
                    {
                        state.pending_enter_mini = None;
                    }
                });
            } else {
                let target_pos = pending.anchor.map(|(x, y)| (x, y - shift_y));
                apply_mini_bounds(win, w, target_h, target_pos, w.get_mini_pinned());
            }
        }
        return;
    }

    CHROME_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if let Some(pending) = state.pending_exit_main {
            let logical = win.inner_size().to_logical::<f32>(win.scale_factor());
            let confirmed = if pending.target.maximized {
                win.is_maximized()
            } else {
                logical.width >= MAIN_MIN_WIDTH_LOGICAL - 1.0
                    && logical.height >= MAIN_MIN_HEIGHT_LOGICAL - 1.0
            };
            if confirmed || Instant::now() >= pending.deadline {
                state.pending_exit_main = None;
            }
        }
    });
}

/// Switches the main window in-place into the fixed-width Option A1 mini-player.
/// Returns the resolved [`MiniWindowState`] (with initial anchor populated).
pub fn enter_mini_mode(window: &AppWindow, mut saved: MiniWindowState) -> MiniWindowState {
    saved.sanitize();
    let (generation, inherited_max_monitor) = CHROME_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.generation = state.generation.wrapping_add(1);
        state.drawer_shift_y = 0;
        let inherited = state
            .pending_exit_main
            .take()
            .and_then(|p| p.target.maximized.then_some(p.target_monitor).flatten());
        state.pending_enter_mini = None;
        (state.generation, inherited)
    });

    window.set_mini_drawer(0);
    window.set_mini_expand_up(false);
    window.set_mini_pinned(saved.always_on_top);
    window.set_mini_lyric_sub(saved.show_lyric_sub);
    window.set_mini_mode(true);

    let pinned = saved.always_on_top;
    let saved_pos = saved.x.zip(saved.y);
    let mut resolved_anchor = saved_pos;
    let mut was_maximized = false;
    let mut captured_max_monitor = inherited_max_monitor;

    window.window().with_winit_window(|win| {
        was_maximized = win.is_maximized();
        if was_maximized {
            captured_max_monitor = win
                .current_monitor()
                .map(|m| monitor_rect(&m))
                .or(captured_max_monitor);
            win.set_maximized(false);
            window.set_window_maximized(false);
        }
        let monitors: Vec<MonitorRect> =
            win.available_monitors().map(|m| monitor_rect(&m)).collect();
        let fallback = win
            .current_monitor()
            .or_else(|| win.primary_monitor())
            .map(|m| monitor_rect(&m));
        resolved_anchor = MiniWindowState::resolve_anchor(saved_pos, &monitors, fallback);
        apply_mini_bounds(
            win,
            window,
            MINI_COLLAPSED_HEIGHT_LOGICAL,
            resolved_anchor,
            pinned,
        );
    });

    CHROME_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if state.generation == generation {
            state.maximized_monitor = captured_max_monitor;
            if was_maximized {
                state.pending_enter_mini = Some(PendingMiniEnter {
                    generation,
                    anchor: resolved_anchor,
                });
            }
        }
    });

    if let Some((x, y)) = resolved_anchor {
        saved.x = Some(x);
        saved.y = Some(y);
    }

    // Reconcile mini bounds once the event loop processes the unmaximize request.
    // Preserves any drawer opened in the meantime and ignores stale callbacks.
    if was_maximized {
        let weak = window.as_weak();
        let _ = slint::invoke_from_event_loop(move || {
            let pending = CHROME_STATE.with(|cell| {
                let state = cell.borrow();
                if state.generation != generation {
                    return None;
                }
                state
                    .pending_enter_mini
                    .map(|p| (p.anchor, state.drawer_shift_y))
            });
            if let (Some(w), Some((anchor, shift_y))) = (weak.upgrade(), pending)
                && w.get_mini_mode()
            {
                let target_h = current_mini_height(&w);
                let target_pos = anchor.map(|(x, y)| (x, y - shift_y));
                w.window().with_winit_window(|win| {
                    if !win.is_maximized() {
                        let logical = win.inner_size().to_logical::<f32>(win.scale_factor());
                        let settled = (logical.width - MINI_WIDTH_LOGICAL).abs() <= 2.0
                            && (logical.height - target_h).abs() <= 2.0;
                        if settled {
                            CHROME_STATE.with(|cell| {
                                let mut state = cell.borrow_mut();
                                if state
                                    .pending_enter_mini
                                    .is_some_and(|p| p.generation == generation)
                                {
                                    state.pending_enter_mini = None;
                                }
                            });
                        } else {
                            apply_mini_bounds(win, &w, target_h, target_pos, w.get_mini_pinned());
                        }
                    }
                });
            }
        });
    }

    saved
}

/// Restores the full main window from mini-player mode, reapplying its saved
/// size, position, maximize monitor/flag, and normal window z-level.
pub fn exit_mini_mode(window: &AppWindow, mut main_state: WindowState) {
    main_state.sanitize();
    let (generation, saved_max_monitor) = CHROME_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.generation = state.generation.wrapping_add(1);
        state.drawer_shift_y = 0;
        state.pending_enter_mini = None;
        let max_mon = state.maximized_monitor.take();
        state.pending_exit_main = Some(PendingMainRestore {
            target: main_state,
            target_monitor: max_mon,
            deadline: Instant::now() + RESTORE_GUARD_TIMEOUT,
        });
        (state.generation, max_mon)
    });

    window.set_mini_drawer(0);
    window.set_mini_expand_up(false);
    window.set_mini_mode(false);

    let mut applied_winit = false;
    window.window().with_winit_window(|win| {
        applied_winit = true;
        win.set_window_level(winit::window::WindowLevel::Normal);
        win.set_resizable(true);
        win.set_min_inner_size(Some(winit::dpi::LogicalSize::new(
            MAIN_MIN_WIDTH_LOGICAL,
            MAIN_MIN_HEIGHT_LOGICAL,
        )));
        win.set_max_inner_size::<winit::dpi::LogicalSize<f32>>(None);

        let target_size = winit::dpi::LogicalSize::new(main_state.width, main_state.height);
        let _ = win.request_inner_size(target_size);
        window
            .window()
            .set_size(slint::LogicalSize::new(main_state.width, main_state.height));

        let monitors: Vec<MonitorRect> =
            win.available_monitors().map(|m| monitor_rect(&m)).collect();
        let fallback = win
            .primary_monitor()
            .or_else(|| win.current_monitor())
            .map(|m| monitor_rect(&m));

        // When restoring a maximized window, place it onto the monitor where it
        // was maximized (which may differ from its saved normal-window bounds).
        if main_state.maximized
            && let Some(max_mon) =
                saved_max_monitor.and_then(|m| find_matching_monitor(m, &monitors))
        {
            let scale = max_mon.effective_scale();
            let w_px = scaled_px(main_state.width, scale);
            let h_px = scaled_px(main_state.height, scale);
            let cx = max_mon.x + (max_mon.width - w_px).max(0) / 2;
            let cy = max_mon.y + (max_mon.height - h_px).max(0) / 2;
            win.set_outer_position(winit::dpi::PhysicalPosition::new(cx, cy));
        } else if let Some((x, y)) = main_state.x.zip(main_state.y) {
            let (rx, ry) = WindowState::resolve_position(
                (x, y),
                main_state.width,
                main_state.height,
                &monitors,
                fallback,
            );
            win.set_outer_position(winit::dpi::PhysicalPosition::new(rx, ry));
        }

        apply_platform_chrome(win, window, None);
    });

    if !applied_winit {
        window
            .window()
            .set_size(slint::LogicalSize::new(main_state.width, main_state.height));
        CHROME_STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            if state.generation == generation {
                state.pending_exit_main = None;
            }
        });
    }

    if main_state.maximized {
        let weak = window.as_weak();
        let _ = slint::invoke_from_event_loop(move || {
            let still_current = CHROME_STATE.with(|cell| cell.borrow().generation == generation);
            if still_current
                && let Some(w) = weak.upgrade()
                && !w.get_mini_mode()
            {
                w.window().set_maximized(true);
                sync(&w);
            }
        });
    }
}

/// Expands, switches, or collapses the mini-player lyrics/queue drawer (`0` =
/// collapsed, `1` = lyrics, `2` = queue), automatically growing upward above
/// the top bar when near the bottom edge of the monitor.
pub fn set_mini_drawer(window: &AppWindow, tab: i32) {
    if !window.get_mini_mode() {
        return;
    }
    let tab = if (0..=2).contains(&tab) { tab } else { 0 };
    let prev = window.get_mini_drawer();
    if prev == tab {
        return;
    }
    // Switching tabs while the drawer is already open keeps size and position fixed.
    if prev != 0 && tab != 0 {
        window.set_mini_drawer(tab);
        return;
    }

    let mut handled_winit = false;
    window.window().with_winit_window(|win| {
        handled_winit = true;
        let outer = win.outer_position().ok();
        let monitor = win
            .current_monitor()
            .or_else(|| win.primary_monitor())
            .map(|m| monitor_rect(&m));

        if tab != 0 {
            let plan = match (outer, monitor) {
                (Some(pos), Some(m)) => MiniWindowState::plan_drawer_expansion(pos.y, m),
                _ => client_core::DrawerExpansion {
                    expand_up: false,
                    visual_y: 0,
                    shift_y: 0,
                },
            };
            CHROME_STATE.with(|cell| cell.borrow_mut().drawer_shift_y = plan.shift_y);
            window.set_mini_expand_up(plan.expand_up);
            window.set_mini_drawer(tab);
            let target_pos = plan
                .expand_up
                .then(|| outer.map(|p| (p.x, plan.visual_y)))
                .flatten();
            apply_mini_bounds(
                win,
                window,
                MINI_EXPANDED_HEIGHT_LOGICAL,
                target_pos,
                window.get_mini_pinned(),
            );
        } else {
            let shift_y = CHROME_STATE.with(|cell| {
                let mut state = cell.borrow_mut();
                std::mem::take(&mut state.drawer_shift_y)
            });
            window.set_mini_drawer(0);
            window.set_mini_expand_up(false);
            let target_pos = (shift_y != 0)
                .then(|| {
                    outer.map(|p| MiniWindowState::collapsed_anchor_from_outer(p.x, p.y, shift_y))
                })
                .flatten();
            apply_mini_bounds(
                win,
                window,
                MINI_COLLAPSED_HEIGHT_LOGICAL,
                target_pos,
                window.get_mini_pinned(),
            );
        }
    });

    if !handled_winit {
        if tab == 0 {
            CHROME_STATE.with(|cell| cell.borrow_mut().drawer_shift_y = 0);
            window.set_mini_expand_up(false);
        }
        window.set_mini_drawer(tab);
    }
}

/// Applies the always-on-top level while in mini-player mode.
pub fn set_mini_always_on_top(window: &AppWindow, pinned: bool) {
    if !window.get_mini_mode() {
        return;
    }
    window.window().with_winit_window(|win| {
        win.set_window_level(if pinned {
            winit::window::WindowLevel::AlwaysOnTop
        } else {
            winit::window::WindowLevel::Normal
        });
    });
}

/// Returns the current collapsed 96px mini-bar anchor `(x, y)` in physical pixels
/// while the mini-player is visible and not minimized.
pub fn current_mini_anchor(window: &AppWindow) -> Option<(i32, i32)> {
    if !window.get_mini_mode() || !window.window().is_visible() || is_minimized(window) {
        return None;
    }
    let shift_y = if window.get_mini_drawer() != 0 {
        CHROME_STATE.with(|cell| cell.borrow().drawer_shift_y)
    } else {
        0
    };
    window
        .window()
        .with_winit_window(|win| {
            let pos = win.outer_position().ok()?;
            Some(MiniWindowState::collapsed_anchor_from_outer(
                pos.x, pos.y, shift_y,
            ))
        })
        .flatten()
        .or_else(|| {
            let pos = window.window().position();
            Some(MiniWindowState::collapsed_anchor_from_outer(
                pos.x, pos.y, shift_y,
            ))
        })
}

fn apply_mini_bounds(
    win: &winit::window::Window,
    app: &AppWindow,
    height_logical: f32,
    outer_pos: Option<(i32, i32)>,
    pinned: bool,
) {
    let size = winit::dpi::LogicalSize::new(MINI_WIDTH_LOGICAL, height_logical);
    win.set_resizable(false);
    win.set_min_inner_size(Some(size));
    win.set_max_inner_size(Some(size));
    let _ = win.request_inner_size(size);
    app.window()
        .set_size(slint::LogicalSize::new(MINI_WIDTH_LOGICAL, height_logical));
    if let Some((x, y)) = outer_pos {
        win.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
    }
    win.set_window_level(if pinned {
        winit::window::WindowLevel::AlwaysOnTop
    } else {
        winit::window::WindowLevel::Normal
    });
    apply_platform_chrome(win, app, None);
}

/// Synchronizes Slint maximize state and platform DWM frame attributes with
/// the current theme, focus, and confirmed window maximize state.
pub fn sync(window: &AppWindow) {
    let weak = window.as_weak();
    window.window().with_winit_window(|win| {
        if let Some(w) = weak.upgrade() {
            sync_from_winit(win, &w, None);
        }
    });
}

/// Returns whether the window is currently minimized, preferring the live
/// native `winit` state (`IsIconic` on Windows) so callers stay accurate even
/// when minimized `Resized` events are prevented before Slint updates its
/// cached state.
pub fn is_minimized(window: &AppWindow) -> bool {
    let win = window.window();
    win.with_winit_window(|w| w.is_minimized())
        .flatten()
        .unwrap_or_else(|| win.is_minimized())
}

/// Requests OS focus for the window (used by tray / second-instance activation)
/// and refreshes synchronized chrome state.
pub fn focus_and_sync(window: &AppWindow) {
    let weak = window.as_weak();
    window.window().with_winit_window(|win| {
        if win.is_minimized().unwrap_or(false) {
            win.set_minimized(false);
        }
        win.focus_window();
        if let Some(w) = weak.upgrade() {
            if w.get_mini_mode() {
                win.set_window_level(if w.get_mini_pinned() {
                    winit::window::WindowLevel::AlwaysOnTop
                } else {
                    winit::window::WindowLevel::Normal
                });
            }
            sync_from_winit(win, &w, None);
        }
    });
}

#[cfg(windows)]
fn is_winit_minimized(slint_win: &slint::Window) -> bool {
    slint_win
        .with_winit_window(|win| win.is_minimized().unwrap_or(false))
        .unwrap_or(false)
}

/// Re-applies the restored monitor's live scale factor if a
/// `ScaleFactorChanged` event was suppressed while the window was minimized.
/// Reads `current_monitor().scale_factor()` (live `MonitorFromWindow` +
/// `GetDpiForMonitor`) rather than `win.scale_factor()`, because `winit`'s
/// cached field can still hold the minimized off-screen DPI if `Resized`
/// arrives before the restore `WM_DPICHANGED`.
#[cfg(windows)]
fn sync_scale_factor_if_needed(slint_win: &slint::Window) {
    if std::env::var_os("SLINT_SCALE_FACTOR").is_some() {
        return;
    }
    #[allow(clippy::cast_possible_truncation)]
    let live_scale = slint_win
        .with_winit_window(|win| win.current_monitor().map(|m| m.scale_factor() as f32))
        .flatten();
    if let Some(scale_factor) = live_scale
        && scale_factor > 0.0
        && (scale_factor - slint_win.scale_factor()).abs() >= f32::EPSILON
    {
        let _ = slint_win.dispatch_event_with_result(
            slint::platform::WindowEvent::ScaleFactorChanged { scale_factor },
        );
    }
}

/// Updates `window-maximized` from `winit` only while the window is not
/// minimized (`winit::Window::is_maximized` returns `false` while minimized).
/// Returns `true` when the maximized state changed.
fn sync_maximized_state(win: &winit::window::Window, app: &AppWindow) -> bool {
    if app.get_mini_mode() {
        if app.get_window_maximized() {
            app.set_window_maximized(false);
            return true;
        }
        return false;
    }
    if win.is_minimized().unwrap_or(false) {
        return false;
    }
    let maximized = win.is_maximized();
    if app.get_window_maximized() != maximized {
        app.set_window_maximized(maximized);
        if maximized {
            win.set_cursor(winit::window::CursorIcon::Default);
        }
        return true;
    }
    false
}

fn sync_from_winit(
    win: &winit::window::Window,
    app: &AppWindow,
    system_theme: Option<winit::window::Theme>,
) {
    let _ = sync_maximized_state(win, app);
    apply_platform_chrome(win, app, system_theme);
}

#[cfg(windows)]
fn windows_border_color(dark: bool, active: bool) -> winit::platform::windows::Color {
    use winit::platform::windows::Color;
    // Matches `Theme.border` (`win-border`) and `Theme.win-border-inactive` in `theme.slint`.
    match (dark, active) {
        (true, true) => Color::from_rgb(0x25, 0x25, 0x2e),
        (true, false) => Color::from_rgb(0x1d, 0x1d, 0x25),
        (false, true) => Color::from_rgb(0xde, 0xde, 0xe5),
        (false, false) => Color::from_rgb(0xe6, 0xe6, 0xed),
    }
}

/// Returns whether the effective UI theme is currently dark.
#[cfg(windows)]
pub fn is_dark(app: &AppWindow) -> bool {
    match app.get_theme_mode() {
        1 => true,
        2 => false,
        _ => app
            .window()
            .with_winit_window(|win| win.theme() != Some(winit::window::Theme::Light))
            .unwrap_or(true),
    }
}

#[cfg(windows)]
fn apply_platform_chrome(
    win: &winit::window::Window,
    app: &AppWindow,
    system_theme: Option<winit::window::Theme>,
) {
    use winit::platform::windows::{CornerPreference, WindowExtWindows};
    let dark = match app.get_theme_mode() {
        1 => true,
        2 => false,
        _ => system_theme.or_else(|| win.theme()) != Some(winit::window::Theme::Light),
    };
    let maximized = !app.get_mini_mode() && app.get_window_maximized();
    if maximized {
        win.set_corner_preference(CornerPreference::DoNotRound);
        win.set_undecorated_shadow(false);
        win.set_border_color(None);
    } else {
        win.set_corner_preference(CornerPreference::Round);
        win.set_undecorated_shadow(true);
        win.set_border_color(Some(windows_border_color(dark, app.get_window_active())));
    }
    crate::system::sync_tray_theme(dark);
}

#[cfg(not(windows))]
fn apply_platform_chrome(
    _win: &winit::window::Window,
    _app: &AppWindow,
    _system_theme: Option<winit::window::Theme>,
) {
}
