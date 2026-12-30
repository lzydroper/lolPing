use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use lolping_win_hook::{TRAY_WINDOW_CLASS, WM_TRAY_ACTIVATE_SETTINGS};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW, LoadImageW, PostMessageW,
    RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, CW_USEDEFAULT, HICON,
    IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTSIZE, LR_LOADFROMFILE, MF_SEPARATOR, MF_STRING, MSG,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_COMMAND, WM_LBUTTONUP, WM_QUIT, WM_RBUTTONUP,
    WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

const WM_TRAY_CALLBACK: u32 = WM_APP + 10;
const TRAY_ICON_ID: u32 = 1;

const MENU_OPEN_SETTINGS: usize = 1001;
const MENU_TOGGLE_ENABLED: usize = 1002;
const MENU_CLEAR_SPRAYS: usize = 1003;
const MENU_QUIT: usize = 1004;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    OpenSettings,
    ToggleEnabled,
    ClearAllSprays,
    Quit,
}

thread_local! {
    static TRAY_TX: std::cell::RefCell<Option<Sender<TrayCommand>>> = const { std::cell::RefCell::new(None) };
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_ACTIVATE_SETTINGS => {
            TRAY_TX.with(|c| {
                if let Some(tx) = c.borrow().as_ref() {
                    let _ = tx.send(TrayCommand::OpenSettings);
                }
            });
            LRESULT(0)
        }
        WM_TRAY_CALLBACK => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                TRAY_TX.with(|c| {
                    if let Some(tx) = c.borrow().as_ref() {
                        let _ = tx.send(TrayCommand::OpenSettings);
                    }
                });
            } else if ev == WM_RBUTTONUP {
                unsafe {
                    if let Ok(menu) = CreatePopupMenu() {
                        let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN_SETTINGS, w!("打开设置…"));
                        let _ = AppendMenuW(menu, MF_STRING, MENU_TOGGLE_ENABLED, w!("启用 / 暂停"));
                        let _ = AppendMenuW(menu, MF_STRING, MENU_CLEAR_SPRAYS, w!("清空全部喷漆"));
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("退出 lolPing"));
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = SetForegroundWindow(hwnd);
                        let _ = TrackPopupMenu(
                            menu,
                            TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                            pt.x,
                            pt.y,
                            Some(0),
                            hwnd,
                            None,
                        );
                        let _ = DestroyMenu(menu);
                    }
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let cmd = match id {
                MENU_OPEN_SETTINGS => Some(TrayCommand::OpenSettings),
                MENU_TOGGLE_ENABLED => Some(TrayCommand::ToggleEnabled),
                MENU_CLEAR_SPRAYS => Some(TrayCommand::ClearAllSprays),
                MENU_QUIT => Some(TrayCommand::Quit),
                _ => None,
            };
            if let Some(cmd) = cmd {
                TRAY_TX.with(|c| {
                    if let Some(tx) = c.borrow().as_ref() {
                        let _ = tx.send(cmd);
                    }
                });
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub struct TrayHandle {
    hwnd: isize,
    join: Option<thread::JoinHandle<()>>,
}

impl TrayHandle {
    pub fn spawn(icon_path: Option<PathBuf>, tx: Sender<TrayCommand>) -> Option<Self> {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<isize>();
        let join = thread::Builder::new()
            .name("lolping-tray".into())
            .spawn(move || unsafe {
                TRAY_TX.with(|c| *c.borrow_mut() = Some(tx));
                let hinst = GetModuleHandleW(None).unwrap_or_default();
                let cls_wide: Vec<u16> = TRAY_WINDOW_CLASS
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let cls_name = PCWSTR(cls_wide.as_ptr());
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(tray_wnd_proc),
                    hInstance: hinst.into(),
                    lpszClassName: cls_name,
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);
                let Ok(hwnd) = CreateWindowExW(
                    Default::default(),
                    cls_name,
                    w!("lolPing Tray"),
                    WS_OVERLAPPEDWINDOW,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    0,
                    0,
                    None,
                    None,
                    Some(hinst.into()),
                    None,
                ) else {
                    let _ = ready_tx.send(0);
                    return;
                };

                // Prefer the embedded Win32 icon resource (ID 1 from winresource in build.rs)
                // so the portable package never requires an external build/icon.ico on disk.
                let embedded_icon = LoadIconW(Some(hinst.into()), PCWSTR(std::ptr::dangling::<u16>())).ok();
                let hicon: HICON = embedded_icon
                    .or_else(|| {
                        icon_path.and_then(|p| {
                            let wide: Vec<u16> = p
                                .to_string_lossy()
                                .encode_utf16()
                                .chain(std::iter::once(0))
                                .collect();
                            LoadImageW(
                                None,
                                PCWSTR(wide.as_ptr()),
                                IMAGE_ICON,
                                0,
                                0,
                                LR_LOADFROMFILE | LR_DEFAULTSIZE,
                            )
                            .ok()
                            .map(|h| HICON(h.0))
                        })
                    })
                    .unwrap_or_else(|| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());

                let mut nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: hwnd,
                    uID: TRAY_ICON_ID,
                    uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                    uCallbackMessage: WM_TRAY_CALLBACK,
                    hIcon: hicon,
                    ..Default::default()
                };
                let tip: Vec<u16> = "lolPing".encode_utf16().collect();
                for (dst, &src) in nid.szTip.iter_mut().zip(tip.iter()) {
                    *dst = src;
                }
                let _ = Shell_NotifyIconW(NIM_ADD, &nid);
                let _ = ready_tx.send(hwnd.0 as isize);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                let _ = DestroyWindow(hwnd);
                TRAY_TX.with(|c| *c.borrow_mut() = None);
            })
            .ok()?;

        let hwnd = ready_rx.recv().ok()?;
        if hwnd == 0 {
            return None;
        }
        Some(Self {
            hwnd,
            join: Some(join),
        })
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        if self.hwnd != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.hwnd as *mut _)),
                    WM_QUIT,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
