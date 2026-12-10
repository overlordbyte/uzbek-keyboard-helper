//! Single-instance guard.

use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
    System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::{FindWindowW, PostMessageW},
};

use super::{tray, wide};

/// Same name as v1, so the old and new versions never run side by side.
const MUTEX_NAME: &str = "UzbekKeyboardHelper_7F3A9B2C";

/// Holds the named mutex for the lifetime of the process.
pub struct InstanceGuard(HANDLE);

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the handle came from CreateMutexW and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Returns a guard if this is the only running instance.
pub fn acquire() -> Option<InstanceGuard> {
    let name = wide(MUTEX_NAME);
    // SAFETY: valid name pointer; GetLastError is read right after the call.
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if handle.is_null() {
            // Could not create the mutex at all: run rather than refuse to start.
            return Some(InstanceGuard(handle));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            return None;
        }
        Some(InstanceGuard(handle))
    }
}

/// Asks the already running instance to show its window. Returns `false` if
/// no such window exists (for example, the running instance is v1).
pub fn activate_existing() -> bool {
    let class = wide(tray::WINDOW_CLASS);
    // SAFETY: valid class name; posting to a found window is harmless.
    unsafe {
        let hwnd = FindWindowW(class.as_ptr(), std::ptr::null());
        !hwnd.is_null() && PostMessageW(hwnd, tray::WM_APP_SHOW, 0, 0) != 0
    }
}
