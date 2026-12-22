//! What Windows can tell us about the program she is working in.

#[cfg(windows)]
mod os {
    use std::collections::BTreeMap;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
    };

    fn exe_of(window: HWND) -> Option<String> {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(process);
            if ok == 0 {
                return None;
            }
            String::from_utf16_lossy(&buf[..len as usize]).rsplit('\\').next().map(String::from)
        }
    }

    /// The program in front, if the mouse or keyboard was used in the last minute.
    pub fn in_use() -> Option<String> {
        unsafe {
            let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            if GetLastInputInfo(&mut last) != 0 && GetTickCount().wrapping_sub(last.dwTime) > 60_000 {
                return None;
            }
            let window = GetForegroundWindow();
            if window.is_null() { None } else { exe_of(window) }
        }
    }

    /// File names of programs with a window open.
    pub fn open_programs() -> Vec<String> {
        unsafe extern "system" fn each(window: HWND, out: LPARAM) -> i32 {
            let out = unsafe { &mut *(out as *mut BTreeMap<String, String>) };
            if unsafe { IsWindowVisible(window) != 0 && GetWindowTextLengthW(window) > 0 } {
                if let Some(exe) = exe_of(window) {
                    out.insert(exe.to_lowercase(), exe);
                }
            }
            1
        }
        let mut found = BTreeMap::new();
        unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
        let own = std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_str()?.to_lowercase()));
        found.into_iter().filter(|(k, _)| Some(k) != own.as_ref()).map(|(_, v)| v).collect()
    }

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn starts_with_windows() -> bool {
        winreg::HKCU.open_subkey(RUN).and_then(|k| k.get_value::<String, _>("BillableFlow")).is_ok()
    }
    pub fn set_starts_with_windows(on: bool) -> std::io::Result<()> {
        let (key, _) = winreg::HKCU.create_subkey(RUN)?;
        if on {
            key.set_value("BillableFlow", &format!("\"{}\" --minimized", std::env::current_exe()?.display()))
        } else if starts_with_windows() {
            key.delete_value("BillableFlow")
        } else {
            Ok(())
        }
    }
}

/// For the tests that run on Linux: the program in front is read from a file.
#[cfg(not(windows))]
mod os {
    fn file() -> Option<String> {
        let dir = std::env::var_os("BILLABLEFLOW_DATA")?;
        let name = std::fs::read_to_string(std::path::Path::new(&dir).join("foreground.txt")).ok()?;
        Some(name.trim().to_string())
    }
    pub fn in_use() -> Option<String> {
        file()
    }
    pub fn open_programs() -> Vec<String> {
        file().into_iter().collect()
    }
    pub fn starts_with_windows() -> bool {
        false
    }
    pub fn set_starts_with_windows(_: bool) -> std::io::Result<()> {
        Ok(())
    }
}

pub use os::*;
