//! "Start with Windows" via the per-user `Run` registry key.

use std::io;

use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
    System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    },
};

use super::wide;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Same value name as v1, so upgrading replaces the old entry.
const VALUE_NAME: &str = "UzbekKeyboardHelper";
/// Command-line flag that starts the program hidden in the tray.
pub const MINIMIZED_FLAG: &str = "--minimized";

/// The command line that should be registered for this executable.
fn command() -> io::Result<String> {
    let exe = std::env::current_exe()?;
    Ok(format!("\"{}\" {MINIMIZED_FLAG}", exe.display()))
}

/// The currently registered command, if any.
fn registered() -> Option<String> {
    let key = wide(RUN_KEY);
    let value = wide(VALUE_NAME);
    let mut size: u32 = 0;
    // SAFETY: first call queries the size, second fills a buffer of that size.
    unsafe {
        let status = RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        );
        if status != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        let status = RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        );
        if status != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

pub fn is_enabled() -> bool {
    registered().is_some()
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let key = wide(RUN_KEY);
    let value = wide(VALUE_NAME);
    // SAFETY: valid NUL-terminated strings and a correctly sized data buffer.
    let status = unsafe {
        if enabled {
            let data = wide(&command()?);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        } else {
            match RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) {
                ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                other => other,
            }
        }
    };
    check(status)
}

/// If auto-start is on but points at another path or command (the program
/// was moved, or v1 registered itself), point it at this executable.
pub fn repair() {
    if let (Some(current), Ok(wanted)) = (registered(), command())
        && current != wanted
    {
        let _ = set_enabled(true);
    }
}

fn check(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}
