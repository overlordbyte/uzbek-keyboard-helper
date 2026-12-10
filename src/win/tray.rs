//! Notification-area (tray) icon, written directly against the Win32 API to
//! keep the binary small.
//!
//! The tray window doubles as the hook thread's control window: closing it
//! ends that thread's message loop.

use std::{cell::RefCell, io, sync::Arc};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Shell::{
            NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
            NOTIFYICONDATAW, Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
            DestroyMenu, DestroyWindow, GetCursorPos, GetSystemMetrics, HICON, IsWindow,
            MF_CHECKED, MF_SEPARATOR, MF_STRING, PostMessageW, PostQuitMessage, RegisterClassW,
            RegisterWindowMessageW, SM_CXSMICON, SetForegroundWindow, SetMenuDefaultItem,
            TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_CLOSE,
            WM_DESTROY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
        },
    },
};

use uzbek_keyboard_helper::{
    icon,
    shared::{Command, Shared},
};

use super::{copy_wide, wide};

/// Window class name, also used by a second instance to find this one.
pub const WINDOW_CLASS: &str = "UzbekKeyboardHelper.Control";

/// Tray icon callback.
const WM_APP_TRAY: u32 = WM_APP + 1;
/// Another instance asks us to show the window.
pub const WM_APP_SHOW: u32 = WM_APP + 2;
/// Settings changed: refresh icon and tooltip.
pub const WM_APP_REFRESH: u32 = WM_APP + 3;
/// The window was hidden to the tray: show a one-time hint.
pub const WM_APP_BALLOON: u32 = WM_APP + 4;

const ICON_ID: u32 = 1;
const MENU_SHOW: usize = 1;
const MENU_TOGGLE: usize = 2;
const MENU_QUIT: usize = 3;

struct TrayState {
    shared: Arc<Shared>,
    active_icon: HICON,
    paused_icon: HICON,
    taskbar_created: u32,
    balloon_shown: bool,
}

thread_local! {
    static TRAY: RefCell<Option<TrayState>> = const { RefCell::new(None) };
}

/// Owns the tray window and icon. Must be created and dropped on the hook thread.
pub struct Tray {
    hwnd: HWND,
}

impl Tray {
    pub fn new(shared: Arc<Shared>) -> io::Result<Tray> {
        let class = wide(WINDOW_CLASS);
        let title = wide("O'zbek Keyboard Helper");
        // SAFETY: the class and window use our own window procedure and
        // static, NUL-terminated names.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            // A hidden top-level window (not message-only) so it receives the
            // "TaskbarCreated" broadcast after Explorer restarts.
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }

        // SAFETY: plain metric query; icons are destroyed in Drop.
        let (size, taskbar_created) = unsafe {
            (
                GetSystemMetrics(SM_CXSMICON).clamp(16, 64) as usize,
                RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            )
        };
        TRAY.set(Some(TrayState {
            shared,
            active_icon: create_icon(size, true),
            paused_icon: create_icon(size, false),
            taskbar_created,
            balloon_shown: false,
        }));

        update_icon(hwnd, NIM_ADD);
        Ok(Tray { hwnd })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: the window belongs to this thread.
        unsafe {
            if IsWindow(self.hwnd) != 0 {
                DestroyWindow(self.hwnd);
            }
        }
        if let Some(state) = TRAY.take() {
            // SAFETY: icons were created by us and are no longer used.
            unsafe {
                DestroyIcon(state.active_icon);
                DestroyIcon(state.paused_icon);
            }
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_TRAY => match lparam as u32 {
            WM_LBUTTONUP => send(Command::ShowWindow),
            WM_RBUTTONUP => show_menu(hwnd),
            _ => {}
        },
        WM_APP_SHOW => send(Command::ShowWindow),
        WM_APP_REFRESH => update_icon(hwnd, NIM_MODIFY),
        WM_APP_BALLOON => show_balloon_once(hwnd),
        WM_CLOSE => {
            // SAFETY: destroying our own window.
            unsafe { DestroyWindow(hwnd) };
        }
        WM_DESTROY => {
            remove_icon(hwnd);
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
        }
        _ if msg != 0 && msg == taskbar_created() => update_icon(hwnd, NIM_ADD),
        // SAFETY: default handling for everything else.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    0
}

fn with_state<R>(f: impl FnOnce(&mut TrayState) -> R) -> Option<R> {
    TRAY.try_with(|t| t.try_borrow_mut().ok().and_then(|mut t| t.as_mut().map(f)))
        .ok()
        .flatten()
}

fn send(command: Command) {
    with_state(|s| s.shared.send(command));
}

fn taskbar_created() -> u32 {
    with_state(|s| s.taskbar_created).unwrap_or(0)
}

fn base_data(hwnd: HWND) -> NOTIFYICONDATAW {
    // SAFETY: NOTIFYICONDATAW is plain data; zero is a valid initial state.
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = ICON_ID;
    data
}

fn update_icon(hwnd: HWND, message: u32) {
    let Some((icon, enabled)) = with_state(|s| {
        let enabled = s.shared.enabled();
        (
            if enabled {
                s.active_icon
            } else {
                s.paused_icon
            },
            enabled,
        )
    }) else {
        return;
    };

    let mut data = base_data(hwnd);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = WM_APP_TRAY;
    data.hIcon = icon;
    let tip = if enabled {
        "O'zbek Keyboard Helper — yoqilgan"
    } else {
        "O'zbek Keyboard Helper — to'xtatilgan"
    };
    copy_wide(&mut data.szTip, tip);
    // SAFETY: `data` is fully initialised for the flags set.
    unsafe { Shell_NotifyIconW(message, &data) };
}

fn remove_icon(hwnd: HWND) {
    let data = base_data(hwnd);
    // SAFETY: deleting our own icon id.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
}

fn show_balloon_once(hwnd: HWND) {
    let first = with_state(|s| !std::mem::replace(&mut s.balloon_shown, true)).unwrap_or(false);
    if !first {
        return;
    }
    let mut data = base_data(hwnd);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_INFO;
    copy_wide(&mut data.szInfoTitle, "Dastur fonda ishlamoqda");
    copy_wide(
        &mut data.szInfo,
        "Oynani qayta ochish yoki dasturdan chiqish uchun bu belgini bosing.",
    );
    // SAFETY: `data` is fully initialised for NIF_INFO.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}

fn show_menu(hwnd: HWND) {
    let Some(enabled) = with_state(|s| s.shared.enabled()) else {
        return;
    };
    let show = wide("Oynani ochish");
    let toggle = wide("Yoqilgan");
    let quit = wide("Chiqish");

    // SAFETY: the menu is created, shown modally and destroyed here. The
    // thread-local state is not borrowed while the modal loop runs.
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, MENU_SHOW, show.as_ptr());
        AppendMenuW(
            menu,
            MF_STRING | if enabled { MF_CHECKED } else { 0 },
            MENU_TOGGLE,
            toggle.as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, MENU_QUIT, quit.as_ptr());
        SetMenuDefaultItem(menu, MENU_SHOW as u32, 0);

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        // Required so the menu closes when the user clicks elsewhere.
        SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        chosen as usize
    };

    match chosen {
        MENU_SHOW => send(Command::ShowWindow),
        MENU_TOGGLE => send(Command::ToggleEnabled),
        MENU_QUIT => send(Command::Quit),
        _ => {}
    }
}

/// Builds an HICON from the code-drawn flag.
fn create_icon(size: usize, active: bool) -> HICON {
    // 32-bit BGRA colour data; the AND mask is ignored when alpha is present
    // but must still be supplied (1 bit per pixel, rows padded to 16 bits).
    let rgba = icon::rgba(size, active);
    let bgra: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| [b, g, r, a])
        .collect();
    let mask = vec![0u8; size.div_ceil(16) * 2 * size];
    // SAFETY: buffers match the declared size and bit depths.
    unsafe {
        CreateIcon(
            GetModuleHandleW(std::ptr::null()),
            size as i32,
            size as i32,
            1,
            32,
            mask.as_ptr(),
            bgra.as_ptr(),
        )
    }
}
