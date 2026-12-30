use std::cell::RefCell;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use lolping_core::binding::{vk, KeyChord, ModifierSide, ModifierSpec, MouseButton};
use lolping_core::input_sm::{
    EnvironmentProbe, InjectEvent, InputConfig, InputEvent, InputKind, InputStateMachine, SmAction,
};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR,
    MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    SetThreadPriority, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
    KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
    VIRTUAL_KEY,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SHQueryUserNotificationState, SetWindowSubclass,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetClassNameW, GetForegroundWindow, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsZoomed, KillTimer,
    PeekMessageW, PostThreadMessageW, SetTimer, SetWindowLongPtrW, SetWindowPos,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, GWL_EXSTYLE, GWL_STYLE, HHOOK,
    HWND_TOPMOST, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLMHF_INJECTED, MA_NOACTIVATE, MSG,
    MSLLHOOKSTRUCT, PM_NOREMOVE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCDESTROY,
    WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WM_USER,
    WM_XBUTTONDOWN, WM_XBUTTONUP, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, XBUTTON1, XBUTTON2,
};

const SELF_INJECT_MARKER: usize = 0x4C50_5253; // "LPRS"
const WM_LP_INJECT: u32 = WM_APP + 1;
const WM_LP_CONFIG: u32 = WM_APP + 2;
const WM_LP_CAPTURE: u32 = WM_APP + 3;
const WATCHDOG_TIMER_ID: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureOptions {
    pub distinguish_sides: bool,
    pub allow_mouse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureEvent {
    KeyChord(KeyChord),
    MouseChord { chord: KeyChord, button: MouseButton },
    Cancelled,
}

struct ActiveCapture {
    opts: CaptureOptions,
    tx: Sender<CaptureEvent>,
    keys_down: [bool; 256],
    pending_non_mod_vk: Option<u32>,
}

/// Custom message posted to the tray message window by a second instance to open Settings.
pub const WM_TRAY_ACTIVATE_SETTINGS: u32 = WM_APP + 11;
/// Win32 class name shared between `TrayHandle` and `SingleInstanceGuard`.
pub const TRAY_WINDOW_CLASS: &str = "LolPingRustTrayWindow";

type CaptureRequest = (CaptureOptions, Sender<CaptureEvent>);
type PendingCaptureSlot = Arc<Mutex<Option<Option<CaptureRequest>>>>;

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayInfo {
    /// Stable display identifier derived from Win32 `MONITORINFOEXW::szDevice` (does not shift on hot-plug).
    pub index: u32,
    pub device_name: String,
    pub phys_x: i32,
    pub phys_y: i32,
    pub phys_w: i32,
    pub phys_h: i32,
    pub scale: f32,
    pub primary: bool,
}

fn stable_display_id(device_name: &str, fallback_idx: u32) -> u32 {
    if let Some(num) = device_name
        .rsplit("DISPLAY")
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&n| n > 0)
    {
        return num;
    }
    if device_name.is_empty() {
        return fallback_idx.max(1);
    }
    // Deterministic FNV-1a 32-bit hash (kept >= 100 so it never collides with DISPLAY1..DISPLAY99)
    let mut h: u32 = 2_166_136_261;
    for b in device_name.as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(16_777_619);
    }
    100 + (h % 1_000_000)
}

impl DisplayInfo {
    /// Overlay bounds inset by 1 DIP at the bottom so Windows Explorer never mistakes it for a fullscreen app
    /// and auto-hiding taskbars continue to slide up cleanly.
    pub fn overlay_dip_rect(&self) -> (f32, f32, f32, f32) {
        let s = self.scale.max(1.0);
        let x = self.phys_x as f32 / s;
        let y = self.phys_y as f32 / s;
        let w = self.phys_w as f32 / s;
        let h = (self.phys_h as f32 / s) - 1.0;
        (x, y, w, h.max(1.0))
    }
}

/// Enumerates all active Windows monitors with physical rects and per-monitor DPI scale factors.
pub fn query_displays() -> Vec<DisplayInfo> {
    unsafe extern "system" fn callback(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<DisplayInfo>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo) }.as_bool() {
            let mut dpi_x = 96u32;
            let mut dpi_y = 96u32;
            let _ = unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
            let r = info.monitorInfo.rcMonitor;
            let primary = (info.monitorInfo.dwFlags & 1) != 0;
            let end = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let device_name = String::from_utf16_lossy(&info.szDevice[..end]);
            let fallback_idx = list.len() as u32 + 1;
            let mut id = stable_display_id(&device_name, fallback_idx);
            while list.iter().any(|d| d.index == id) {
                id = id.wrapping_add(1).max(1);
            }
            list.push(DisplayInfo {
                index: id,
                device_name,
                phys_x: r.left,
                phys_y: r.top,
                phys_w: r.right - r.left,
                phys_h: r.bottom - r.top,
                scale: (dpi_x as f32) / 96.0,
                primary,
            });
        }
        BOOL(1)
    }

    let mut displays = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM(&mut displays as *mut Vec<DisplayInfo> as isize),
        );
    }
    displays
}

const OVERLAY_SUBCLASS_ID: usize = 0x4C4F_4C50; // "LOLP"

unsafe extern "system" fn overlay_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid_subclass: usize,
    _ref_data: usize,
) -> LRESULT {
    match msg {
        // Override gpui-fast's default MA_ACTIVATE so the overlay can never steal foreground focus.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCDESTROY => {
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(overlay_subclass_proc), uid_subclass);
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
        }
        _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
    }
}

/// Applies transparent, click-through, non-activating, topmost, tool-window extended styles to an HWND
/// without disturbing gpui-fast's own `GWL_STYLE` or `WS_EX_NOREDIRECTIONBITMAP` DirectComposition state.
/// Also installs a subclass proc returning `MA_NOACTIVATE` for `WM_MOUSEACTIVATE`.
/// Returns the resulting `GWL_EXSTYLE` bitmask for diagnostic verification.
pub fn apply_overlay_window_styles(
    hwnd_raw: isize,
    click_through: bool,
    _display: Option<&DisplayInfo>,
) -> isize {
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut _);
        let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        ex |= (WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0)
            as isize;
        if click_through {
            ex |= WS_EX_TRANSPARENT.0 as isize;
        } else {
            ex &= !(WS_EX_TRANSPARENT.0 as isize);
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        let _ = SetWindowSubclass(hwnd, Some(overlay_subclass_proc), OVERLAY_SUBCLASS_ID, 0);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        );
        GetWindowLongPtrW(hwnd, GWL_EXSTYLE)
    }
}

/// Re-asserts HWND_TOPMOST without activating or stealing focus.
pub fn raise_overlay_topmost(hwnd_raw: isize) {
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut _);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Moves/resizes an overlay HWND in physical pixels without activating.
pub fn set_overlay_physical_bounds(hwnd_raw: isize, x: i32, y: i32, w: i32, h: i32) {
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut _);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

/// Computes an off-display parked origin `(x, y)` for `disp` so screenshot tools (QQ / WeChat / Snipping Tool)
/// don't detect the full-screen transparent overlay as a window under the pointer while idle.
/// Leaves `1px` on-display so Windows preserves this monitor's DPI scale factor without triggering `SW_HIDE` animations.
/// Returns `None` only if all 4 edges are bordered by other monitors.
fn compute_parked_origin(disp: &DisplayInfo, all: &[DisplayInfo]) -> Option<(i32, i32)> {
    let l = disp.phys_x;
    let t = disp.phys_y;
    let r = disp.phys_x + disp.phys_w;
    let b = disp.phys_y + disp.phys_h;
    let h = (disp.phys_h - 1).max(1);
    let w = disp.phys_w.max(1);

    let overlaps_h = |o: &DisplayInfo| o.phys_x < r && (o.phys_x + o.phys_w) > l;
    let overlaps_v = |o: &DisplayInfo| o.phys_y < b && (o.phys_y + o.phys_h) > t;

    let has_top = all.iter().any(|o| o.index != disp.index && overlaps_h(o) && (o.phys_y + o.phys_h) <= t + 4 && (o.phys_y + o.phys_h) >= t - 64);
    if !has_top {
        return Some((l, t - h + 1));
    }
    let has_bottom = all.iter().any(|o| o.index != disp.index && overlaps_h(o) && o.phys_y >= b - 4 && o.phys_y <= b + 64);
    if !has_bottom {
        return Some((l, b - 1));
    }
    let has_left = all.iter().any(|o| o.index != disp.index && overlaps_v(o) && (o.phys_x + o.phys_w) <= l + 4 && (o.phys_x + o.phys_w) >= l - 64);
    if !has_left {
        return Some((l - w + 1, t));
    }
    let has_right = all.iter().any(|o| o.index != disp.index && overlaps_v(o) && o.phys_x >= r - 4 && o.phys_x <= r + 64);
    if !has_right {
        return Some((r - 1, t));
    }
    None
}

/// Parks an idle overlay off-display (keeping 1px on-monitor for DPI), or hides it if bordered on all 4 sides.
pub fn park_overlay_window(hwnd_raw: isize, disp: &DisplayInfo, all: &[DisplayInfo]) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    let hwnd = HWND(hwnd_raw as *mut _);
    if let Some((px, py)) = compute_parked_origin(disp, all) {
        let w = disp.phys_w.max(1);
        let h = (disp.phys_h - 1).max(1);
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), px, py, w, h, SWP_NOACTIVATE);
        }
    } else {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// Restores a parked overlay to cover `disp` (inset 1px at bottom for taskbar coexistence) and re-asserts TOPMOST.
pub fn unpark_overlay_window(hwnd_raw: isize, disp: &DisplayInfo) {
    let w = disp.phys_w.max(1);
    let h = (disp.phys_h - 1).max(1);
    set_overlay_physical_bounds(hwnd_raw, disp.phys_x, disp.phys_y, w, h);
}

/// Hides a regular app window (e.g., Settings -> hide to system tray on close).
pub fn hide_window(hwnd_raw: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    unsafe {
        let _ = ShowWindow(HWND(hwnd_raw as *mut _), SW_HIDE);
    }
}

/// Sets the native Win32 window title on `hwnd_raw` (used for taskbar & accessibility identification).
pub fn set_window_title(hwnd_raw: isize, title: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::SetWindowTextW;
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = SetWindowTextW(HWND(hwnd_raw as *mut _), PCWSTR(wide.as_ptr()));
    }
}

/// Restores and activates a hidden or minimized app window.
pub fn show_window_and_focus(hwnd_raw: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Single-instance mutex guard. Keeps the mutex alive for the lifetime of the app.
pub struct SingleInstanceGuard {
    handle: windows::Win32::Foundation::HANDLE,
}

impl SingleInstanceGuard {
    /// Tries to acquire the process-wide single-instance mutex.
    /// Returns `Some(guard)` if this is the primary instance; `None` if another instance is already running
    /// (in which case it attempts to bring the existing Settings window to the foreground).
    pub fn acquire_or_activate_existing() -> Option<Self> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::Win32::UI::WindowsAndMessaging::{
            FindWindowW, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
        };

        let name: Vec<u16> = "Local\\lolPing-rs-SingleInstance\0".encode_utf16().collect();
        let handle = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }.ok()?;
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(handle);
                // Primary path: wake the existing instance via its tray message window (works even when Settings is hidden).
                let tray_cls: Vec<u16> = TRAY_WINDOW_CLASS
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                if let Ok(tray_hwnd) = FindWindowW(PCWSTR(tray_cls.as_ptr()), PCWSTR::null())
                    && !tray_hwnd.0.is_null()
                {
                    let _ = PostMessageW(
                        Some(tray_hwnd),
                        WM_TRAY_ACTIVATE_SETTINGS,
                        WPARAM(0),
                        LPARAM(0),
                    );
                    return None;
                }
                // Fallback path: find Settings window by Win32 title directly.
                for title in ["lolPing 设置\0", "lolPing\0"] {
                    let wide: Vec<u16> = title.encode_utf16().collect();
                    if let Ok(hwnd) = FindWindowW(None, PCWSTR(wide.as_ptr()))
                        && !hwnd.0.is_null()
                    {
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                        break;
                    }
                }
            }
            return None;
        }
        Some(Self { handle })
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

const RUN_REG_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const RUN_REG_VALUE: &str = "lolPing-rs\0";

/// Enables or disables launching `lolPing` automatically at Windows logon (`--hidden` in tray).
pub fn set_launch_at_startup(enabled: bool) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    let subkey: Vec<u16> = RUN_REG_SUBKEY.encode_utf16().collect();
    let val_name: Vec<u16> = RUN_REG_VALUE.encode_utf16().collect();
    let mut hkey = HKEY::default();
    let open_res = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if open_res.is_err() {
        return Err(format!("打开开机启动注册表失败: {:?}", open_res));
    }

    let result = if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("获取程序路径失败: {e}"))?;
        let cmd = format!("\"{}\" --hidden\0", exe.display());
        let wide: Vec<u16> = cmd.encode_utf16().collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
        };
        let r = unsafe { RegSetValueExW(hkey, PCWSTR(val_name.as_ptr()), Some(0), REG_SZ, Some(bytes)) };
        if r.is_err() {
            Err(format!("写入开机启动失败: {:?}", r))
        } else {
            Ok(())
        }
    } else {
        let _ = unsafe { RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr())) };
        Ok(())
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    result
}

/// Checks whether the `HKCU\...\Run\lolPing-rs` startup entry is currently present.
pub fn is_launch_at_startup_enabled() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };
    let subkey: Vec<u16> = RUN_REG_SUBKEY.encode_utf16().collect();
    let val_name: Vec<u16> = RUN_REG_VALUE.encode_utf16().collect();
    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
    }
    .is_err()
    {
        return false;
    }
    let exists = unsafe {
        RegQueryValueExW(hkey, PCWSTR(val_name.as_ptr()), None, None, None, None).is_ok()
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    exists
}

#[derive(Debug, Clone, Default)]
pub struct HookLatencyStats {
    pub samples: u64,
    pub avg_us: f64,
    pub p99_us: f64,
    pub max_us: f64,
}

struct LatencyTracker {
    freq: f64,
    recent_us: Vec<f64>,
    total_samples: u64,
    total_us: f64,
    max_us: f64,
}

impl LatencyTracker {
    fn new() -> Self {
        let mut f = 1i64;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut f);
        }
        Self {
            freq: f.max(1) as f64,
            recent_us: Vec::with_capacity(1024),
            total_samples: 0,
            total_us: 0.0,
            max_us: 0.0,
        }
    }

    fn now_ticks() -> i64 {
        let mut t = 0i64;
        unsafe {
            let _ = QueryPerformanceCounter(&mut t);
        }
        t
    }

    fn record(&mut self, start_ticks: i64) {
        let dt = (Self::now_ticks() - start_ticks).max(0) as f64;
        let us = (dt * 1_000_000.0) / self.freq;
        self.total_samples += 1;
        self.total_us += us;
        if us > self.max_us {
            self.max_us = us;
        }
        if self.recent_us.len() >= 1024 {
            self.recent_us.remove(0);
        }
        self.recent_us.push(us);
    }

    fn snapshot(&self) -> HookLatencyStats {
        let mut sorted = self.recent_us.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let p99 = if sorted.is_empty() {
            0.0
        } else {
            let idx = ((sorted.len() as f64) * 0.99).floor() as usize;
            sorted[idx.min(sorted.len() - 1)]
        };
        HookLatencyStats {
            samples: self.total_samples,
            avg_us: if self.total_samples == 0 {
                0.0
            } else {
                self.total_us / (self.total_samples as f64)
            },
            p99_us: p99,
            max_us: self.max_us,
        }
    }
}

struct WinProbe {
    cached_fg: RefCell<(isize, Option<String>)>,
}

impl WinProbe {
    fn new() -> Self {
        Self {
            cached_fg: RefCell::new((0, None)),
        }
    }
}

impl EnvironmentProbe for WinProbe {
    fn is_fullscreen_at(&self, x: i32, y: i32) -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return false;
            }
            // Never treat our own app windows as fullscreen games.
            let mut fg_pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut fg_pid));
            if fg_pid == GetCurrentProcessId() {
                return false;
            }
            let mut cls = [0u16; 64];
            let len = GetClassNameW(fg, &mut cls);
            if len > 0 {
                let name = String::from_utf16_lossy(&cls[..len as usize]);
                if name.eq_ignore_ascii_case("Progman")
                    || name.eq_ignore_ascii_case("WorkerW")
                    || name.eq_ignore_ascii_case("Shell_TrayWnd")
                {
                    return false;
                }
            }
            let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            let pt_mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            if fg_mon.is_invalid() || fg_mon != pt_mon {
                return false;
            }
            // True exclusive Direct3D fullscreen app/game:
            if let Ok(state) = SHQueryUserNotificationState()
                && state == QUNS_RUNNING_D3D_FULL_SCREEN {
                    println!("[Hook] Fullscreen block: QUNS_RUNNING_D3D_FULL_SCREEN");
                    return true;
                }
            // Maximized desktop apps (Chrome, VS Code, Electron, IDEs) with custom frameless titlebars
            // cover the full monitor when taskbar is auto-hidden — do NOT mistake them for fullscreen games!
            if IsZoomed(fg).as_bool() {
                return false;
            }
            let mut wr = RECT::default();
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetWindowRect(fg, &mut wr).is_err() || !GetMonitorInfoW(fg_mon, &mut mi).as_bool() {
                return false;
            }
            let m = mi.rcMonitor;
            if wr.left > m.left || wr.top > m.top || wr.right < m.right || wr.bottom < m.bottom {
                return false;
            }
            // Non-maximized borderless window covering entire monitor (typical borderless fullscreen game).
            let blocked =
                (GetWindowLongPtrW(fg, GWL_STYLE) & WS_CAPTION.0 as isize) != WS_CAPTION.0 as isize;
            if blocked {
                println!(
                    "[Hook] Fullscreen block: non-zoomed borderless fg=0x{:X} rect=({},{},{},{})",
                    fg.0 as usize, wr.left, wr.top, wr.right, wr.bottom
                );
            }
            blocked
        }
    }

    fn foreground_app_stem(&self) -> Option<String> {
        unsafe {
            let fg = GetForegroundWindow();
            let raw = fg.0 as isize;
            if raw == 0 {
                return None;
            }
            if let Ok(cache) = self.cached_fg.try_borrow()
                && cache.0 == raw {
                    return cache.1.clone();
                }
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if pid == 0 {
                return None;
            }
            let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 512];
            let mut size = buf.len() as u32;
            let stem = if QueryFullProcessImageNameW(
                proc,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buf.as_mut_ptr()),
                &mut size,
            )
            .is_ok()
                && size > 0
            {
                let full = String::from_utf16_lossy(&buf[..size as usize]);
                full.rsplit(['\\', '/']).next().map(|s| s.to_string())
            } else {
                None
            };
            let _ = windows::Win32::Foundation::CloseHandle(proc);
            if let Ok(mut cache) = self.cached_fg.try_borrow_mut() {
                *cache = (raw, stem.clone());
            }
            stem
        }
    }
}

struct HookThreadState {
    sm: InputStateMachine,
    probe: WinProbe,
    action_tx: Sender<SmAction>,
    pending_injects: Vec<InjectEvent>,
    thread_id: u32,
    latency: LatencyTracker,
    shared_stats: Arc<Mutex<HookLatencyStats>>,
    pending_config: Arc<Mutex<Option<InputConfig>>>,
    pending_capture: PendingCaptureSlot,
    capture: Option<ActiveCapture>,
    swallowed_capture_btns: Vec<MouseButton>,
}

thread_local! {
    static HOOK_STATE: RefCell<Option<HookThreadState>> = const { RefCell::new(None) };
}

fn is_extended_vk(code: u32) -> bool {
    matches!(
        code,
        0xA5 | 0xA3 | 0x5B | 0x5C | 0x2D | 0x2E | 0x24 | 0x23 | 0x21 | 0x22 | 0x25 | 0x26 | 0x27 | 0x28
    )
}

fn send_injects(injects: &[InjectEvent]) {
    if injects.is_empty() {
        return;
    }
    let mut inputs = Vec::with_capacity(injects.len());
    for inj in injects {
        match *inj {
            InjectEvent::MouseDown(btn) | InjectEvent::MouseUp(btn) => {
                let down = matches!(inj, InjectEvent::MouseDown(_));
                let (flags, data) = match btn {
                    MouseButton::Left => (
                        if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP },
                        0u32,
                    ),
                    MouseButton::Right => (
                        if down { MOUSEEVENTF_RIGHTDOWN } else { MOUSEEVENTF_RIGHTUP },
                        0u32,
                    ),
                    MouseButton::Middle => (
                        if down { MOUSEEVENTF_MIDDLEDOWN } else { MOUSEEVENTF_MIDDLEUP },
                        0u32,
                    ),
                    MouseButton::X1 => (
                        if down { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP },
                        XBUTTON1 as u32,
                    ),
                    MouseButton::X2 => (
                        if down { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP },
                        XBUTTON2 as u32,
                    ),
                };
                inputs.push(INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: data,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: SELF_INJECT_MARKER,
                        },
                    },
                });
            }
            InjectEvent::KeyDown(vk_code) | InjectEvent::KeyUp(vk_code) => {
                let up = matches!(inj, InjectEvent::KeyUp(_));
                let scan = unsafe { MapVirtualKeyW(vk_code, MAPVK_VK_TO_VSC) } as u16;
                let mut flags = if up { KEYEVENTF_KEYUP } else { Default::default() };
                if is_extended_vk(vk_code) {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(vk_code as u16),
                            wScan: scan,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: SELF_INJECT_MARKER,
                        },
                    },
                });
            }
        }
    }
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn is_modifier_vk(code: u32) -> bool {
    matches!(
        code,
        vk::CONTROL
            | vk::LCONTROL
            | vk::RCONTROL
            | vk::MENU
            | vk::LMENU
            | vk::RMENU
            | vk::SHIFT
            | vk::LSHIFT
            | vk::RSHIFT
            | vk::LWIN
            | vk::RWIN
    )
}

fn build_capture_chord(keys: &[bool; 256], key: Option<u32>, distinguish_sides: bool) -> KeyChord {
    let side = |l: bool, r: bool| -> ModifierSide {
        if distinguish_sides {
            match (l, r) {
                (true, false) => ModifierSide::Left,
                (false, true) => ModifierSide::Right,
                (true, true) => ModifierSide::Any,
                (false, false) => ModifierSide::None,
            }
        } else if l || r {
            ModifierSide::Any
        } else {
            ModifierSide::None
        }
    };
    let mods = ModifierSpec {
        ctrl: side(
            keys[vk::LCONTROL as usize] || keys[vk::CONTROL as usize],
            keys[vk::RCONTROL as usize],
        ),
        alt: side(
            keys[vk::LMENU as usize] || keys[vk::MENU as usize],
            keys[vk::RMENU as usize],
        ),
        shift: side(
            keys[vk::LSHIFT as usize] || keys[vk::SHIFT as usize],
            keys[vk::RSHIFT as usize],
        ),
        win: side(keys[vk::LWIN as usize], keys[vk::RWIN as usize]),
    };
    KeyChord { mods, key }
}

fn queue_menu_mask_if_needed(st: &mut HookThreadState, chord: KeyChord) {
    if chord.mods.alt != ModifierSide::None || chord.mods.win != ModifierSide::None {
        st.pending_injects.push(InjectEvent::KeyDown(vk::NONAME_MASK));
        st.pending_injects.push(InjectEvent::KeyUp(vk::NONAME_MASK));
        unsafe {
            let _ = PostThreadMessageW(st.thread_id, WM_LP_INJECT, WPARAM(0), LPARAM(0));
        }
    }
}

fn process_hook_event(ev: InputEvent) -> bool {
    let t0 = LatencyTracker::now_ticks();
    HOOK_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(st) = guard.as_mut() else {
            return false;
        };

        // Keep OS mouse-button symmetry for any MouseDown swallowed during capture
        if !ev.self_injected
            && let InputKind::MouseUp(btn) = ev.kind
                && let Some(pos) = st.swallowed_capture_btns.iter().position(|b| *b == btn) {
                    st.swallowed_capture_btns.remove(pos);
                    return true;
                }

        // Live shortcut / mouse-chord recording mode
        if !ev.self_injected && st.capture.is_some() {
            match ev.kind {
                InputKind::MouseMove => return false,
                InputKind::KeyDown(code) => {
                    if code == vk::ESCAPE {
                        if let Some(cap) = st.capture.take() {
                            let _ = cap.tx.send(CaptureEvent::Cancelled);
                        }
                        return true;
                    }
                    let mut finish_chord: Option<(KeyChord, Sender<CaptureEvent>)> = None;
                    if let Some(cap) = st.capture.as_mut() {
                        if (code as usize) < 256 {
                            cap.keys_down[code as usize] = true;
                        }
                        if !is_modifier_vk(code) {
                            if cap.opts.allow_mouse {
                                cap.pending_non_mod_vk = Some(code);
                            } else {
                                let chord = build_capture_chord(
                                    &cap.keys_down,
                                    Some(code),
                                    cap.opts.distinguish_sides,
                                );
                                finish_chord = Some((chord, cap.tx.clone()));
                            }
                        }
                    }
                    if let Some((chord, tx)) = finish_chord {
                        st.capture = None;
                        queue_menu_mask_if_needed(st, chord);
                        let _ = tx.send(CaptureEvent::KeyChord(chord));
                    }
                    return !is_modifier_vk(code);
                }
                InputKind::KeyUp(code) => {
                    let mut finish_chord: Option<(KeyChord, Sender<CaptureEvent>)> = None;
                    if let Some(cap) = st.capture.as_mut() {
                        if cap.pending_non_mod_vk == Some(code) {
                            let chord = build_capture_chord(
                                &cap.keys_down,
                                Some(code),
                                cap.opts.distinguish_sides,
                            );
                            finish_chord = Some((chord, cap.tx.clone()));
                        }
                        if (code as usize) < 256 {
                            cap.keys_down[code as usize] = false;
                        }
                    }
                    if let Some((chord, tx)) = finish_chord {
                        st.capture = None;
                        queue_menu_mask_if_needed(st, chord);
                        let _ = tx.send(CaptureEvent::KeyChord(chord));
                        return true;
                    }
                    return false;
                }
                InputKind::MouseDown(btn) => {
                    let mut finish_mouse: Option<(KeyChord, MouseButton, Sender<CaptureEvent>)> =
                        None;
                    if let Some(cap) = st.capture.as_ref()
                        && cap.opts.allow_mouse {
                            let chord = build_capture_chord(
                                &cap.keys_down,
                                cap.pending_non_mod_vk,
                                cap.opts.distinguish_sides,
                            );
                            // Allow bare Left click to pass through so user can click "Cancel" in UI
                            // without locking out their left mouse button; any modified Left click or
                            // any Right/Middle/X1/X2 click is captured immediately!
                            if btn == MouseButton::Left && chord.is_empty() {
                                return false;
                            }
                            finish_mouse = Some((chord, btn, cap.tx.clone()));
                        }
                    if let Some((chord, btn, tx)) = finish_mouse {
                        st.capture = None;
                        st.swallowed_capture_btns.push(btn);
                        queue_menu_mask_if_needed(st, chord);
                        let _ = tx.send(CaptureEvent::MouseChord { chord, button: btn });
                        return true;
                    }
                    return false;
                }
                InputKind::MouseUp(_) => return false,
            }
        }

        let r = st.sm.on_event(ev, &st.probe);
        for act in r.actions {
            let _ = st.action_tx.send(act);
        }
        if !r.injects.is_empty() {
            st.pending_injects.extend(r.injects);
            unsafe {
                let _ = PostThreadMessageW(st.thread_id, WM_LP_INJECT, WPARAM(0), LPARAM(0));
            }
        }
        st.latency.record(t0);
        if (st.latency.total_samples <= 4 || st.latency.total_samples % 32 == 0)
            && let Ok(mut shared) = st.shared_stats.try_lock() {
                *shared = st.latency.snapshot();
            }
        r.swallow
    })
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let self_inj = info.dwExtraInfo == SELF_INJECT_MARKER
            || (info.flags & LLMHF_INJECTED) != 0 && info.dwExtraInfo == SELF_INJECT_MARKER;
        let msg = wparam.0 as u32;
        let kind = match msg {
            WM_MOUSEMOVE => Some(InputKind::MouseMove),
            WM_LBUTTONDOWN => Some(InputKind::MouseDown(MouseButton::Left)),
            WM_LBUTTONUP => Some(InputKind::MouseUp(MouseButton::Left)),
            WM_RBUTTONDOWN => Some(InputKind::MouseDown(MouseButton::Right)),
            WM_RBUTTONUP => Some(InputKind::MouseUp(MouseButton::Right)),
            WM_MBUTTONDOWN => Some(InputKind::MouseDown(MouseButton::Middle)),
            WM_MBUTTONUP => Some(InputKind::MouseUp(MouseButton::Middle)),
            WM_XBUTTONDOWN => {
                let hi = ((info.mouseData >> 16) & 0xFFFF) as u16;
                if hi == XBUTTON1 {
                    Some(InputKind::MouseDown(MouseButton::X1))
                } else if hi == XBUTTON2 {
                    Some(InputKind::MouseDown(MouseButton::X2))
                } else {
                    None
                }
            }
            WM_XBUTTONUP => {
                let hi = ((info.mouseData >> 16) & 0xFFFF) as u16;
                if hi == XBUTTON1 {
                    Some(InputKind::MouseUp(MouseButton::X1))
                } else if hi == XBUTTON2 {
                    Some(InputKind::MouseUp(MouseButton::X2))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(kind) = kind {
            let ev = InputEvent {
                kind,
                x: info.pt.x,
                y: info.pt.y,
                self_injected: self_inj,
                time_ms: info.time as u64,
            };
            if process_hook_event(ev) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let self_inj = info.dwExtraInfo == SELF_INJECT_MARKER
            || (info.flags.0 & LLKHF_INJECTED.0) != 0 && info.dwExtraInfo == SELF_INJECT_MARKER;
        let msg = wparam.0 as u32;
        let kind = match msg {
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(InputKind::KeyDown(info.vkCode)),
            WM_KEYUP | WM_SYSKEYUP => Some(InputKind::KeyUp(info.vkCode)),
            _ => None,
        };
        if let Some(kind) = kind {
            let ev = InputEvent {
                kind,
                x: 0,
                y: 0,
                self_injected: self_inj,
                time_ms: info.time as u64,
            };
            if process_hook_event(ev) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

pub struct HookHandle {
    thread_id: u32,
    join: Option<thread::JoinHandle<()>>,
    stats: Arc<Mutex<HookLatencyStats>>,
    pending_config: Arc<Mutex<Option<InputConfig>>>,
    pending_capture: PendingCaptureSlot,
}

impl HookHandle {
    pub fn spawn(
        config: InputConfig,
        action_tx: Sender<SmAction>,
    ) -> Result<Self, String> {
        let (tid_tx, tid_rx) = mpsc::channel::<Result<u32, String>>();
        let stats = Arc::new(Mutex::new(HookLatencyStats::default()));
        let pending_config = Arc::new(Mutex::new(None));
        let pending_capture = Arc::new(Mutex::new(None));
        let stats_clone = Arc::clone(&stats);
        let cfg_clone = Arc::clone(&pending_config);
        let cap_clone = Arc::clone(&pending_capture);

        let join = thread::Builder::new()
            .name("lolping-win-hook".into())
            .spawn(move || unsafe {
                let _ = SetThreadPriority(
                    windows::Win32::System::Threading::GetCurrentThread(),
                    THREAD_PRIORITY_HIGHEST,
                );
                let tid = GetCurrentThreadId();
                HOOK_STATE.with(|cell| {
                    *cell.borrow_mut() = Some(HookThreadState {
                        sm: InputStateMachine::new(config),
                        probe: WinProbe::new(),
                        action_tx,
                        pending_injects: Vec::new(),
                        thread_id: tid,
                        latency: LatencyTracker::new(),
                        shared_stats: stats_clone,
                        pending_config: cfg_clone,
                        pending_capture: cap_clone,
                        capture: None,
                        swallowed_capture_btns: Vec::new(),
                    });
                });

                // Ensure this thread has a Win32 message queue before installing low-level hooks.
                let mut init_msg = MSG::default();
                let _ = PeekMessageW(&mut init_msg, None, WM_USER, WM_USER, PM_NOREMOVE);
                let hmod = GetModuleHandleW(None).ok().map(Into::into);

                let m_hook: Result<HHOOK, _> =
                    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0);
                let k_hook: Result<HHOOK, _> =
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0);

                match (m_hook, k_hook) {
                    (Ok(mh), Ok(kh)) => {
                        let _ = SetTimer(None, WATCHDOG_TIMER_ID, 500, None);
                        let _ = tid_tx.send(Ok(tid));
                        let mut msg = MSG::default();
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            match msg.message {
                                WM_LP_INJECT => {
                                    let batch = HOOK_STATE.with(|cell| {
                                        cell.borrow_mut()
                                            .as_mut()
                                            .map(|st| std::mem::take(&mut st.pending_injects))
                                            .unwrap_or_default()
                                    });
                                    send_injects(&batch);
                                }
                                WM_LP_CONFIG => {
                                    HOOK_STATE.with(|cell| {
                                        if let Some(st) = cell.borrow_mut().as_mut()
                                            && let Ok(mut g) = st.pending_config.lock()
                                                && let Some(new_cfg) = g.take() {
                                                    let r = st.sm.set_config(new_cfg);
                                                    for act in r.actions {
                                                        let _ = st.action_tx.send(act);
                                                    }
                                                }
                                    });
                                }
                                WM_LP_CAPTURE => {
                                    HOOK_STATE.with(|cell| {
                                        if let Some(st) = cell.borrow_mut().as_mut()
                                            && let Ok(mut g) = st.pending_capture.lock()
                                                && let Some(req) = g.take() {
                                                    st.capture = req.map(|(opts, tx)| {
                                                        ActiveCapture {
                                                            opts,
                                                            tx,
                                                            keys_down: [false; 256],
                                                            pending_non_mod_vk: None,
                                                        }
                                                    });
                                                }
                                    });
                                }
                                WM_TIMER => {
                                    HOOK_STATE.with(|cell| {
                                        if let Some(st) = cell.borrow_mut().as_mut() {
                                            st.sm.sync_key_states(|vk_code| {
                                                (GetAsyncKeyState(vk_code as i32) as u16 & 0x8000)
                                                    != 0
                                            });
                                        }
                                    });
                                }
                                _ => {
                                    let _ = TranslateMessage(&msg);
                                    DispatchMessageW(&msg);
                                }
                            }
                        }
                        let _ = KillTimer(None, WATCHDOG_TIMER_ID);
                        let _ = UnhookWindowsHookEx(mh);
                        let _ = UnhookWindowsHookEx(kh);
                    }
                    (m, k) => {
                        if let Ok(mh) = m {
                            let _ = UnhookWindowsHookEx(mh);
                        }
                        if let Ok(kh) = k {
                            let _ = UnhookWindowsHookEx(kh);
                        }
                        let _ = tid_tx.send(Err("Failed to install WH_MOUSE_LL/WH_KEYBOARD_LL".into()));
                    }
                }
                HOOK_STATE.with(|cell| *cell.borrow_mut() = None);
            })
            .map_err(|e| format!("failed to spawn hook thread: {e}"))?;

        let thread_id = tid_rx
            .recv()
            .map_err(|_| "hook thread exited before ready".to_string())??;
        Ok(Self {
            thread_id,
            join: Some(join),
            stats,
            pending_config,
            pending_capture,
        })
    }

    pub fn start_capture(&self, opts: CaptureOptions) -> mpsc::Receiver<CaptureEvent> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut g) = self.pending_capture.lock() {
            *g = Some(Some((opts, tx)));
        }
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_LP_CAPTURE, WPARAM(0), LPARAM(0));
        }
        rx
    }

    pub fn stop_capture(&self) {
        if let Ok(mut g) = self.pending_capture.lock() {
            *g = Some(None);
        }
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_LP_CAPTURE, WPARAM(0), LPARAM(0));
        }
    }

    pub fn update_config(&self, cfg: InputConfig) {
        if let Ok(mut g) = self.pending_config.lock() {
            *g = Some(cfg);
        }
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_LP_CONFIG, WPARAM(0), LPARAM(0));
        }
    }

    pub fn latency_stats(&self) -> HookLatencyStats {
        self.stats.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

/// Opens a native Windows file picker for PNG / WebP / GIF / JPG images.
pub fn pick_image_file_dialog() -> Option<std::path::PathBuf> {
    open_file_dialog_with_filter(
        "选择信号、喷漆或表情图片",
        "图片文件 (*.png;*.webp;*.gif;*.jpg)\0*.png;*.webp;*.gif;*.jpg\0所有文件 (*.*)\0*.*\0\0",
    )
}

/// Opens a native Windows file picker for custom audio clips (WAV / MP3 / OGG / FLAC).
pub fn pick_audio_file_dialog() -> Option<std::path::PathBuf> {
    open_file_dialog_with_filter(
        "选择自定义音效文件",
        "音频文件 (*.wav;*.mp3;*.ogg;*.flac)\0*.wav;*.mp3;*.ogg;*.flac\0所有文件 (*.*)\0*.*\0\0",
    )
}

/// Opens a native Windows file picker for importing either a `.zip` migration bundle or `.toml` config.
pub fn pick_import_bundle_dialog() -> Option<std::path::PathBuf> {
    open_file_dialog_with_filter(
        "导入 lolPing 配置或迁移包",
        "lolPing 配置与迁移包 (*.zip;*.toml)\0*.zip;*.toml\0迁移包 (*.zip)\0*.zip\0配置文件 (*.toml)\0*.toml\0所有文件 (*.*)\0*.*\0\0",
    )
}

/// Opens a native Windows save dialog for exporting a `.zip` configuration migration bundle.
pub fn pick_export_bundle_dialog(default_name: &str) -> Option<std::path::PathBuf> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::UI::Controls::Dialogs::{
        GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut file_buf = [0u16; 1024];
    for (dst, src) in file_buf.iter_mut().zip(default_name.encode_utf16()) {
        *dst = src;
    }
    let filter: Vec<u16> = "lolPing 迁移包 (*.zip)\0*.zip\0所有文件 (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "导出 lolPing 完整迁移包\0".encode_utf16().collect();
    let def_ext: Vec<u16> = "zip\0".encode_utf16().collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(def_ext.as_ptr()),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let ok = unsafe { GetSaveFileNameW(&mut ofn).as_bool() };
    if !ok {
        return None;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    let path_str = String::from_utf16_lossy(&file_buf[..end]);
    (!path_str.is_empty()).then(|| std::path::PathBuf::from(path_str))
}

fn open_file_dialog_with_filter(title_str: &str, filter_str: &str) -> Option<std::path::PathBuf> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut file_buf = [0u16; 1024];
    let filter: Vec<u16> = filter_str.encode_utf16().collect();
    let title: Vec<u16> = title_str
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if !ok {
        return None;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    let path_str = String::from_utf16_lossy(&file_buf[..end]);
    if path_str.is_empty() {
        None
    } else {
        Some(std::path::PathBuf::from(path_str))
    }
}

/// Enumerates deduplicated process stems of visible titled desktop apps (for the App Exceptions picker).
pub fn list_running_apps() -> Vec<String> {
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, IsWindowVisible};

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lparam.0 as *mut Vec<String>) };
        if out.len() >= 48 {
            return BOOL(0);
        }
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            if (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize) != 0 {
                return BOOL(1);
            }
            if GetWindowTextLengthW(hwnd) <= 0 {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == GetCurrentProcessId() {
                return BOOL(1);
            }
            let Ok(proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return BOOL(1);
            };
            let mut buf = [0u16; 512];
            let mut size = buf.len() as u32;
            let name = if QueryFullProcessImageNameW(
                proc,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buf.as_mut_ptr()),
                &mut size,
            )
            .is_ok()
                && size > 0
            {
                let full = String::from_utf16_lossy(&buf[..size as usize]);
                full.rsplit(['\\', '/'])
                    .next()
                    .map(|s| s.strip_suffix(".exe").or_else(|| s.strip_suffix(".EXE")).unwrap_or(s).to_string())
            } else {
                None
            };
            let _ = windows::Win32::Foundation::CloseHandle(proc);
            if let Some(stem) = name {
                let low = stem.to_ascii_lowercase();
                if !matches!(
                    low.as_str(),
                    "explorer" | "applicationframehost" | "textinputhost" | "shellexperiencehost" | "searchhost"
                ) && !out.iter().any(|x| x.eq_ignore_ascii_case(&stem))
                {
                    out.push(stem);
                }
            }
        }
        BOOL(1)
    }

    let mut apps: Vec<String> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut apps as *mut Vec<String> as isize));
    }
    apps.sort_by_key(|a| a.to_ascii_lowercase());
    apps
}

/// Injects a +1px then -1px mouse nudge (net 0px displacement, no click) for automated hook-liveness verification.
pub fn send_noop_mouse_move_probe() -> u32 {
    let make = |dx: i32| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy: 0,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let a = unsafe { SendInput(&[make(1)], std::mem::size_of::<INPUT>() as i32) };
    thread::sleep(std::time::Duration::from_millis(20));
    let b = unsafe { SendInput(&[make(-1)], std::mem::size_of::<INPUT>() as i32) };
    a + b
}

impl Drop for HookHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
