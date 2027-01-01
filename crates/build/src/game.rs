//! Starting Garry's Mod, or telling the one that is open to load a map.

/// Whether the game is open.
pub fn is_open() -> bool {
    window::find().is_some()
}

/// Whether the game runs, also when it has no window yet.
pub fn is_running() -> bool {
    is_open() || window::runs(&["gmod.exe", "gmod_win64.exe"])
}

/// Loads a map. An open game leaves whatever is being played.
pub fn play(name: &str) -> Result<(), String> {
    if is_open() {
        return tell(&format!("map {name}"), true);
    }
    let steam = content::steam_exe().ok_or("Steam was not found, so the game can't start.")?;
    std::process::Command::new(steam)
        .args(["-applaunch", "4000", "+map", name])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Steam could not start. {e}"))
}

/// Runs a console command in the open game. `front` also brings its window to the front.
pub fn tell(command: &str, front: bool) -> Result<(), String> {
    let window = window::find().ok_or("Garry's Mod is not open.")?;
    window::tell(window, command, front)
        .ok_or("Garry's Mod is open but doesn't answer. Close it and try again.".into())
}

#[cfg(windows)]
mod window {
    use std::ffi::CString;
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetWindowTextW, SendMessageTimeoutW, SetForegroundWindow, SMTO_ABORTIFHUNG,
        WM_COPYDATA,
    };

    /// Every Source game has the same kind of window, so the title decides.
    pub fn find() -> Option<HWND> {
        let class: Vec<u16> = "Valve001\0".encode_utf16().collect();
        let mut at: HWND = std::ptr::null_mut();
        loop {
            // SAFETY: `class` ends in a zero and outlives the call.
            at = unsafe { FindWindowExW(std::ptr::null_mut(), at, class.as_ptr(), null()) };
            if at.is_null() {
                return None;
            }
            let mut title = [0u16; 128];
            // SAFETY: the length given is the length of `title`.
            let n = unsafe { GetWindowTextW(at, title.as_mut_ptr(), title.len() as i32) };
            if String::from_utf16_lossy(&title[..n.max(0) as usize]).starts_with("Garry's Mod") {
                return Some(at);
            }
        }
    }

    /// Whether a program with one of these names runs.
    pub fn runs(names: &[&str]) -> bool {
        // SAFETY: the list is asked for, read entry by entry with its size set, and closed.
        unsafe {
            let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if all == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut one: PROCESSENTRY32W = std::mem::zeroed();
            one.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(all, &mut one) != 0;
            let mut found = false;
            while more && !found {
                let end = one.szExeFile.iter().position(|c| *c == 0);
                let name = String::from_utf16_lossy(&one.szExeFile[..end.unwrap_or(0)]);
                found = names.iter().any(|n| n.eq_ignore_ascii_case(&name));
                more = Process32NextW(all, &mut one) != 0;
            }
            CloseHandle(all);
            found
        }
    }

    /// Source games run a console command that arrives this way. Hammer uses it too.
    pub fn tell(window: HWND, command: &str, front: bool) -> Option<()> {
        let text = CString::new(command).ok()?;
        let data = COPYDATASTRUCT {
            dwData: 0,
            cbData: text.as_bytes_with_nul().len() as u32,
            lpData: text.as_ptr() as *mut _,
        };
        let mut reply = 0;
        // SAFETY: `data` and `text` outlive the call, because it waits for the reply.
        let sent = unsafe {
            if front {
                SetForegroundWindow(window);
            }
            let data = &data as *const _ as isize;
            SendMessageTimeoutW(
                window,
                WM_COPYDATA,
                0,
                data,
                SMTO_ABORTIFHUNG,
                5000,
                &mut reply,
            )
        };
        (sent != 0 && reply != 0).then_some(())
    }
}

#[cfg(not(windows))]
mod window {
    pub fn find() -> Option<()> {
        None
    }

    pub fn runs(_: &[&str]) -> bool {
        false
    }

    pub fn tell(_: (), _: &str, _: bool) -> Option<()> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WM_COPYDATA, WNDCLASSW,
    };

    #[test]
    fn running_programs_are_found() {
        let me = std::env::current_exe().unwrap();
        let me = me.file_name().unwrap().to_string_lossy().to_uppercase();
        assert!(super::window::runs(&["nobody.exe", &me]));
        assert!(!super::window::runs(&["nobody.exe"]));
    }

    static HEARD: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    unsafe extern "system" fn hear(w: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
        if message != WM_COPYDATA {
            return DefWindowProcW(w, message, a, b);
        }
        let data = &*(b as *const COPYDATASTRUCT);
        let text = std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize);
        *HEARD.lock().unwrap() = text.to_vec();
        1
    }

    /// A stand-in, because a real game may be open and in use.
    #[test]
    fn a_window_hears_the_command() {
        let name: Vec<u16> = "GmeTestWindow\0".encode_utf16().collect();
        // SAFETY: plain window calls. `name` outlives them.
        let window = unsafe {
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(hear);
            class.lpszClassName = name.as_ptr();
            RegisterClassW(&class);
            let none = std::ptr::null_mut();
            let (n, zero) = (name.as_ptr(), std::ptr::null());
            CreateWindowExW(0, n, n, 0, 0, 0, 9, 9, none, none, none, zero)
        };
        assert!(!window.is_null());
        assert_eq!(super::window::tell(window, "map gm_test", false), Some(()));
        assert_eq!(*HEARD.lock().unwrap(), b"map gm_test\0");
        // SAFETY: made above, on this thread.
        unsafe { DestroyWindow(window) };
    }
}
