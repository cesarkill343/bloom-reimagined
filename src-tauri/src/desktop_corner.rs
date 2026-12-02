//! The bottom-right corner that shows the desktop, which Windows draws on its
//! own taskbar and Bloom loses by replacing it. `bloom-desktop-corner` picks a
//! visible button drawn by the dock, an invisible hot corner, or neither.

use crate::types::IntRect;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use tauri::AppHandle;

/// How long the pointer has to rest in the hot corner, so passing through it
/// on the way to a scrollbar or a tray icon doesn't hide every window.
const HOT_CORNER_DWELL_MS: i64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerMode {
    Button,
    HotCorner,
    Off,
}

pub fn parse_corner_mode(raw: Option<&str>) -> CornerMode {
    match raw.map(str::trim) {
        Some("hotcorner") => CornerMode::HotCorner,
        Some("off") => CornerMode::Off,
        _ => CornerMode::Button,
    }
}

/// Whether the cursor is in the `zone_px` square at the monitor's bottom-right
/// corner. Monitor edges are exclusive, so the last pixel is `pos + size - 1`.
pub fn in_corner(
    cursor: (i32, i32),
    mon_pos: (i32, i32),
    mon_size: (i32, i32),
    zone_px: i32,
) -> bool {
    let right = mon_pos.0 + mon_size.0;
    let bottom = mon_pos.1 + mon_size.1;
    cursor.0 >= right - zone_px
        && cursor.0 < right
        && cursor.1 >= bottom - zone_px
        && cursor.1 < bottom
}

/// Times the pointer's rest in the hot corner: fires once per visit.
#[derive(Debug, Default)]
pub struct HotCornerDwell {
    entered_ms: Option<i64>,
    fired: bool,
}

impl HotCornerDwell {
    pub fn update(&mut self, inside: bool, blocked: bool, now_ms: i64) -> bool {
        if !inside {
            self.entered_ms = None;
            self.fired = false;
            return false;
        }
        if blocked {
            // Spend this visit: when the block ends the pointer is still
            // here without having been brought here.
            self.entered_ms = None;
            self.fired = true;
            return false;
        }
        if self.fired {
            return false;
        }
        let entered = *self.entered_ms.get_or_insert(now_ms);
        if now_ms - entered >= HOT_CORNER_DWELL_MS {
            self.fired = true;
            return true;
        }
        false
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum DesktopStep {
    /// Minimize these windows (top of the Z-order first) and remember them.
    Minimize(Vec<isize>),
    /// Bring these remembered windows back (top first).
    Restore(Vec<isize>),
    Nothing,
}

/// What one press of "show desktop" does. `saved` are the windows the last
/// press minimized, `open_now` the app windows on screen now, both top first.
/// With the desktop still clear, the saved windows come back. If something
/// was opened meanwhile, it is cleared away too and remembered with the rest.
pub fn plan_toggle(
    saved: &[isize],
    still_minimized: impl Fn(isize) -> bool,
    open_now: &[isize],
) -> DesktopStep {
    let waiting: Vec<isize> = saved
        .iter()
        .copied()
        .filter(|&w| still_minimized(w))
        .collect();
    if !open_now.is_empty() {
        let mut all = open_now.to_vec();
        all.extend(waiting.into_iter().filter(|w| !open_now.contains(w)));
        return DesktopStep::Minimize(all);
    }
    if waiting.is_empty() {
        DesktopStep::Nothing
    } else {
        DesktopStep::Restore(waiting)
    }
}

/// The windows the last "show desktop" minimized, top first.
static SAVED_WINDOWS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// Shows the desktop, or brings the windows back, like Win+D. Windows' own
/// `ToggleDesktop` keeps that state on the taskbar Bloom hides, so it only
/// ever shows the desktop; Bloom remembers the windows itself instead. Never
/// runs in the mouse hook: always on a thread of its own.
pub fn toggle_desktop_async() {
    if crate::state::SHUTTING_DOWN.load(Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(|| unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, IsIconic, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE,
            SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE,
        };
        let Ok(mut saved) = SAVED_WINDOWS.lock() else {
            return;
        };
        let open_now = app_windows_on_screen();
        let step = plan_toggle(
            &saved,
            |w| {
                let h = HWND(w as *mut _);
                IsWindow(Some(h)).as_bool() && IsIconic(h).as_bool()
            },
            &open_now,
        );
        match step {
            DesktopStep::Minimize(windows) => {
                for &w in &windows {
                    let h = HWND(w as *mut _);
                    if !IsIconic(h).as_bool() {
                        let _ = ShowWindow(h, SW_SHOWMINNOACTIVE);
                    }
                }
                *saved = windows;
            }
            DesktopStep::Restore(windows) => {
                // Bottom first, so each restore lands above the last and the
                // window that was in front ends up in front again.
                for &w in windows.iter().skip(1).rev() {
                    let _ = ShowWindow(HWND(w as *mut _), SW_SHOWNOACTIVATE);
                }
                let top = HWND(windows[0] as *mut _);
                let _ = ShowWindow(top, SW_RESTORE);
                if !SetForegroundWindow(top).as_bool() {
                    let _ = BringWindowToTop(top);
                }
                saved.clear();
            }
            DesktopStep::Nothing => saved.clear(),
        }
    });
}

/// App windows on screen, top of the Z-order first: what the taskbar would
/// list and Win+D would hide. Leaves out Bloom's own windows, tool windows,
/// owned popups, cloaked (other virtual desktop, suspended UWP) and minimized
/// ones, and the desktop and taskbars.
fn app_windows_on_screen() -> Vec<isize> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindow, GetWindowLongW, GetWindowTextLengthW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, GW_OWNER,
        WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam.0 as *mut Vec<isize>);
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if ex & WS_EX_TOOLWINDOW.0 != 0 || (owned && ex & WS_EX_APPWINDOW.0 == 0) {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 || GetWindowTextLengthW(hwnd) == 0 {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == std::process::id() {
            return BOOL(1);
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return BOOL(1);
        }
        out.push(hwnd.0 as isize);
        BOOL(1)
    }

    let mut found: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

#[tauri::command]
pub fn toggle_desktop() {
    toggle_desktop_async();
}

/// The dock's corner button, in the dock window's CSS pixels; `None` while it
/// isn't drawn.
static BUTTON_RECT: Mutex<Option<IntRect>> = Mutex::new(None);
static HOT_CORNER: Mutex<HotCornerDwell> = Mutex::new(HotCornerDwell {
    entered_ms: None,
    fired: false,
});

// Synchronous on purpose: async commands may land out of order, and a stale
// `null` arriving after a fresh rect would leave the button unclickable.
#[tauri::command]
pub fn update_desktop_corner_rect(rect: Option<IntRect>) {
    if let Ok(mut r) = BUTTON_RECT.lock() {
        *r = rect;
    }
}

/// A fullscreen app (a game, a video) owns the corner, and a drag that ends
/// there is aiming at something else.
pub fn hot_corner_blocked(fg_fs: bool, mouse_button_down: bool) -> bool {
    fg_fs || mouse_button_down
}

/// Without Bloom's dock the native taskbar is back, and with it Windows' own
/// show-desktop button in the same pixel: two toggles would cancel out.
pub fn effective_mode(mode: CornerMode, dock_enabled: bool) -> CornerMode {
    if dock_enabled {
        mode
    } else {
        CornerMode::Off
    }
}

pub fn mode(app: &AppHandle) -> CornerMode {
    effective_mode(
        parse_corner_mode(crate::utils::get_setting_str(app, "bloom-desktop-corner").as_deref()),
        crate::utils::dock_enabled(),
    )
}

/// Runs the hot corner from the cursor worker and the dock watchdog: only
/// reads here, the toggle itself goes to its own thread.
///
/// The position is read with `GetCursorPos` rather than taken from the caller:
/// the mouse hook reports raw points that overshoot the screen when the mouse
/// is pushed against the edge ((1932, 1087) on a 1920x1080 screen), while the
/// watchdog's point is clamped ((1919, 1079)). Mixing the two flipped the
/// dwell between inside and outside, so it fired repeatedly and the toggles
/// cancelled out.
pub fn track_hot_corner(
    mode: CornerMode,
    mon_pos: (i32, i32),
    mon_size: (i32, i32),
    scale: f64,
    fg_fs: bool,
    now_ms: i64,
) {
    let Ok(mut dwell) = HOT_CORNER.try_lock() else {
        return;
    };
    if mode != CornerMode::HotCorner {
        *dwell = HotCornerDwell::default();
        return;
    }
    let mut pt = windows::Win32::Foundation::POINT::default();
    if unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt) }.is_err() {
        return;
    }
    let inside = in_corner(
        (pt.x, pt.y),
        mon_pos,
        mon_size,
        (6.0 * scale).round() as i32,
    );
    let button_down = unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
        };
        GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0
    };
    if dwell.update(inside, hot_corner_blocked(fg_fs, button_down), now_ms) {
        toggle_desktop_async();
    }
}

/// Whether the cursor (physical pixels) is over the corner button, padded a
/// little so its edge doesn't flicker between click-through and not.
pub fn button_hit(cursor: (i32, i32), win_pos: (i32, i32), scale: f64) -> bool {
    let Some(r) = BUTTON_RECT.try_lock().ok().and_then(|g| *g) else {
        return false;
    };
    let pad = (4.0 * scale) as i32;
    let x = win_pos.0 + (r.x as f64 * scale) as i32 - pad;
    let y = win_pos.1 + (r.y as f64 * scale) as i32 - pad;
    let w = (r.width as f64 * scale) as i32 + pad * 2;
    let h = (r.height as f64 * scale) as i32 + pad * 2;
    cursor.0 >= x && cursor.0 <= x + w && cursor.1 >= y && cursor.1 <= y + h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_defaults_to_button() {
        assert_eq!(parse_corner_mode(None), CornerMode::Button);
        assert_eq!(parse_corner_mode(Some("hotcorner")), CornerMode::HotCorner);
        assert_eq!(parse_corner_mode(Some("off")), CornerMode::Off);
        assert_eq!(parse_corner_mode(Some("nonsense")), CornerMode::Button);
    }

    #[test]
    fn corner_on_offset_monitor() {
        // A 2560x1440 monitor to the right of a 1920-wide one.
        assert!(in_corner((4479, 1439), (1920, 0), (2560, 1440), 6));
        assert!(in_corner((4474, 1434), (1920, 0), (2560, 1440), 6));
        assert!(!in_corner((4473, 1439), (1920, 0), (2560, 1440), 6));
        assert!(!in_corner((1919, 1079), (1920, 0), (2560, 1440), 6));
    }

    #[test]
    fn dwell_fires_once_after_300ms() {
        let mut d = HotCornerDwell::default();
        assert!(!d.update(true, false, 0));
        assert!(!d.update(true, false, 299));
        assert!(d.update(true, false, 300));
        assert!(!d.update(true, false, 900));
        assert!(!d.update(false, false, 950));
        assert!(!d.update(true, false, 1000));
        assert!(d.update(true, false, 1300));
    }

    #[test]
    fn blocked_visit_never_fires_until_reentry() {
        // A game exits, or a drag is released, with the pointer resting in the
        // corner: nothing happens until the pointer leaves and comes back.
        let mut d = HotCornerDwell::default();
        assert!(!d.update(true, false, 0));
        assert!(!d.update(true, true, 250));
        assert!(!d.update(true, false, 400));
        assert!(!d.update(true, false, 2000));
        assert!(!d.update(false, false, 2100));
        assert!(!d.update(true, false, 2200));
        assert!(d.update(true, false, 2500));
    }

    #[test]
    fn desktop_shown_then_restored_in_order() {
        // Nothing saved: the open windows (top first) are minimized and saved.
        assert_eq!(
            plan_toggle(&[], |_| false, &[3, 1, 2]),
            DesktopStep::Minimize(vec![3, 1, 2])
        );
        // Desktop still clear: the saved windows still minimized come back.
        assert_eq!(
            plan_toggle(&[3, 1, 2], |w| w != 1, &[]),
            DesktopStep::Restore(vec![3, 2])
        );
    }

    #[test]
    fn a_window_opened_meanwhile_is_cleared_too() {
        // Back on the desktop the user opened 9: the corner clears it as well,
        // and the next visit brings back 9 and the older windows.
        assert_eq!(
            plan_toggle(&[3, 2], |_| true, &[9]),
            DesktopStep::Minimize(vec![9, 3, 2])
        );
    }

    #[test]
    fn nothing_open_and_nothing_saved_does_nothing() {
        assert_eq!(plan_toggle(&[], |_| true, &[]), DesktopStep::Nothing);
        assert_eq!(plan_toggle(&[4], |_| false, &[]), DesktopStep::Nothing);
    }

    #[test]
    fn dock_disabled_turns_the_corner_off() {
        assert_eq!(
            effective_mode(CornerMode::HotCorner, false),
            CornerMode::Off
        );
        assert_eq!(effective_mode(CornerMode::Button, false), CornerMode::Off);
        assert_eq!(
            effective_mode(CornerMode::HotCorner, true),
            CornerMode::HotCorner
        );
    }

    #[test]
    fn blocked_when_fullscreen_or_dragging() {
        assert!(hot_corner_blocked(true, false));
        assert!(hot_corner_blocked(false, true));
        assert!(!hot_corner_blocked(false, false));
    }
}
