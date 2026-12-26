//! Per-user (no admin required) Windows 11 "Open with" and Default Apps registration.
//!
//! Uses only documented `HKCU` registry keys plus `SHChangeNotify(SHCNE_ASSOCCHANGED)`
//! so Explorer updates immediately without logging out or restarting.
use crate::dialog::to_wide;
use std::ffi::c_void;
use std::path::Path;
use std::ptr;
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Shell::{SHChangeNotify, ShellExecuteW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;

type HKEY = *mut c_void;
const HKEY_CURRENT_USER: HKEY = 0x80000001u32 as usize as HKEY;

const KEY_READ: u32 = 0x20019;
const KEY_WRITE: u32 = 0x20006;
const REG_OPTION_NON_VOLATILE: u32 = 0;
const REG_SZ: u32 = 1;
const REG_NONE: u32 = 0;
const ERROR_SUCCESS: i32 = 0;

const PROGID: &str = "RustyPDF.PDF";
const APP_EXE_KEY: &str = r"Software\Classes\Applications\RustyPDF.exe";
const PROGID_KEY: &str = r"Software\Classes\RustyPDF.PDF";
const OPEN_WITH_PROGIDS_KEY: &str = r"Software\Classes\.pdf\OpenWithProgids";
const OPEN_WITH_LIST_KEY: &str = r"Software\Classes\.pdf\OpenWithList\RustyPDF.exe";
const CAPABILITIES_KEY: &str = r"Software\RustyPDF\Capabilities";
const APP_ROOT_KEY: &str = r"Software\RustyPDF";
const REGISTERED_APPS_KEY: &str = r"Software\RegisteredApplications";

#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(
        hKey: HKEY,
        lpSubKey: *const u16,
        Reserved: u32,
        lpClass: *mut u16,
        dwOptions: u32,
        samDesired: u32,
        lpSecurityAttributes: *const c_void,
        phkResult: *mut HKEY,
        lpdwDisposition: *mut u32,
    ) -> i32;

    fn RegOpenKeyExW(
        hKey: HKEY,
        lpSubKey: *const u16,
        ulOptions: u32,
        samDesired: u32,
        phkResult: *mut HKEY,
    ) -> i32;

    fn RegSetValueExW(
        hKey: HKEY,
        lpValueName: *const u16,
        Reserved: u32,
        dwType: u32,
        lpData: *const u8,
        cbData: u32,
    ) -> i32;

    fn RegQueryValueExW(
        hKey: HKEY,
        lpValueName: *const u16,
        lpReserved: *mut u32,
        lpType: *mut u32,
        lpData: *mut u8,
        lpcbData: *mut u32,
    ) -> i32;

    fn RegDeleteValueW(hKey: HKEY, lpValueName: *const u16) -> i32;
    fn RegDeleteTreeW(hKey: HKEY, lpSubKey: *const u16) -> i32;
    fn RegCloseKey(hKey: HKEY) -> i32;
}

fn current_exe_command(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

fn current_exe_icon(exe: &Path) -> String {
    format!("\"{}\",0", exe.display())
}

unsafe fn create_key(subkey: &str) -> Result<HKEY, i32> {
    let wide = to_wide(subkey);
    let mut hkey: HKEY = ptr::null_mut();
    let rc = RegCreateKeyExW(
        HKEY_CURRENT_USER,
        wide.as_ptr(),
        0,
        ptr::null_mut(),
        REG_OPTION_NON_VOLATILE,
        KEY_WRITE,
        ptr::null(),
        &mut hkey,
        ptr::null_mut(),
    );
    if rc == ERROR_SUCCESS {
        Ok(hkey)
    } else {
        Err(rc)
    }
}

unsafe fn set_sz(hkey: HKEY, name: Option<&str>, value: &str) -> Result<(), i32> {
    let name_w = name.map(to_wide);
    let val_w = to_wide(value);
    let bytes_len = (val_w.len() * std::mem::size_of::<u16>()) as u32;
    let rc = RegSetValueExW(
        hkey,
        name_w.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
        0,
        REG_SZ,
        val_w.as_ptr() as *const u8,
        bytes_len,
    );
    if rc == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(rc)
    }
}

unsafe fn set_none(hkey: HKEY, name: &str) -> Result<(), i32> {
    let name_w = to_wide(name);
    let rc = RegSetValueExW(hkey, name_w.as_ptr(), 0, REG_NONE, ptr::null(), 0);
    if rc == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(rc)
    }
}

unsafe fn set_key_sz(subkey: &str, name: Option<&str>, value: &str) -> Result<(), i32> {
    let hk = create_key(subkey)?;
    let res = set_sz(hk, name, value);
    RegCloseKey(hk);
    res
}

unsafe fn query_sz(subkey: &str, name: Option<&str>) -> Option<String> {
    let sub_w = to_wide(subkey);
    let mut hk: HKEY = ptr::null_mut();
    if RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_READ, &mut hk) != ERROR_SUCCESS {
        return None;
    }
    let name_w = name.map(to_wide);
    let name_ptr = name_w.as_ref().map_or(ptr::null(), |v| v.as_ptr());
    let mut ty: u32 = 0;
    let mut size: u32 = 0;
    let rc = RegQueryValueExW(hk, name_ptr, ptr::null_mut(), &mut ty, ptr::null_mut(), &mut size);
    if rc != ERROR_SUCCESS || ty != REG_SZ || size < 2 {
        RegCloseKey(hk);
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let rc = RegQueryValueExW(
        hk,
        name_ptr,
        ptr::null_mut(),
        &mut ty,
        buf.as_mut_ptr() as *mut u8,
        &mut size,
    );
    RegCloseKey(hk);
    if rc != ERROR_SUCCESS {
        return None;
    }
    while buf.last() == Some(&0) {
        buf.pop();
    }
    Some(String::from_utf16_lossy(&buf))
}

unsafe fn delete_value(subkey: &str, name: &str) {
    let sub_w = to_wide(subkey);
    let mut hk: HKEY = ptr::null_mut();
    if RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_WRITE, &mut hk) == ERROR_SUCCESS {
        let name_w = to_wide(name);
        RegDeleteValueW(hk, name_w.as_ptr());
        RegCloseKey(hk);
    }
}

unsafe fn delete_tree(subkey: &str) {
    let sub_w = to_wide(subkey);
    RegDeleteTreeW(HKEY_CURRENT_USER, sub_w.as_ptr());
}

fn notify_shell() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

/// Returns `true` if the current `RustyPDF.exe` path is registered in `HKCU`.
pub fn is_registered() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let expected = current_exe_command(&exe);
    let cmd_key = format!(r"{PROGID_KEY}\shell\open\command");
    unsafe {
        query_sz(&cmd_key, None)
            .map(|val| val.eq_ignore_ascii_case(&expected))
            .unwrap_or(false)
    }
}

/// Registers RustyPDF in Windows 11's "Open with" menu and Default Apps Settings (`HKCU`).
pub fn register() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate RustyPDF.exe: {e}"))?;
    let cmd = current_exe_command(&exe);
    let icon = current_exe_icon(&exe);

    unsafe {
        // 1. Applications\RustyPDF.exe (used by Explorer "Open with")
        set_key_sz(APP_EXE_KEY, Some("FriendlyAppName"), "RustyPDF")
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(&format!(r"{APP_EXE_KEY}\DefaultIcon"), None, &icon)
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(&format!(r"{APP_EXE_KEY}\SupportedTypes"), Some(".pdf"), "")
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(&format!(r"{APP_EXE_KEY}\shell\open\command"), None, &cmd)
            .map_err(|c| format!("Registry write failed (code {c})."))?;

        // 2. ProgID RustyPDF.PDF (used by Windows 11 Default Apps & OpenWithProgids)
        set_key_sz(PROGID_KEY, None, "PDF Document")
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(PROGID_KEY, Some("FriendlyTypeName"), "PDF Document")
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(&format!(r"{PROGID_KEY}\DefaultIcon"), None, &icon)
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(&format!(r"{PROGID_KEY}\shell\open\command"), None, &cmd)
            .map_err(|c| format!("Registry write failed (code {c})."))?;

        // 3. .pdf OpenWithProgids & OpenWithList
        let owp = create_key(OPEN_WITH_PROGIDS_KEY)
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        let res = set_none(owp, PROGID);
        RegCloseKey(owp);
        res.map_err(|c| format!("Registry write failed (code {c})."))?;
        let owl = create_key(OPEN_WITH_LIST_KEY)
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        RegCloseKey(owl);

        // 4. Default Apps Capabilities + RegisteredApplications (Windows 11 Settings integration)
        set_key_sz(CAPABILITIES_KEY, Some("ApplicationName"), "RustyPDF")
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(
            CAPABILITIES_KEY,
            Some("ApplicationDescription"),
            "Fast, lightweight PDF reader for Windows 11",
        )
        .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(CAPABILITIES_KEY, Some("ApplicationIcon"), &icon)
            .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(
            &format!(r"{CAPABILITIES_KEY}\FileAssociations"),
            Some(".pdf"),
            PROGID,
        )
        .map_err(|c| format!("Registry write failed (code {c})."))?;
        set_key_sz(REGISTERED_APPS_KEY, Some("RustyPDF"), CAPABILITIES_KEY)
            .map_err(|c| format!("Registry write failed (code {c})."))?;
    }

    notify_shell();
    Ok(())
}

/// Removes all RustyPDF `HKCU` file-association and Open With entries cleanly.
pub fn unregister() {
    unsafe {
        delete_value(OPEN_WITH_PROGIDS_KEY, PROGID);
        delete_tree(OPEN_WITH_LIST_KEY);
        delete_value(REGISTERED_APPS_KEY, "RustyPDF");
        delete_tree(APP_ROOT_KEY);
        delete_tree(PROGID_KEY);
        delete_tree(APP_EXE_KEY);
    }
    notify_shell();
}

/// Registers RustyPDF if needed and opens Windows 11 Settings → Default Apps for RustyPDF.
pub fn open_default_apps_settings() -> Result<(), String> {
    if !is_registered() {
        register()?;
    }
    unsafe {
        let uri = w!("ms-settings:defaultapps?registeredAppUser=RustyPDF");
        let res = ShellExecuteW(None, w!("open"), uri, None, None, SW_SHOW);
        // ShellExecuteW returns > 32 on success.
        if (res.0 as isize) <= 32 {
            // Fallback to general Default Apps page if registeredAppUser isn't supported.
            let fallback = w!("ms-settings:defaultapps");
            let fb = ShellExecuteW(None, w!("open"), fallback, None, None, SW_SHOW);
            if (fb.0 as isize) <= 32 {
                return Err("Could not open Windows Default Apps settings.".to_string());
            }
        }
        let _ = PCWSTR::null();
    }
    Ok(())
}
