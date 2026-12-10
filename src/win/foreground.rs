//! Facts about the foreground window: which program owns it and whether the
//! focused control is a password box.

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND},
    Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TOKEN_QUERY, TokenIntegrityLevel,
    },
    System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::WindowsAndMessaging::{
        ES_PASSWORD, GUITHREADINFO, GWL_STYLE, GetClassNameW, GetGUIThreadInfo,
        GetWindowThreadProcessId,
    },
};

use uzbek_keyboard_helper::settings::normalize_app_name;

/// Returns the owning process id and thread id of `hwnd`.
pub fn owner(hwnd: HWND) -> (u32, u32) {
    let mut pid = 0;
    // SAFETY: `pid` is a valid out pointer; a stale hwnd just yields zeros.
    let tid = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    (pid, tid)
}

/// What we need to know about the program that owns the foreground window.
pub struct ProcessInfo {
    /// Lowercase executable file name, e.g. `notepad.exe`.
    pub exe: Option<String>,
    /// The process runs at a higher integrity level than we do (for example
    /// "Run as administrator"). Windows then silently drops the keys we
    /// inject, so we must not swallow any of the user's keys there.
    pub elevated_above_us: bool,
}

pub fn inspect(pid: u32) -> ProcessInfo {
    // SAFETY: the handle is checked and closed; buffer sizes are passed in.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            // Protected or otherwise inaccessible: be safe and stay out.
            return ProcessInfo {
                exe: None,
                elevated_above_us: true,
            };
        }

        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let exe =
            (QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
                != 0)
                .then(|| normalize_app_name(&String::from_utf16_lossy(&buf[..len as usize])));

        let elevated_above_us = match (
            integrity_level(process),
            integrity_level(GetCurrentProcess()),
        ) {
            (Some(theirs), Some(ours)) => theirs > ours,
            _ => true,
        };
        CloseHandle(process);
        ProcessInfo {
            exe,
            elevated_above_us,
        }
    }
}

/// The mandatory integrity level RID of a process (e.g. 0x2000 = medium,
/// 0x3000 = high).
unsafe fn integrity_level(process: HANDLE) -> Option<u32> {
    // SAFETY: the token handle is checked and closed; the buffer is large
    // enough for TOKEN_MANDATORY_LABEL plus its SID and is 8-byte aligned.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut buf = [0u64; 16];
        let mut len = 0;
        let ok = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as u32,
            &mut len,
        );
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let label = &*buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let sid = label.Label.Sid;
        let count = *GetSidSubAuthorityCount(sid);
        (count > 0).then(|| *GetSidSubAuthority(sid, u32::from(count) - 1))
    }
}

/// Whether the keyboard focus of `thread` is in a classic Win32 password box.
///
/// Browsers and other custom-drawn UIs do not expose this, which is what the
/// per-app exclusion list is for.
pub fn focus_is_password(thread: u32) -> bool {
    // SAFETY: GUITHREADINFO is plain data initialised with its size; the
    // focus window handle is only used for read-only queries.
    unsafe {
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(thread, &mut info) == 0 || info.hwndFocus.is_null() {
            return false;
        }
        if window_style(info.hwndFocus) & ES_PASSWORD as isize == 0 {
            return false;
        }
        // ES_PASSWORD only means "password" for edit controls.
        let mut class = [0u16; 64];
        let len = GetClassNameW(info.hwndFocus, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
        class.to_ascii_lowercase().contains("edit")
    }
}

#[cfg(target_pointer_width = "64")]
unsafe fn window_style(hwnd: HWND) -> isize {
    // SAFETY: forwarded from the caller.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWL_STYLE) }
}

#[cfg(target_pointer_width = "32")]
unsafe fn window_style(hwnd: HWND) -> isize {
    // SAFETY: forwarded from the caller.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongW(hwnd, GWL_STYLE) as isize }
}
