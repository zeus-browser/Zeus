//! Windows default-browser registration ported directly from V1 (`desktop/src/default_browser/windows.rs`).
use std::ffi::c_void;
use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

#[cfg(feature = "qa-bridge")]
const CLIENT: &str = "ZeusNativeQA";
#[cfg(feature = "qa-bridge")]
const APP_NAME: &str = "Zeus Native QA";
#[cfg(feature = "qa-bridge")]
const APP_DESC: &str = "Zeus Native QA Web Browser";
#[cfg(feature = "qa-bridge")]
const PROG_ID: &str = "ZeusNativeQAURL";

#[cfg(not(feature = "qa-bridge"))]
const CLIENT: &str = "Zeus";
#[cfg(not(feature = "qa-bridge"))]
const APP_NAME: &str = "Zeus";
#[cfg(not(feature = "qa-bridge"))]
const APP_DESC: &str = "Zeus Web Browser";
#[cfg(not(feature = "qa-bridge"))]
const PROG_ID: &str = "ZeusURL";

const SCHEMES: [&str; 2] = ["http", "https"];

fn read_string(subkey: &str, value: &str) -> Option<String> {
    let subkey = HSTRING::from(subkey);
    let value = HSTRING::from(value);
    let mut size = 0u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &subkey,
            &value,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS || size < 2 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &subkey,
            &value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn write_string(subkey: &str, name: Option<&str>, data: &str) -> bool {
    let subkey = HSTRING::from(subkey);
    let mut key = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if status != ERROR_SUCCESS {
        return false;
    }
    let wide: Vec<u16> = data.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = unsafe {
        std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * size_of::<u16>())
    };
    let name_h = name.map(HSTRING::from);
    let name_ptr = name_h
        .as_ref()
        .map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
    let write_status: WIN32_ERROR =
        unsafe { RegSetValueExW(key, name_ptr, None, REG_SZ, Some(bytes)) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    write_status == ERROR_SUCCESS
}

pub fn is_default() -> bool {
    SCHEMES.iter().all(|scheme| {
        let key = format!(
            r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{scheme}\UserChoice"
        );
        read_string(&key, "ProgId").as_deref() == Some(PROG_ID)
    })
}

pub fn register_and_open_settings() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_str = exe.to_string_lossy();
    let cmd = format!("\"{exe_str}\" \"%1\"");
    let icon = format!("\"{exe_str}\",0");
    let client_key = format!(r"Software\Clients\StartMenuInternet\{CLIENT}");
    let caps = format!(r"{client_key}\Capabilities");
    let ok = write_string(&client_key, None, APP_NAME)
        && write_string(&caps, Some("ApplicationName"), APP_NAME)
        && write_string(&caps, Some("ApplicationDescription"), APP_DESC)
        && write_string(&caps, Some("ApplicationIcon"), &icon)
        && write_string(
            &format!(r"{caps}\URLAssociations"),
            Some("http"),
            PROG_ID,
        )
        && write_string(
            &format!(r"{caps}\URLAssociations"),
            Some("https"),
            PROG_ID,
        )
        && write_string(
            &format!(r"{caps}\FileAssociations"),
            Some(".htm"),
            PROG_ID,
        )
        && write_string(
            &format!(r"{caps}\FileAssociations"),
            Some(".html"),
            PROG_ID,
        )
        && write_string(
            &format!(r"{client_key}\shell\open\command"),
            None,
            &format!("\"{exe_str}\""),
        )
        && write_string(r"Software\RegisteredApplications", Some(CLIENT), &caps)
        && write_string(
            &format!(r"Software\Classes\{PROG_ID}"),
            None,
            &format!("{APP_NAME} Web Page"),
        )
        && write_string(
            &format!(r"Software\Classes\{PROG_ID}\DefaultIcon"),
            None,
            &icon,
        )
        && write_string(
            &format!(r"Software\Classes\{PROG_ID}\shell\open\command"),
            None,
            &cmd,
        );
    if ok {
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
            let _ = ShellExecuteW(
                None,
                w!("open"),
                w!("ms-settings:defaultapps"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    ok
}
