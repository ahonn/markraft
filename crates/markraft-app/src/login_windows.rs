//! Launch at login for the Windows app.
//!
//! A Store package uses the startup task declared in its manifest. An unpackaged
//! build writes the current executable into the current user's Run key.

use crate::locale::Message;
use windows_sys::Win32::Foundation::{
    APPMODEL_ERROR_NO_PACKAGE, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS,
};
use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "Markraft";
const STARTUP_TASK: &str = "MarkraftStartup";

pub fn enabled() -> bool {
    if packaged() {
        startup_task_enabled().unwrap_or(false)
    } else {
        run_value().is_some_and(|value| value == run_command())
    }
}

pub fn set(enabled: bool) -> Result<(), Message> {
    if packaged() {
        set_startup_task(enabled)
    } else {
        set_run_value(enabled)
    }
}

fn packaged() -> bool {
    let mut length = 0u32;
    let status = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
    status != APPMODEL_ERROR_NO_PACKAGE
}

fn run_command() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    format!("\"{}\"", exe.display())
}

fn run_value() -> Option<String> {
    let key = open_run_key(KEY_QUERY_VALUE).ok()?;
    let name = wide(RUN_VALUE);
    let mut kind = 0u32;
    let mut bytes = 0u32;
    let query = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut bytes,
        )
    };
    if query != ERROR_SUCCESS || kind != REG_SZ || bytes < 2 {
        unsafe { RegCloseKey(key) };
        return None;
    }
    let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
    let query = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    unsafe { RegCloseKey(key) };
    if query != ERROR_SUCCESS {
        return None;
    }
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}

fn set_run_value(enabled: bool) -> Result<(), Message> {
    let key = open_run_key(KEY_SET_VALUE | KEY_QUERY_VALUE)
        .map_err(|detail| login_error(enabled, detail))?;
    let name = wide(RUN_VALUE);
    let status = if enabled {
        let command = wide(&run_command());
        let bytes = (command.len() * 2) as u32;
        unsafe {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                command.as_ptr().cast(),
                bytes,
            )
        }
    } else {
        let status = unsafe { RegDeleteValueW(key, name.as_ptr()) };
        if status == ERROR_FILE_NOT_FOUND {
            ERROR_SUCCESS
        } else {
            status
        }
    };
    unsafe { RegCloseKey(key) };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(login_error(enabled, format!("Windows error {status}")))
    }
}

fn open_run_key(access: u32) -> Result<windows_sys::Win32::System::Registry::HKEY, String> {
    let mut key = std::ptr::null_mut();
    let path = wide(RUN_KEY);
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut key) };
    if status == ERROR_SUCCESS {
        Ok(key)
    } else {
        Err(format!("Windows error {status}"))
    }
}

fn startup_task_enabled() -> windows::core::Result<bool> {
    let task = startup_task()?;
    let state = task.State()?;
    Ok(matches!(
        state,
        windows::ApplicationModel::StartupTaskState::Enabled
            | windows::ApplicationModel::StartupTaskState::EnabledByPolicy
    ))
}

fn set_startup_task(enabled: bool) -> Result<(), Message> {
    let task = startup_task().map_err(|error| login_error(enabled, error.to_string()))?;
    let state = task
        .State()
        .map_err(|error| login_error(enabled, error.to_string()))?;
    if enabled {
        if matches!(
            state,
            windows::ApplicationModel::StartupTaskState::Enabled
                | windows::ApplicationModel::StartupTaskState::EnabledByPolicy
        ) {
            return Ok(());
        }
        if state == windows::ApplicationModel::StartupTaskState::DisabledByUser {
            return Err(Message::new("error.login-approval-windows"));
        }
        let state = task
            .RequestEnableAsync()
            .and_then(|operation| operation.get())
            .map_err(|error| login_error(true, error.to_string()))?;
        if state == windows::ApplicationModel::StartupTaskState::DisabledByUser {
            return Err(Message::new("error.login-approval-windows"));
        }
        if matches!(
            state,
            windows::ApplicationModel::StartupTaskState::Enabled
                | windows::ApplicationModel::StartupTaskState::EnabledByPolicy
        ) {
            Ok(())
        } else {
            Err(Message::new("error.login-not-applied-windows"))
        }
    } else {
        if matches!(
            state,
            windows::ApplicationModel::StartupTaskState::Disabled
                | windows::ApplicationModel::StartupTaskState::DisabledByUser
        ) {
            return Ok(());
        }
        task.Disable()
            .map_err(|error| login_error(false, error.to_string()))?;
        Ok(())
    }
}

fn startup_task() -> windows::core::Result<windows::ApplicationModel::StartupTask> {
    windows::ApplicationModel::StartupTask::GetAsync(&windows::core::HSTRING::from(STARTUP_TASK))?
        .get()
}

fn login_error(enabled: bool, detail: String) -> Message {
    Message::new(if enabled {
        "error.login-enable-windows"
    } else {
        "error.login-disable-windows"
    })
    .arg("detail", detail)
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unpackaged_build_records_launch_at_login_in_the_run_key() {
        if packaged() {
            return;
        }
        let previous = run_value();
        set_run_value(true).unwrap();
        assert!(enabled());
        assert_eq!(run_value().as_deref(), Some(run_command().as_str()));
        set_run_value(false).unwrap();
        assert!(!enabled());
        if let Some(previous) = previous {
            let key = open_run_key(KEY_SET_VALUE).unwrap();
            let name = wide(RUN_VALUE);
            let command = wide(&previous);
            let bytes = (command.len() * 2) as u32;
            let status = unsafe {
                RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    command.as_ptr().cast(),
                    bytes,
                )
            };
            unsafe { RegCloseKey(key) };
            assert_eq!(status, ERROR_SUCCESS);
        }
    }
}
