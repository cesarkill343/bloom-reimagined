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

/// Shows the desktop, or brings the windows back, like Win+D. COM can't run in
/// the mouse hook, so this always works on a thread of its own.
pub fn toggle_desktop_async() {
    if crate::state::SHUTTING_DOWN.load(Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(|| unsafe {
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::{IShellDispatch4, Shell};
        let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        if let Ok(shell) =
            CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_INPROC_SERVER)
        {
            let _ = shell.ToggleDesktop();
        }
        if inited {
            CoUninitialize();
        }
    });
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
