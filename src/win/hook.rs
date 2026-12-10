//! Global low-level keyboard and mouse hooks.
//!
//! Both hooks and the tray window live on one dedicated thread that runs a
//! message loop, as Windows requires for low-level hooks. Raw key events are
//! translated into engine [`Input`]s here; everything about *what* to replace
//! is decided by the platform-independent [`Engine`].

use std::{
    cell::RefCell,
    io,
    sync::{Arc, mpsc},
    thread::JoinHandle,
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, GetKeyState, GetKeyboardLayout, INPUT, INPUT_0, INPUT_KEYBOARD,
            KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, ToUnicodeEx, VIRTUAL_KEY,
            VK_APPS, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
            VK_MENU, VK_NUMLOCK, VK_PACKET, VK_PROCESSKEY, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
            VK_RWIN, VK_SCROLL, VK_SHIFT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, HC_ACTION, HHOOK,
            KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, PostMessageW, SetWindowsHookExW,
            TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_CLOSE,
            WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
            WM_XBUTTONDOWN,
        },
    },
};

use uzbek_keyboard_helper::{
    engine::{Action, Edit, Engine, Input},
    rules::is_apostrophe,
    shared::Shared,
};

use super::{foreground, tray::Tray};

/// Tag on every event we inject, so the hook can recognise and skip it.
/// Same value as v1 ("UZKH").
const INJECTED_MARKER: usize = 0x555A_4B48;

/// `ToUnicodeEx` flag: do not change the keyboard state (Windows 10 1607+).
/// Without it, translating a key would break dead keys in the target app.
const TO_UNICODE_NO_STATE_CHANGE: u32 = 0x4;

/// Handle to the hook thread.
pub struct HookThread {
    control: usize,
    join: Option<JoinHandle<()>>,
}

impl HookThread {
    /// Starts the hook thread and waits until the hooks are installed.
    pub fn spawn(shared: Arc<Shared>) -> io::Result<HookThread> {
        let (tx, rx) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name("keyboard-hook".into())
            .spawn(move || run(shared, tx))?;

        match rx.recv() {
            Ok(Ok(control)) => Ok(HookThread {
                control,
                join: Some(join),
            }),
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(_) => Err(io::Error::other("hook thread exited during start-up")),
        }
    }

    /// The window that receives tray and control messages.
    pub fn control_window(&self) -> HWND {
        self.control as HWND
    }

    /// Asks the thread to refresh the tray icon after a settings change.
    pub fn notify_settings_changed(&self) {
        self.post(super::tray::WM_APP_REFRESH);
    }

    /// Shows a one-time balloon telling the user the program keeps running.
    pub fn notify_hidden_to_tray(&self) {
        self.post(super::tray::WM_APP_BALLOON);
    }

    fn post(&self, msg: u32) {
        // SAFETY: posting to our own window; fails harmlessly if it is gone.
        unsafe { PostMessageW(self.control_window(), msg, 0, 0) };
    }
}

impl Drop for HookThread {
    fn drop(&mut self) {
        // Closing the control window ends the thread's message loop.
        self.post(WM_CLOSE);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn run(shared: Arc<Shared>, ready: mpsc::Sender<io::Result<usize>>) {
    let tray = match Tray::new(shared.clone()) {
        Ok(tray) => tray,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };

    // SAFETY: hook procedures are valid `extern "system"` functions for the
    // lifetime of the program; the module handle is our own executable.
    let (keyboard, mouse) = unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        (
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0),
            SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0),
        )
    };
    if keyboard.is_null() {
        let _ = ready.send(Err(io::Error::last_os_error()));
        return;
    }

    STATE.set(Some(HookState::new(shared)));
    let _ = ready.send(Ok(tray.hwnd() as usize));

    // SAFETY: standard message loop; `msg` is a valid out pointer.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        unhook(keyboard);
        unhook(mouse);
    }

    STATE.set(None);
    drop(tray);
}

unsafe fn unhook(hook: HHOOK) {
    if !hook.is_null() {
        // SAFETY: the hook was installed by this thread.
        unsafe { UnhookWindowsHookEx(hook) };
    }
}

thread_local! {
    static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

/// What the keyboard hook does with the current event.
enum Decision {
    Pass,
    Swallow,
    Apply(Edit),
}

/// Modifier keys as seen at the time of a key press.
#[derive(Clone, Copy)]
struct Modifiers {
    shift: bool,
    ctrl: bool,
    alt: bool,
    altgr: bool,
    win: bool,
    caps_lock: bool,
}

impl Modifiers {
    fn current() -> Self {
        // SAFETY: plain state queries.
        unsafe {
            let down = |vk: VIRTUAL_KEY| GetAsyncKeyState(i32::from(vk)) < 0;
            Modifiers {
                shift: down(VK_SHIFT),
                ctrl: down(VK_CONTROL),
                alt: down(VK_MENU),
                altgr: down(VK_RMENU) && down(VK_CONTROL),
                win: down(VK_LWIN) || down(VK_RWIN),
                caps_lock: GetKeyState(i32::from(VK_CAPITAL)) & 1 != 0,
            }
        }
    }

    /// A shortcut such as Ctrl+V or Alt+Tab: it may change the text or move
    /// the caret, and never types a character itself.
    fn is_shortcut(self) -> bool {
        self.win || ((self.ctrl || self.alt) && !self.altgr)
    }
}

/// Result of translating a virtual key with the active keyboard layout.
enum Typed {
    Char(char),
    Dead(char),
    Nothing,
}

struct HookState {
    shared: Arc<Shared>,
    engine: Engine,
    generation: u32,
    own_pid: u32,
    foreground: HWND,
    foreground_thread: u32,
    excluded: bool,
    /// Keys whose key-down we swallowed; their key-up must be swallowed too.
    swallowed: [bool; 256],
}

impl HookState {
    fn new(shared: Arc<Shared>) -> Self {
        let engine = Engine::new(shared.rules(), shared.undo_with_backspace());
        HookState {
            generation: shared.generation(),
            shared,
            engine,
            own_pid: std::process::id(),
            foreground: std::ptr::null_mut(),
            foreground_thread: 0,
            excluded: false,
            swallowed: [false; 256],
        }
    }

    fn on_key(&mut self, info: &KBDLLHOOKSTRUCT, down: bool) -> Decision {
        let vk = (info.vkCode & 0xFF) as usize;

        if !down {
            return if std::mem::take(&mut self.swallowed[vk]) {
                Decision::Swallow
            } else {
                Decision::Pass
            };
        }
        // A key-down that reaches the app (e.g. auto-repeat after a swallowed
        // first press) means its key-up must reach the app as well.
        self.swallowed[vk] = false;

        self.sync_settings();
        if !self.shared.enabled() {
            return Decision::Pass;
        }

        // Input injected by other programs (password managers' auto-type,
        // remote desktop, macros) is never rewritten.
        if info.flags & LLKHF_INJECTED != 0 {
            self.engine.reset();
            return Decision::Pass;
        }

        self.sync_foreground();
        if self.excluded {
            return Decision::Pass;
        }

        let Some(input) = self.classify(info) else {
            return Decision::Pass;
        };

        match self.engine.feed(input) {
            Action::Pass => Decision::Pass,
            Action::Convert(edit) => {
                if foreground::focus_is_password(self.foreground_thread) {
                    self.engine.reset();
                    return Decision::Pass;
                }
                self.swallowed[vk] = true;
                self.shared.record_conversion();
                Decision::Apply(edit)
            }
            Action::Undo(edit) => {
                self.swallowed[vk] = true;
                self.shared.record_undo();
                Decision::Apply(edit)
            }
        }
    }

    /// Maps a key-down to engine input. `None` means the key does not affect
    /// the text (a lone modifier) and is ignored entirely.
    fn classify(&self, info: &KBDLLHOOKSTRUCT) -> Option<Input> {
        let vk = info.vkCode as VIRTUAL_KEY;
        match vk {
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU
            | VK_LMENU | VK_RMENU | VK_LWIN | VK_RWIN | VK_CAPITAL | VK_NUMLOCK | VK_SCROLL => {
                return None;
            }
            // IME composition and synthesized Unicode: we cannot know the text.
            VK_PROCESSKEY | VK_PACKET | VK_APPS => return Some(Input::Reset),
            _ => {}
        }

        let mods = Modifiers::current();
        if mods.is_shortcut() {
            return Some(Input::Reset);
        }
        if vk == VK_BACK {
            return Some(Input::Backspace);
        }

        Some(match self.translate(info, mods) {
            Typed::Char(c) if !c.is_control() => Input::Char(c),
            // On US-International the apostrophe is a dead key. Swallowing it
            // on conversion also leaves no pending accent in the target app;
            // undo restores it as a plain apostrophe.
            Typed::Dead(c) if is_apostrophe(c) => Input::Char('\''),
            // Enter, Tab, Esc, arrows, Delete, F-keys, other dead keys...
            _ => Input::Reset,
        })
    }

    fn translate(&self, info: &KBDLLHOOKSTRUCT, mods: Modifiers) -> Typed {
        let mut state = [0u8; 256];
        if mods.shift {
            state[usize::from(VK_SHIFT)] = 0x80;
        }
        if mods.caps_lock {
            state[usize::from(VK_CAPITAL)] = 0x01;
        }
        if mods.altgr {
            for vk in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
                state[usize::from(vk)] = 0x80;
            }
        }

        let mut buf = [0u16; 8];
        // SAFETY: buffers are valid for the sizes passed.
        let n = unsafe {
            let layout = GetKeyboardLayout(self.foreground_thread);
            ToUnicodeEx(
                info.vkCode,
                info.scanCode,
                state.as_ptr(),
                buf.as_mut_ptr(),
                buf.len() as i32,
                TO_UNICODE_NO_STATE_CHANGE,
                layout,
            )
        };

        let first_char = |len: usize| {
            char::decode_utf16(buf[..len].iter().copied())
                .next()
                .and_then(Result::ok)
        };
        match n {
            1 | 2 => match first_char(n as usize) {
                // Exactly one character (possibly a surrogate pair).
                Some(c) if c.len_utf16() == n as usize => Typed::Char(c),
                _ => Typed::Nothing,
            },
            n if n < 0 => first_char(1).map_or(Typed::Nothing, Typed::Dead),
            _ => Typed::Nothing,
        }
    }

    fn sync_settings(&mut self) {
        let generation = self.shared.generation();
        if generation != self.generation {
            self.generation = generation;
            self.engine
                .configure(self.shared.rules(), self.shared.undo_with_backspace());
            // Re-check the exclusion list for the current window.
            self.foreground = std::ptr::null_mut();
        }
    }

    fn sync_foreground(&mut self) {
        // SAFETY: plain query.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd == self.foreground {
            return;
        }
        self.foreground = hwnd;
        self.engine.reset();

        let (pid, thread) = foreground::owner(hwnd);
        self.foreground_thread = thread;
        self.excluded = if pid == 0 || pid == self.own_pid {
            false
        } else {
            let process = foreground::inspect(pid);
            let listed = process.exe.as_deref().is_some_and(|app| {
                self.shared.set_last_foreign_app(app);
                self.shared.is_excluded(app)
            });
            listed || process.elevated_above_us
        };
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if info.dwExtraInfo != INJECTED_MARKER {
            let msg = wparam as u32;
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            // The borrow ends before SendInput, so re-entrancy is impossible.
            let decision = STATE
                .try_with(|s| match s.try_borrow_mut() {
                    Ok(mut state) => state.as_mut().map(|st| st.on_key(info, down)),
                    Err(_) => None,
                })
                .ok()
                .flatten()
                .unwrap_or(Decision::Pass);

            match decision {
                Decision::Pass => {}
                Decision::Swallow => return 1,
                Decision::Apply(edit) => {
                    send_edit(&edit);
                    return 1;
                }
            }
        }
    }
    // SAFETY: forwarding the unchanged arguments.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let msg = wparam as u32;
        // Any click may move the caret.
        if matches!(
            msg,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        ) {
            let _ = STATE.try_with(|s| {
                if let Ok(mut state) = s.try_borrow_mut()
                    && let Some(state) = state.as_mut()
                {
                    state.engine.reset();
                }
            });
        }
    }
    // SAFETY: forwarding the unchanged arguments.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// Types the edit into the focused application with one `SendInput` call, so
/// no physical key can slip in between its events.
fn send_edit(edit: &Edit) {
    let mut inputs = Vec::with_capacity(edit.erase * 2 + edit.text().len() * 4);
    for _ in 0..edit.erase {
        inputs.push(key_input(VK_BACK, 0, 0));
        inputs.push(key_input(VK_BACK, 0, KEYEVENTF_KEYUP));
    }
    let mut units = [0u16; 2];
    for c in edit.text() {
        for &unit in c.encode_utf16(&mut units).iter() {
            inputs.push(key_input(0, unit, KEYEVENTF_UNICODE));
            inputs.push(key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
    }
    // SAFETY: `inputs` is a valid slice of INPUT structures.
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
}

fn key_input(vk: VIRTUAL_KEY, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECTED_MARKER,
            },
        },
    }
}
