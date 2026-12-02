//! Read-only discovery of live notification icons. Registry entries are only
//! candidates: Shell_NotifyIconGetRect must confirm each icon before it is used.
use serde::Serialize;
use std::collections::HashMap;
use windows::core::{w, Interface, BOOL, GUID, PCWSTR};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    System::{Com::*, Registry::*},
    UI::{Accessibility::*, Shell::*, WindowsAndMessaging::*},
};

#[derive(Clone, Serialize)]
pub struct TrayApp {
    pub name: String,
    pub path: String,
    pub tray_ids: Vec<String>,
    pub window_handles: Vec<isize>,
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

unsafe fn open_key(parent: HKEY, name: &str) -> Option<Key> {
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut key = HKEY::default();
    RegOpenKeyExW(parent, PCWSTR(name.as_ptr()), Some(0), KEY_READ, &mut key)
        .ok()
        .ok()?;
    Some(Key(key))
}

unsafe fn value(key: HKEY, name: &str, expected: REG_VALUE_TYPE) -> Option<Vec<u8>> {
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0;
    RegQueryValueExW(
        key,
        PCWSTR(name.as_ptr()),
        None,
        Some(&mut kind),
        None,
        Some(&mut size),
    )
    .ok()
    .ok()?;
    if kind != expected || size > 65536 {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    RegQueryValueExW(
        key,
        PCWSTR(name.as_ptr()),
        None,
        Some(&mut kind),
        Some(bytes.as_mut_ptr()),
        Some(&mut size),
    )
    .ok()
    .ok()?;
    if kind != expected {
        return None;
    }
    bytes.truncate(size as usize);
    Some(bytes)
}

unsafe fn string(key: HKEY, name: &str) -> Option<String> {
    let bytes = value(key, name, REG_SZ)?;
    let chars: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .take_while(|c| *c != 0)
        .collect();
    String::from_utf16(&chars).ok()
}

fn parse_guid(text: &str) -> Option<GUID> {
    GUID::try_from(text.trim_start_matches('{').trim_end_matches('}')).ok()
}

/// Resolves a shell path that starts with a known-folder GUID
/// (`{7C5A40EF-…}\Steam\steam.exe`) to a file-system path. The notification
/// area settings and the AppsFolder parsing names of classic programs use
/// this form; other paths are returned unchanged.
pub(crate) unsafe fn resolve_path(path: &str) -> Option<String> {
    if !path.starts_with('{') {
        return Some(path.to_owned());
    }
    let end = path.find('}')?;
    let id = parse_guid(&path[..=end])?;
    let folder = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
    let base = folder.to_string().ok();
    CoTaskMemFree(Some(folder.0 as _));
    Some(format!("{}{}", base?, &path[end + 1..]))
}

struct Icon {
    key: String,
    path: String,
    identifier: NOTIFYICONIDENTIFIER,
    promoted: bool,
}

// Explorer owns system notification icons such as Bluetooth. They share
// explorer.exe with File Explorer windows but are not File Explorer app actions.
fn is_explorer_hosted_icon(path: &str) -> bool {
    std::path::Path::new(path)
        .file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("explorer.exe"))
}

/// The overflow chevron ("Show hidden icons"). Its name is localized, so it is
/// identified by AutomationId and class: the other system buttons sharing the
/// `SystemTrayIcon` id (network, volume, clock) use different classes.
fn is_overflow_chevron(automation_id: &str, class_name: &str) -> bool {
    automation_id == "SystemTrayIcon" && class_name == "SystemTray.NormalButton"
}

/// Buttons in the taskbar's notification area that can belong to an app.
/// Windows 11 26H2 exposes app icons as `NotifyItemIcon`; older builds used
/// `SystemTrayIcon` for every button. The caller still requires exactly one
/// button at the icon's own rectangle.
fn is_tray_button_id(automation_id: &str) -> bool {
    automation_id == "NotifyItemIcon" || automation_id == "SystemTrayIcon"
}

unsafe extern "system" fn collect_window(hwnd: HWND, param: LPARAM) -> windows::core::BOOL {
    let windows = &mut *(param.0 as *mut Vec<(isize, String)>);
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if let Some(path) = crate::commands::process_image_path(pid) {
        windows.push((hwnd.0 as isize, path));
    }
    true.into()
}

unsafe fn process_windows() -> Vec<(isize, String)> {
    let mut windows = Vec::new();
    let param = LPARAM(&mut windows as *mut Vec<(isize, String)> as isize);
    let _ = EnumWindows(Some(collect_window), param);
    // Some apps own their notification icon through a message-only window.
    let mut previous = None;
    while let Ok(hwnd) = FindWindowExW(Some(HWND_MESSAGE), previous, PCWSTR::null(), PCWSTR::null())
    {
        let _ = collect_window(hwnd, param);
        previous = Some(hwnd);
    }
    windows
}

unsafe fn live_icons(windows: &[(isize, String)], include_own: bool) -> Vec<Icon> {
    let Some(root) = open_key(HKEY_CURRENT_USER, "Control Panel\\NotifyIconSettings") else {
        return vec![];
    };
    let own_path = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_lowercase());
    let mut result = Vec::new();
    for index in 0..4096 {
        let mut name = [0u16; 256];
        let mut length = name.len() as u32;
        if RegEnumKeyExW(
            root.0,
            index,
            Some(windows::core::PWSTR(name.as_mut_ptr())),
            &mut length,
            None,
            None,
            None,
            None,
        )
        .is_err()
        {
            break;
        }
        let key_name = String::from_utf16_lossy(&name[..length as usize]);
        let Some(key) = open_key(root.0, &key_name) else {
            continue;
        };
        let Some(path) = string(key.0, "ExecutablePath").and_then(|p| resolve_path(&p)) else {
            continue;
        };
        if !include_own && own_path.as_deref() == Some(&path.to_lowercase()) {
            continue;
        }
        let mut id = NOTIFYICONIDENTIFIER {
            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            ..Default::default()
        };
        if let Some(guid) = string(key.0, "IconGuid").and_then(|s| parse_guid(&s)) {
            id.guidItem = guid;
            if !windows
                .iter()
                .any(|(_, exe)| exe.eq_ignore_ascii_case(&path))
                || Shell_NotifyIconGetRect(&id).is_err()
            {
                continue;
            }
        } else if let Some(uid) = value(key.0, "UID", REG_DWORD)
            .and_then(|v| <[u8; 4]>::try_from(v).ok())
            .map(u32::from_le_bytes)
        {
            id.uID = uid;
            let owner = windows.iter().find(|(hwnd, exe)| {
                if !exe.eq_ignore_ascii_case(&path) {
                    return false;
                }
                id.hWnd = HWND(*hwnd as _);
                Shell_NotifyIconGetRect(&id).is_ok()
            });
            if owner.is_none() {
                continue;
            }
        } else {
            continue;
        }
        result.push(Icon {
            key: key_name,
            path,
            identifier: id,
            promoted: value(key.0, "IsPromoted", REG_DWORD)
                .and_then(|v| <[u8; 4]>::try_from(v).ok())
                .map(u32::from_le_bytes)
                == Some(1),
        });
    }
    result
}

pub fn enumerate() -> Vec<TrayApp> {
    unsafe {
        let windows = process_windows();
        let mut apps: HashMap<String, TrayApp> = HashMap::new();
        // Explorer-hosted system icons still occupy overflow positions, so
        // live_icons keeps them for interact(); they just aren't app trays.
        for icon in live_icons(&windows, false)
            .into_iter()
            .filter(|icon| !is_explorer_hosted_icon(&icon.path))
        {
            let app = apps
                .entry(icon.path.to_lowercase())
                .or_insert_with(|| TrayApp {
                    name: crate::commands::app_display_name(&icon.path, None),
                    window_handles: windows
                        .iter()
                        .filter(|(_, p)| p.eq_ignore_ascii_case(&icon.path))
                        .map(|(h, _)| *h)
                        .collect(),
                    path: icon.path,
                    tray_ids: vec![],
                });
            app.tray_ids.push(icon.key);
        }
        let mut apps: Vec<_> = apps.into_values().collect();
        apps.sort_by(|a, b| a.path.cmp(&b.path));
        apps
    }
}

struct ComApartment;
impl ComApartment {
    unsafe fn new() -> Result<Self, String> {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        Ok(Self)
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

/// Restore every temporary Explorer change, including on an early error. No
/// AppBar state or user icon-promotion preferences are changed for this operation.
struct TrayExposure {
    taskbar: HWND,
    rect: RECT,
    style: i32,
    was_hidden: bool,
    overflow: Option<HWND>,
    /// The overflow flyout's own extended style, while Bloom keeps it nearly
    /// transparent; put back when the exposure ends.
    overflow_style: Option<(HWND, i32)>,
}

impl TrayExposure {
    unsafe fn new() -> Result<Self, String> {
        use std::sync::atomic::Ordering;
        if crate::state::SHUTTING_DOWN.load(Ordering::Relaxed) {
            return Err("Bloom is shutting down.".into());
        }
        let hwnd = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
            .map_err(|_| "Windows taskbar is unavailable.")?;
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).map_err(|e| e.to_string())?;
        if crate::state::TRAY_INTERACTION_ACTIVE.swap(true, Ordering::SeqCst) {
            return Err("Another tray menu is already opening.".into());
        }
        let guard = Self {
            taskbar: hwnd,
            rect,
            style: GetWindowLongW(hwnd, GWL_EXSTYLE),
            was_hidden: crate::state::NATIVE_TASKBAR_HIDDEN.load(Ordering::Relaxed),
            overflow: None,
            overflow_style: None,
        };
        if guard.was_hidden {
            SetWindowLongW(
                hwnd,
                GWL_EXSTYLE,
                guard.style | WS_EX_LAYERED.0 as i32 | WS_EX_TRANSPARENT.0 as i32,
            );
            // A fully transparent XAML island drops its UI Automation tree.
            // One alpha level is visually imperceptible but keeps it accessible.
            SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 1, LWA_ALPHA)
                .map_err(|e| e.to_string())?;
            if let Some(rect) = crate::utils::ORIGINAL_TRAY_RECT
                .lock()
                .ok()
                .and_then(|r| *r)
            {
                SetWindowPos(
                    hwnd,
                    None,
                    rect.left,
                    rect.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                )
                .map_err(|e| e.to_string())?;
            }
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(guard)
    }

    /// Keeps the overflow flyout at one alpha level while it is exposed, like
    /// the taskbar above: its UI Automation tree stays reachable, but the
    /// person never sees Windows' flyout flash open behind the dock's menu.
    unsafe fn fade_overflow(&mut self, hwnd: HWND) {
        if !self.was_hidden || self.overflow_style.is_some() {
            return;
        }
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        self.overflow_style = Some((hwnd, style));
        SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            style | WS_EX_LAYERED.0 as i32 | WS_EX_TRANSPARENT.0 as i32,
        );
        let _ =
            SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 1, LWA_ALPHA);
    }

    unsafe fn expose_overflow(&mut self, automation: &IUIAutomation) -> Result<(), String> {
        let find_overflow = || {
            FindWindowW(w!("TopLevelWindowForOverflowXamlIsland"), PCWSTR::null())
                .or_else(|_| FindWindowW(w!("NotifyIconOverflowWindow"), PCWSTR::null()))
        };
        let has_icons = |hwnd| -> bool {
            let bridge = FindWindowExW(
                Some(hwnd),
                None,
                w!("Windows.UI.Composition.DesktopWindowContentBridge"),
                PCWSTR::null(),
            )
            .or_else(|_| FindWindowExW(Some(hwnd), None, w!("ToolbarWindow32"), PCWSTR::null()))
            .unwrap_or(hwnd);
            let Ok(root) = automation.ElementFromHandle(bridge) else {
                return false;
            };
            let Ok(condition) = automation.CreateTrueCondition() else {
                return false;
            };
            let Ok(elements) = root.FindAll(TreeScope_Descendants, &condition) else {
                return false;
            };
            (0..elements.Length().unwrap_or(0)).any(|index| {
                elements.GetElement(index).is_ok_and(|element| {
                    element
                        .CurrentAutomationId()
                        .is_ok_and(|id| id == "NotifyItemIcon")
                })
            })
        };
        if let Ok(hwnd) = find_overflow() {
            if !IsWindowVisible(hwnd).as_bool() {
                self.overflow = Some(hwnd);
                self.fade_overflow(hwnd);
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            if has_icons(hwnd) {
                return Ok(());
            }
        }
        // Windows 11's tray controls live in a child XAML bridge, not in the
        // Shell_TrayWnd automation subtree itself. Invoking the chevron also
        // populates the overflow; ShowWindow on its host alone does not.
        let bridge = FindWindowExW(
            Some(self.taskbar),
            None,
            w!("Windows.UI.Composition.DesktopWindowContentBridge"),
            PCWSTR::null(),
        )
        .unwrap_or(self.taskbar);
        let root = automation
            .ElementFromHandle(bridge)
            .map_err(|e| e.to_string())?;
        let condition = automation
            .CreateTrueCondition()
            .map_err(|e| e.to_string())?;
        let elements = root
            .FindAll(TreeScope_Descendants, &condition)
            .map_err(|e| e.to_string())?;
        // Only invoke the known overflow chevron. Win+B/Space can accidentally
        // activate another app when all notification icons are promoted.
        // The chevron is identified by AutomationId and class: its name is
        // localized ("Show Hidden Icons", "Ausgeblendete Symbole einblenden").
        for index in 0..elements.Length().unwrap_or(0) {
            let Ok(element) = elements.GetElement(index) else {
                continue;
            };
            let is_chevron = is_overflow_chevron(
                &element
                    .CurrentAutomationId()
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
                &element
                    .CurrentClassName()
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
            );
            if is_chevron {
                let pattern = element
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .map_err(|e| e.to_string())?;
                if element
                    .CurrentName()
                    .is_ok_and(|name| name.to_string().ends_with("Hide"))
                {
                    // Explorer remembers an open chevron even after Bloom hides
                    // its host; close that stale state before reopening it.
                    pattern.Invoke().map_err(|e| e.to_string())?;
                }
                // The open/closed state is only visible in the English name, so
                // on other languages a stale "open" state is detected by the
                // overflow not appearing: toggle once more and wait again.
                for _attempt in 0..2 {
                    pattern.Invoke().map_err(|e| e.to_string())?;
                    for _ in 0..20 {
                        if let Ok(hwnd) = find_overflow() {
                            self.overflow = Some(hwnd);
                            self.fade_overflow(hwnd);
                            if IsWindowVisible(hwnd).as_bool() && has_icons(hwnd) {
                                return Ok(());
                            }
                        }
                        std::thread::sleep(std::time::Duration::from_millis(30));
                    }
                }
                break;
            }
        }
        Err(
            "Windows could not expose this app's tray icon. Open the system tray and try again."
                .into(),
        )
    }
}

impl Drop for TrayExposure {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;
        unsafe {
            if let Some(hwnd) = self.overflow {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            if let Some((hwnd, style)) = self.overflow_style {
                SetWindowLongW(hwnd, GWL_EXSTYLE, style);
            }
            // Exit/settings cleanup owns the final visible state if it changed
            // while UIA was working; never undo a taskbar restoration.
            if self.was_hidden
                && !crate::state::SHUTTING_DOWN.load(Ordering::Relaxed)
                && crate::state::NATIVE_TASKBAR_HIDDEN.load(Ordering::Relaxed)
            {
                let _ = ShowWindow(self.taskbar, SW_HIDE);
                SetWindowLongW(self.taskbar, GWL_EXSTYLE, self.style);
                let _ = SetWindowPos(
                    self.taskbar,
                    None,
                    self.rect.left,
                    self.rect.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            if self.was_hidden
                && (crate::state::SHUTTING_DOWN.load(Ordering::Relaxed)
                    || !crate::state::NATIVE_TASKBAR_HIDDEN.load(Ordering::Relaxed))
            {
                crate::utils::set_taskbar_visibility(true, true);
            }
            crate::state::TRAY_INTERACTION_ACTIVE.store(false, Ordering::SeqCst);
        }
    }
}

unsafe fn tray_order() -> Result<HashMap<String, usize>, String> {
    let root = open_key(HKEY_CURRENT_USER, "Control Panel\\NotifyIconSettings")
        .ok_or("Windows tray settings are unavailable.")?;
    let bytes =
        value(root.0, "UIOrderList", REG_BINARY).ok_or("Windows tray order is unavailable.")?;
    let (entries, remainder) = bytes.as_chunks::<8>();
    if !remainder.is_empty() {
        return Err("Windows tray order is invalid.".into());
    }
    Ok(entries
        .iter()
        .enumerate()
        .map(|(index, bytes)| (u64::from_le_bytes(*bytes).to_string(), index))
        .collect())
}

fn normalized_label(label: &str) -> String {
    label
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn icon_label_aliases(path: &str, friendly: &str, installed: Option<&str>) -> [String; 3] {
    let stem = std::path::Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    [stem, friendly, installed.unwrap_or_default()].map(normalized_label)
}

fn matching_icon_indices<'a>(
    label: &str,
    aliases: &'a [[String; 3]],
) -> impl Iterator<Item = usize> + 'a {
    let label = normalized_label(label);
    aliases
        .iter()
        .enumerate()
        .filter_map(move |(index, names)| {
            names
                .iter()
                .any(|name| !name.is_empty() && label.contains(name))
                .then_some(index)
        })
}

/// Shell_NotifyIconGetRect points at the chevron for hidden icons. The live
/// registry order and the overflow's UI Automation button order coincide;
/// use position only when counts agree and no name matches contradict it. An icon's
/// tooltip is app-defined and often differs from its executable description
/// (for example PhoneExperienceHost.exe displays "Phone Link - Disconnected"),
/// so a missing name match is not by itself an identity failure.
unsafe fn find_overflow_icon(
    automation: &IUIAutomation,
    icons: &[Icon],
    target: &Icon,
) -> Result<IUIAutomationElement3, String> {
    let order = tray_order()?;
    let mut hidden: Vec<_> = icons.iter().filter(|icon| !icon.promoted).collect();
    hidden.sort_by_key(|icon| order.get(&icon.key).copied().unwrap_or(usize::MAX));
    if hidden.iter().any(|icon| !order.contains_key(&icon.key)) {
        return Err("Windows tray order changed. Please try again.".into());
    }
    let position = hidden
        .iter()
        .position(|icon| icon.key == target.key)
        .ok_or("This app's tray icon is not in the overflow.")?;
    // Packaged apps can use their Start menu name in the tray even when the
    // executable and its file description use an internal name.
    let aliases: Vec<_> = hidden
        .iter()
        .map(|icon| {
            icon_label_aliases(
                &icon.path,
                &crate::commands::friendly_process_name(&icon.path),
                crate::commands::installed_app_name(&icon.path).as_deref(),
            )
        })
        .collect();
    let hwnd = FindWindowW(w!("TopLevelWindowForOverflowXamlIsland"), PCWSTR::null())
        .or_else(|_| FindWindowW(w!("NotifyIconOverflowWindow"), PCWSTR::null()))
        .map_err(|_| "Windows tray overflow is unavailable.")?;
    let bridge = FindWindowExW(
        Some(hwnd),
        None,
        w!("Windows.UI.Composition.DesktopWindowContentBridge"),
        PCWSTR::null(),
    )
    .or_else(|_| FindWindowExW(Some(hwnd), None, w!("ToolbarWindow32"), PCWSTR::null()))
    .unwrap_or(hwnd);
    let root = automation
        .ElementFromHandle(bridge)
        .map_err(|e| e.to_string())?;
    let condition = automation
        .CreateTrueCondition()
        .map_err(|e| e.to_string())?;
    let elements = root
        .FindAll(TreeScope_Descendants, &condition)
        .map_err(|e| e.to_string())?;
    let mut buttons = Vec::new();
    for index in 0..elements.Length().unwrap_or(0) {
        let Ok(element) = elements.GetElement(index) else {
            continue;
        };
        if element
            .CurrentAutomationId()
            .is_ok_and(|id| id == "NotifyItemIcon")
            && element.CurrentControlType().ok() == Some(UIA_ButtonControlTypeId)
        {
            buttons.push(element);
        }
    }
    if buttons.len() != hidden.len() {
        // Some overflow icons can't be attributed to a process Bloom can read,
        // so positions don't line up. Fall back to the button whose label
        // names the target app, but only when exactly one does and it names
        // no other known icon; otherwise opening a menu could hit another app.
        let labelled: Vec<_> = buttons
            .iter()
            .filter(|button| {
                let label = button.CurrentName().unwrap_or_default().to_string();
                matching_icon_indices(&label, &aliases).eq([position])
            })
            .collect();
        if let [button] = labelled[..] {
            return button.cast().map_err(|e| e.to_string());
        }
        return Err("Bloom could not uniquely identify this app's Windows tray icon.".into());
    }
    // Name matches provide cross-checks of Explorer's ordered UI tree, but
    // cannot be required for every icon because tooltip text is app-defined.
    // An icon without a name (an app with no tooltip, or one that just
    // re-registered after Explorer restarted) simply can't be cross-checked;
    // it must not block the icon the user clicked.
    for (button_index, button) in buttons.iter().enumerate() {
        let label = button.CurrentName().unwrap_or_default().to_string();
        if label.trim().is_empty() {
            continue;
        }
        let mut matches = matching_icon_indices(&label, &aliases);
        let Some(index) = matches.next() else {
            continue;
        };
        if index != button_index && matches.next().is_none() {
            return Err("Windows tray icon order changed. Please try again.".into());
        }
    }
    buttons.remove(position).cast().map_err(|e| e.to_string())
}

unsafe fn find_promoted_icon(
    automation: &IUIAutomation,
    target: &Icon,
) -> Result<IUIAutomationElement3, String> {
    let icon = Shell_NotifyIconGetRect(&target.identifier)
        .map_err(|_| "This tray icon is no longer running.")?;
    let taskbar = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
        .map_err(|_| "Windows taskbar is unavailable.")?;
    let bridge = FindWindowExW(
        Some(taskbar),
        None,
        w!("Windows.UI.Composition.DesktopWindowContentBridge"),
        PCWSTR::null(),
    )
    .unwrap_or(taskbar);
    let root = automation
        .ElementFromHandle(bridge)
        .map_err(|e| e.to_string())?;
    let condition = automation
        .CreateTrueCondition()
        .map_err(|e| e.to_string())?;
    let elements = root
        .FindAll(TreeScope_Descendants, &condition)
        .map_err(|e| e.to_string())?;
    let dpi = GetDpiForWindow(taskbar).max(96) as f64;
    let center_x = (icon.left + icon.right) as f64 / 2.0;
    let center_y = (icon.top + icon.bottom) as f64 / 2.0;
    // UIA can list only an app button's child image instead of the button
    // itself, so a hit is walked up to the tray button that owns it.
    let walker = automation.RawViewWalker().map_err(|e| e.to_string())?;
    let mut matches: Vec<IUIAutomationElement> = Vec::new();
    for index in 0..elements.Length().unwrap_or(0) {
        let Ok(element) = elements.GetElement(index) else {
            continue;
        };
        let Ok(bounds) = element.CurrentBoundingRectangle() else {
            continue;
        };
        if bounds.right - bounds.left > 128 || bounds.bottom - bounds.top > 128 {
            continue;
        }
        let hit = |x: f64, y: f64| {
            x >= bounds.left as f64
                && x < bounds.right as f64
                && y >= bounds.top as f64
                && y < bounds.bottom as f64
        };
        if !(hit(center_x, center_y) || hit(center_x * 96.0 / dpi, center_y * 96.0 / dpi)) {
            continue;
        }
        let Some(button) = owning_tray_button(&walker, element) else {
            continue;
        };
        let duplicate = matches.iter().any(|known| {
            automation
                .CompareElements(known, &button)
                .is_ok_and(|same| same.as_bool())
        });
        if !duplicate {
            matches.push(button);
        }
    }
    // The icon's position already identifies exactly one button, so it's
    // used even when its app set no tooltip for it.
    if matches.len() != 1 {
        return Err("Windows could not identify this app's tray icon.".into());
    }
    matches.remove(0).cast().map_err(|e| e.to_string())
}

/// The notification-area button an element belongs to: the element itself or
/// one of its two nearest ancestors.
unsafe fn owning_tray_button(
    walker: &IUIAutomationTreeWalker,
    element: IUIAutomationElement,
) -> Option<IUIAutomationElement> {
    let mut current = element;
    for _ in 0..3 {
        if current
            .CurrentAutomationId()
            .is_ok_and(|id| is_tray_button_id(&id.to_string()))
        {
            return Some(current);
        }
        current = walker.GetParentElement(&current).ok()?;
    }
    None
}

/// Visible top-level windows.
unsafe fn visible_windows() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let windows = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            windows.push(hwnd);
        }
        BOOL(1)
    }
    let mut windows = Vec::new();
    let _ = EnumWindows(Some(collect), LPARAM(&mut windows as *mut _ as isize));
    windows
}

// Standard menus and captionless popup windows cover native, WinForms,
// SDL and Qt tray menus. The caller also requires a newly visible window
// from the app's process family, so ordinary captioned clients stay put.
fn is_tray_menu_window(class: &str, style: u32) -> bool {
    // WS_CAPTION combines WS_BORDER and WS_DLGFRAME; a menu can have a
    // border alone without having a title bar.
    let no_title_bar = style & WS_CAPTION.0 != WS_CAPTION.0;
    class == "#32768"
        || (style & WS_POPUP.0 != 0 && no_title_bar)
        // WinUI 3 flyouts (Logitech G HUB) are plain child-less windows of
        // this class, without WS_POPUP; the app's own windows have a title bar.
        || (class == "WinUIDesktopWin32WindowClass" && no_title_bar)
}

/// Whether a new window is an app's tray menu, extended style included. A
/// popup marked as a tool window is a menu even when it sets the title-bar
/// bits (Steam's SDL menu); the drop shadow Windows draws beside a menu is
/// never one, or the shadow moves and the menu stays where it opened.
fn is_tray_menu(class: &str, style: u32, ex_style: u32) -> bool {
    if class == "SysShadow" {
        return false;
    }
    is_tray_menu_window(class, style)
        || (style & WS_POPUP.0 != 0 && ex_style & WS_EX_TOOLWINDOW.0 != 0)
}

fn is_same_app_family(process_path: &str, app_path: &str) -> bool {
    if process_path.eq_ignore_ascii_case(app_path) {
        return true;
    }
    let Some(directory) = std::path::Path::new(app_path).parent() else {
        return false;
    };
    let directory = format!("{}\\", directory.to_string_lossy().to_lowercase());
    let system_root = format!(
        "{}\\",
        std::env::var("SystemRoot")
            .unwrap_or_else(|_| "C:\\Windows".into())
            .to_lowercase()
    );
    // Shared install roots must not claim menus from unrelated applications.
    let is_shared_root = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(|key| std::env::var(key).ok())
        .any(|root| directory == format!("{}\\", root.to_lowercase()));
    directory.len() > 3
        && !is_shared_root
        && !directory.starts_with(&system_root)
        && process_path.to_lowercase().starts_with(&directory)
}

/// Where an app's tray menu of `size` goes, in screen pixels. Opened from the
/// dock's tray dropdown (`beside`), it sits next to the dropdown like a
/// submenu, its top at the clicked row, on whichever side has room. Opened
/// from a dock icon, it sits above the pointer, never below the dock's top.
fn menu_position(
    anchor: POINT,
    (width, height): (i32, i32),
    area: RECT,
    dock_top: Option<i32>,
    beside: Option<RECT>,
) -> (i32, i32) {
    if let Some(dropdown) = beside {
        let mut x = dropdown.right + 4;
        if x + width > area.right {
            x = dropdown.left - 4 - width;
        }
        let x = x.clamp(area.left, (area.right - width).max(area.left));
        // Topmost, the menu may cover the dock below: only the screen edge
        // lifts it, so a tall menu still opens at its row.
        let floor = area.bottom;
        // The pointer is on the row; 16 px up lines the menu's top with it.
        let y = (anchor.y - 16).min(floor - height).max(area.top);
        return (x, y);
    }
    let x = anchor
        .x
        .clamp(area.left, (area.right - width).max(area.left));
    let bottom = dock_top.map_or(anchor.y, |top| top.min(anchor.y));
    let y = (bottom - height).clamp(area.top, (area.bottom - height).max(area.top));
    (x, y)
}

/// The clear margin around a menu's visible box: Chromium-based apps (Claude,
/// Discord) draw their menu's shadow inside the window, so the window is
/// larger than what the person sees.
fn menu_shadow_inset(class: &str) -> i32 {
    if class == "Chrome_WidgetWin_1" {
        16
    } else {
        0
    }
}

/// Steam (an SDL window) closes its tray menu as soon as the pointer is not
/// over it: that menu has to open under the pointer, as on Windows' taskbar.
fn menu_needs_pointer(class: &str) -> bool {
    class == "SDL_app"
}

/// A menu with the pointer just inside its top-left corner, kept on screen
/// (the pointer stays inside it even when the screen's edge lifts it).
fn under_pointer(anchor: POINT, (width, height): (i32, i32), area: RECT) -> (i32, i32) {
    let x = (anchor.x - 6).clamp(area.left, (area.right - width).max(area.left));
    let y = (anchor.y - 6).min(area.bottom - height).max(area.top);
    (x, y)
}

/// A menu placed beside the dropdown, moved by its clear margin so the
/// visible menu, not its window, touches the dropdown and lines up with the
/// row. `on_right` = the menu opened on the dropdown's right side.
fn beside_with_inset((x, y): (i32, i32), inset: i32, on_right: bool) -> (i32, i32) {
    (if on_right { x - inset } else { x + inset }, y - inset)
}

/// The dock's open tray dropdown, in screen pixels, when a menu is open there.
fn tray_dropdown_rect() -> Option<RECT> {
    use std::sync::atomic::Ordering;
    use tauri::Manager;
    if !crate::state::MENU_IS_OPEN.load(Ordering::Relaxed) {
        return None;
    }
    let app = crate::state::DISPLAY_MONITOR_HANDLE.get()?;
    let dock = app.get_webview_window("dock")?;
    let scale = crate::state::webview_scale("dock", dock.scale_factor().ok()?);
    let (position, _) = (*crate::state::DOCK_WINDOW_RECT.lock().ok()?)?;
    let menu = (*crate::state::MENU_RECT.lock().ok()?)?;
    let left = position.x + (menu.x as f64 * scale) as i32;
    let top = position.y + (menu.y as f64 * scale) as i32;
    Some(RECT {
        left,
        top,
        right: left + (menu.width as f64 * scale) as i32,
        bottom: top + (menu.height as f64 * scale) as i32,
    })
}

fn dock_bar_top() -> Option<i32> {
    use tauri::Manager;
    let app = crate::state::DISPLAY_MONITOR_HANDLE.get()?;
    let dock = app.get_webview_window("dock")?;
    let scale = crate::state::webview_scale("dock", dock.scale_factor().ok()?);
    let (position, _) = (*crate::state::DOCK_WINDOW_RECT.lock().ok()?)?;
    let bar = (*crate::state::DOCK_RECT.lock().ok()?)?;
    Some(position.y + (bar.y as f64 * scale) as i32)
}

/// Apps open their tray menu at their notification icon, which stays in the
/// hidden taskbar's corner while Bloom replaces the taskbar. Waits briefly for
/// the menu the app opens and moves it to `anchor` (the dock icon that was
/// clicked), above the pointer and kept on that monitor. The menu is found by
/// its process's executable: many icons are identified by GUID and carry no
/// window to take the process from.
unsafe fn move_new_menu_to(
    app_path: &str,
    before: &[HWND],
    anchor: POINT,
) -> Option<(HWND, POINT)> {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1200);
    while std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(25));
        let Some(menu) = visible_windows().into_iter().find(|hwnd| {
            if before.contains(hwnd) {
                return false;
            }
            let mut class_name = [0u8; 256];
            let len =
                windows::Win32::UI::WindowsAndMessaging::GetClassNameA(*hwnd, &mut class_name);
            let class = std::str::from_utf8(&class_name[..len as usize]).unwrap_or("");
            if !is_tray_menu(
                class,
                GetWindowLongW(*hwnd, GWL_STYLE) as u32,
                GetWindowLongW(*hwnd, GWL_EXSTYLE) as u32,
            ) {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(*hwnd, Some(&mut pid));
            crate::commands::process_image_path(pid)
                .is_some_and(|path| is_same_app_family(&path, app_path))
        }) else {
            continue;
        };
        let mut rect = RECT::default();
        if GetWindowRect(menu, &mut rect).is_err() {
            return None;
        }
        // Some menus open with an animation (G HUB's WinUI flyout grows from
        // 10 px to its full height): place it once its size has settled.
        let settle = std::time::Instant::now() + std::time::Duration::from_millis(500);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(25));
            let mut now = RECT::default();
            if GetWindowRect(menu, &mut now).is_err() {
                return None;
            }
            let same = now.right - now.left == rect.right - rect.left
                && now.bottom - now.top == rect.bottom - rect.top;
            rect = now;
            if same || std::time::Instant::now() >= settle {
                break;
            }
        }
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let dropdown = tray_dropdown_rect();
        let (x, y) = menu_position(
            anchor,
            (width, height),
            info.rcMonitor,
            dock_bar_top(),
            dropdown,
        );
        let (x, y) = match dropdown {
            Some(dropdown) => {
                let mut class_name = [0u8; 256];
                let len =
                    windows::Win32::UI::WindowsAndMessaging::GetClassNameA(menu, &mut class_name);
                let class = std::str::from_utf8(&class_name[..len as usize]).unwrap_or("");
                if menu_needs_pointer(class) {
                    under_pointer(anchor, (width, height), info.rcMonitor)
                } else {
                    beside_with_inset((x, y), menu_shadow_inset(class), x > dropdown.left)
                }
            }
            None => (x, y),
        };
        // Topmost, not just moved: the dock is a topmost window that re-asserts
        // itself, so a menu left in its own place in the Z-order ends up
        // behind the bar.
        let _ = SetWindowPos(
            menu,
            Some(HWND_TOPMOST),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING,
        );
        return Some((menu, POINT { x, y }));
    }
    None
}

/// Keep the dock's native-menu hold until the external popup closes. UIA's
/// ShowContextMenu returns when the popup opens, not when the user dismisses it.
unsafe fn wait_for_menu_close(menu: HWND, at: POINT) {
    // While the menu is open, Bloom's windows stay behind it (see re_assert_topmost).
    crate::state::NATIVE_TRAY_MENU_SHOWN.store(true, std::sync::atomic::Ordering::Relaxed);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    // A WinForms menu (ASUS DriverHub) snaps back to its own place every time;
    // after a few tries, stop fighting it.
    let mut corrections = 0;
    while std::time::Instant::now() < deadline
        && IsWindow(Some(menu)).as_bool()
        && IsWindowVisible(menu).as_bool()
    {
        // Steam, and menus that animate open, can move their popup after UIA
        // returns. Put it back where Bloom placed it, keeping the native-menu
        // hover hold.
        let mut rect = RECT::default();
        if corrections < 10
            && GetWindowRect(menu, &mut rect).is_ok()
            && (rect.left, rect.top) != (at.x, at.y)
        {
            corrections += 1;
            let _ = SetWindowPos(
                menu,
                Some(HWND_TOPMOST),
                at.x,
                at.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING,
            );
        } else {
            // The dock re-asserts its own topmost place while the pointer
            // moves over it; keep the menu above it the whole time it is open.
            let _ = SetWindowPos(
                menu,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    crate::state::NATIVE_TRAY_MENU_SHOWN.store(false, std::sync::atomic::Ordering::Relaxed);
}

pub fn interact(key: &str, context_menu: bool) -> Result<(), String> {
    unsafe {
        let _com = ComApartment::new()?;
        let windows = process_windows();
        let icons = live_icons(&windows, true);
        let icon = icons
            .iter()
            .find(|i| i.key == key)
            .ok_or("This tray icon is no longer running.")?;
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
        if let Ok(options) = automation.cast::<IUIAutomation2>() {
            let _ = options.SetConnectionTimeout(1000);
            let _ = options.SetTransactionTimeout(2000);
        }
        let mut exposure = TrayExposure::new()?;
        let element = if icon.promoted {
            find_promoted_icon(&automation, icon)?
        } else {
            exposure.expose_overflow(&automation)?;
            find_overflow_icon(&automation, &icons, icon)?
        };
        Shell_NotifyIconGetRect(&icon.identifier)
            .map_err(|_| "This tray icon is no longer running.")?;
        if context_menu {
            // The pointer is on the dock icon that was right-clicked.
            let mut cursor = POINT::default();
            let _ = GetCursorPos(&mut cursor);
            let before = visible_windows();
            element
                .ShowContextMenu()
                .map_err(|_| "Windows could not open this app's native tray menu.".to_string())?;
            let menu = move_new_menu_to(&icon.path, &before, cursor);
            drop(exposure);
            if let Some((menu, at)) = menu {
                wait_for_menu_close(menu, at);
            }
            Ok(())
        } else {
            let element: IUIAutomationElement = element.cast().map_err(|e| e.to_string())?;
            let pattern = element
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                .map_err(|e| e.to_string())?;
            pattern
                .Invoke()
                .map_err(|_| "Windows could not activate this tray icon.".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_labels_match_the_start_menu_name_of_a_packaged_app() {
        let aliases = [
            icon_label_aliases(r"C:\Apps\steam.exe", "Steam Client", Some("Steam")),
            icon_label_aliases(
                r"C:\Program Files\WindowsApps\WhatsApp\WhatsApp.Root.exe",
                "WhatsApp.Root",
                Some("WhatsApp"),
            ),
        ];
        assert!(matching_icon_indices("WhatsApp", &aliases).eq([1]));
        assert!(matching_icon_indices("WhatsApp.Root", &aliases).eq([1]));
        assert!(matching_icon_indices("Steam Client", &aliases).eq([0]));
        assert!(matching_icon_indices("", &aliases).next().is_none());
    }

    #[test]
    fn overflow_labels_do_not_identify_one_icon_when_app_names_overlap() {
        let aliases = [
            icon_label_aliases("WhatsApp.Root.exe", "WhatsApp.Root", Some("WhatsApp")),
            icon_label_aliases("Another.exe", "Another", Some("WhatsApp")),
        ];
        assert!(matching_icon_indices("WhatsApp", &aliases).eq([0, 1]));
    }

    #[test]
    fn custom_tray_menu_detection_excludes_normal_client_windows() {
        assert!(is_tray_menu_window("#32768", 0));
        assert!(is_tray_menu_window("SDL_app", WS_POPUP.0));
        assert!(is_tray_menu_window(
            "WindowsForms10.Window.8.app",
            WS_POPUP.0
        ));
        assert!(is_tray_menu_window(
            "WindowsForms10.Window.8.app",
            WS_POPUP.0 | WS_BORDER.0
        ));
        assert!(is_tray_menu_window(
            "Qt6QWindowPopupDropShadowSaveBits",
            WS_POPUP.0
        ));
        assert!(!is_tray_menu_window("SDL_app", WS_POPUP.0 | WS_CAPTION.0));
        assert!(!is_tray_menu_window(
            "WindowsForms10.Window.8.app",
            WS_OVERLAPPEDWINDOW.0
        ));
        assert!(!is_tray_menu_window("OtherApp", 0));
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn menu_from_the_tray_dropdown_opens_beside_it_at_the_row() {
        let screen = rect(0, 0, 1920, 1080);
        let dropdown = rect(1000, 600, 1220, 880);
        // Right of the dropdown, close to it, its top at the clicked row.
        assert_eq!(
            menu_position(
                POINT { x: 1100, y: 700 },
                (186, 218),
                screen,
                Some(1000),
                Some(dropdown)
            ),
            (1224, 684)
        );
        // A low row keeps the menu at the row: being topmost, it may cover
        // the dock below; only the screen's edge lifts it.
        assert_eq!(
            menu_position(
                POINT { x: 1100, y: 860 },
                (186, 218),
                screen,
                Some(1000),
                Some(dropdown)
            ),
            (1224, 844)
        );
        assert_eq!(
            menu_position(
                POINT { x: 1100, y: 1000 },
                (186, 218),
                screen,
                Some(1000),
                Some(dropdown)
            ),
            (1224, 862)
        );
        // No room on the right: it opens on the dropdown's left instead.
        let edge = rect(1700, 600, 1910, 880);
        assert_eq!(
            menu_position(
                POINT { x: 1800, y: 700 },
                (186, 218),
                screen,
                Some(1000),
                Some(edge)
            ),
            (1510, 684)
        );
    }

    #[test]
    fn menu_from_a_dock_icon_opens_above_the_pointer() {
        let screen = rect(0, 0, 1920, 1080);
        assert_eq!(
            menu_position(
                POINT { x: 900, y: 1040 },
                (200, 150),
                screen,
                Some(1010),
                None
            ),
            (900, 860)
        );
    }

    #[test]
    fn steam_menu_opens_under_the_pointer() {
        // Steam closes its menu as soon as the pointer is not over it, so it
        // opens with the pointer just inside its top-left corner.
        assert!(menu_needs_pointer("SDL_app"));
        assert!(!menu_needs_pointer("Chrome_WidgetWin_1"));
        let screen = rect(0, 0, 1920, 1080);
        assert_eq!(
            under_pointer(POINT { x: 1200, y: 760 }, (166, 368), screen),
            (1194, 712)
        );
        assert_eq!(
            under_pointer(POINT { x: 1200, y: 600 }, (166, 368), screen),
            (1194, 594)
        );
    }

    #[test]
    fn chromium_menus_are_pulled_in_by_their_clear_margin() {
        // Claude and Discord draw their menu inside a window with a clear
        // margin for its shadow; the visible menu, not the window, goes
        // beside the dropdown and level with the row.
        assert_eq!(menu_shadow_inset("Chrome_WidgetWin_1"), 16);
        assert_eq!(menu_shadow_inset("#32768"), 0);
        assert_eq!(beside_with_inset((1315, 862), 16, true), (1299, 846));
        // On the dropdown's left side the margin pulls the other way.
        assert_eq!(beside_with_inset((900, 700), 16, false), (916, 684));
    }

    #[test]
    fn steam_menu_counts_and_menu_shadows_do_not() {
        // Steam's tray menu, as Windows reported it: an SDL popup that sets the
        // title-bar bits, but is a topmost tool window like every menu.
        assert!(is_tray_menu("SDL_app", 0x94ca_0000, 0x0200_0188));
        // The drop shadow Windows draws beside a WinForms menu (ASUS DriverHub)
        // is a popup of its own; moving it leaves the real menu behind.
        assert!(!is_tray_menu("SysShadow", 0x9400_0000, 0x0008_00a8));
        // ASUS's real menu still counts.
        assert!(is_tray_menu(
            "WindowsForms10.Window.20808.app.0.3a9f0c_r6_ad1",
            0x9600_0000,
            0x0001_0008
        ));
        // A captioned SDL window that is not a tool window stays put.
        assert!(!is_tray_menu("SDL_app", WS_POPUP.0 | WS_CAPTION.0, 0));
    }

    #[test]
    fn winui_tray_menus_count_but_winui_app_windows_do_not() {
        // Logitech G HUB's tray menu, as Windows reported it: a WinUI 3 window
        // with no WS_POPUP and no title bar.
        assert!(is_tray_menu_window(
            "WinUIDesktopWin32WindowClass",
            0x1403_0000
        ));
        // A WinUI app's own window has a title bar.
        assert!(!is_tray_menu_window(
            "WinUIDesktopWin32WindowClass",
            WS_OVERLAPPEDWINDOW.0
        ));
    }

    #[test]
    fn known_folder_paths_expand_and_keep_the_relative_executable() {
        unsafe {
            let resolved =
                resolve_path("{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\\Steam\\Steam.exe").unwrap();
            let root = std::env::var("ProgramFiles(x86)").unwrap();
            assert_eq!(
                resolved.to_lowercase(),
                format!("{root}\\Steam\\Steam.exe").to_lowercase()
            );
            assert_eq!(
                resolve_path("C:\\Apps\\Steam.exe").as_deref(),
                Some("C:\\Apps\\Steam.exe")
            );
            assert!(resolve_path("{not-a-guid}\\app.exe").is_none());
        }
    }
    #[test]
    fn chevron_is_identified_without_its_localized_name() {
        assert!(is_overflow_chevron(
            "SystemTrayIcon",
            "SystemTray.NormalButton"
        ));
        assert!(!is_overflow_chevron(
            "NotifyItemIcon",
            "SystemTray.NormalButton"
        ));
        assert!(!is_overflow_chevron(
            "SystemTrayIcon",
            "SystemTray.OmniButton"
        ));
        assert!(!is_overflow_chevron(
            "SystemTrayIcon",
            "SystemTray.AccentButton"
        ));
    }

    #[test]
    fn tray_menus_of_helper_processes_belong_to_their_app() {
        let steam = "C:\\Program Files (x86)\\Steam\\steam.exe";
        assert!(is_same_app_family(steam, steam));
        assert!(is_same_app_family(
            "C:\\Program Files (x86)\\Steam\\bin\\cef\\cef.win64\\steamwebhelper.exe",
            steam
        ));
        assert!(!is_same_app_family(
            "C:\\Program Files\\Apps\\GHelper.exe",
            steam
        ));
        assert!(!is_same_app_family(
            "C:\\Program Files (x86)\\SteamTools\\helper.exe",
            steam
        ));
        // Apps in the Windows folder must not claim every system process.
        assert!(!is_same_app_family(
            "C:\\Windows\\System32\\notepad.exe",
            "C:\\Windows\\System32\\SecurityHealthSystray.exe"
        ));
    }

    #[test]
    fn promoted_app_icons_use_notify_item_icon_on_26h2() {
        assert!(is_tray_button_id("NotifyItemIcon"));
        assert!(is_tray_button_id("SystemTrayIcon"));
        assert!(!is_tray_button_id(""));
        assert!(!is_tray_button_id("TaskbarFrame"));
    }

    #[test]
    #[ignore = "read-only check against the current Windows desktop"]
    fn live_tray_discovery() {
        let apps = enumerate();
        for app in &apps {
            assert!(!app.tray_ids.is_empty());
            assert!(!app.path.is_empty());
            println!("{}: {} live tray icon(s)", app.name, app.tray_ids.len());
        }
        println!("{} live tray apps", apps.len());
    }
    #[test]
    fn accepts_braced_guid_and_rejects_bad_identity() {
        assert!(parse_guid("{699E423D-73DA-42BA-B94E-881FF8672467}").is_some());
        assert!(parse_guid("not-an-icon").is_none());
    }

    #[test]
    fn explorer_hosted_system_icons_are_not_app_trays() {
        assert!(is_explorer_hosted_icon("C:\\Windows\\explorer.exe"));
        assert!(is_explorer_hosted_icon("C:\\WINDOWS\\EXPLORER.EXE"));
        assert!(!is_explorer_hosted_icon(
            "C:\\Windows\\System32\\SecurityHealthSystray.exe"
        ));
        assert!(!is_explorer_hosted_icon("C:\\Apps\\Discord.exe"));
    }
}
