//! Start-with-OS integration: XDG autostart on Linux, `Run` registry on Windows.

use std::io;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
pub const APP_ID: &str = "x-hair";

fn executable() -> io::Result<PathBuf> {
    std::env::current_exe()
}

#[cfg(target_os = "linux")]
fn autostart_file() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("autostart").join(format!("{APP_ID}.desktop"))
}

#[cfg(target_os = "linux")]
fn quote_exec(path: &std::path::Path) -> String {
    let escaped = path
        .to_string_lossy()
        .replace('%', "%%")
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    format!("\"{escaped}\"")
}

#[cfg(target_os = "linux")]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let path = autostart_file();
    if !enabled {
        return match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        };
    }
    let exe = executable().map_err(|error| error.to_string())?;
    let content = format!(
        "[Desktop Entry]\nType=Application\nName=X-Hair\nComment=Crosshair overlay\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\nCategories=Utility;\n",
        quote_exec(&exe)
    );
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let temporary = path.with_extension("desktop.tmp");
    std::fs::write(&temporary, content).map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, &path).map_err(|error| error.to_string())
}

#[cfg(target_os = "linux")]
pub fn is_enabled() -> bool {
    autostart_file().is_file()
}

#[cfg(target_os = "windows")]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(target_os = "windows")]
const VALUE_NAME: &str = "X-Hair";

#[cfg(target_os = "windows")]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let key_path = wide(RUN_KEY);
    unsafe {
        let mut key = HKEY::default();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_path.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut key,
        );
        if status.is_err() {
            return Err(format!("could not open the Run registry key: {status:?}"));
        }
        let result = if enabled {
            let exe = executable().map_err(|error| error.to_string())?;
            let data = wide(&format!("\"{}\"", exe.display()));
            let name = wide(VALUE_NAME);
            let bytes = std::slice::from_raw_parts(
                data.as_ptr() as *const u8,
                data.len() * std::mem::size_of::<u16>(),
            );
            RegSetValueExW(key, PCWSTR(name.as_ptr()), Some(0), REG_SZ, Some(bytes))
        } else {
            let name = wide(VALUE_NAME);
            RegDeleteValueW(key, PCWSTR(name.as_ptr()))
        };
        let _ = RegCloseKey(key);
        result
            .ok()
            .map_err(|error| format!("could not update the Run registry value: {error}"))
    }
}

#[cfg(target_os = "windows")]
pub fn is_enabled() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
        REG_VALUE_TYPE,
    };

    let key_path: Vec<u16> = RUN_KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let name: Vec<u16> = VALUE_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_path.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE,
            &mut key,
        )
        .is_err()
        {
            return false;
        }
        let mut kind = REG_VALUE_TYPE::default();
        let status = RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            None,
            None,
        );
        let _ = RegCloseKey(key);
        status.is_ok()
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn set_enabled(_enabled: bool) -> Result<(), String> {
    Err("start with OS is not supported on this platform".to_string())
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn is_enabled() -> bool {
    false
}
