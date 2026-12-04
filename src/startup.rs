use std::os::windows::ffi::OsStrExt;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};

const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("CapsClick");

pub fn is_startup_enabled() -> bool {
    let mut hkey = HKEY::default();
    let open_err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, Some(0), KEY_READ, &mut hkey) };
    if open_err != ERROR_SUCCESS {
        return false;
    }
    let query_err = unsafe { RegQueryValueExW(hkey, VALUE_NAME, None, None, None, None) };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    query_err == ERROR_SUCCESS
}

pub fn set_startup_enabled(enable: bool) -> bool {
    let mut hkey = HKEY::default();
    let open_err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_SUBKEY,
            Some(0),
            KEY_READ | KEY_WRITE,
            &mut hkey,
        )
    };
    if open_err != ERROR_SUCCESS {
        return false;
    }

    let ok = if enable {
        let Ok(exe_path) = std::env::current_exe() else {
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            return false;
        };
        let quoted = format!("\"{}\"", exe_path.display());
        let wide: Vec<u16> = std::ffi::OsStr::new(&quoted)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
        };
        unsafe { RegSetValueExW(hkey, VALUE_NAME, Some(0), REG_SZ, Some(bytes)) == ERROR_SUCCESS }
    } else {
        let err = unsafe { RegDeleteValueW(hkey, VALUE_NAME) };
        err == ERROR_SUCCESS || err.0 == 2 // ERROR_FILE_NOT_FOUND
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    ok
}
