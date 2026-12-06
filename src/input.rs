use enigo::{Direction, Enigo, Key, Keyboard};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use std::thread;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC, MapVirtualKeyW, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW, SW_RESTORE,
    SetForegroundWindow, ShowWindow, WM_KEYDOWN, WM_KEYUP,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowTarget {
    pub hwnd: isize,
    pub title: String,
    pub process: String,
}

struct EnumState {
    windows: Vec<WindowTarget>,
    own_pid: u32,
}

pub fn list_windows() -> Vec<WindowTarget> {
    let mut state = EnumState {
        windows: Vec::new(),
        own_pid: std::process::id(),
    };

    // SAFETY: EnumWindows calls the callback synchronously, so the pointer stays valid.
    unsafe {
        EnumWindows(Some(collect_window), &mut state as *mut EnumState as LPARAM);
    }

    state.windows.sort_by(|left, right| {
        left.process
            .to_lowercase()
            .cmp(&right.process.to_lowercase())
            .then_with(|| left.title.to_lowercase().cmp(&right.title.to_lowercase()))
    });
    state
        .windows
        .dedup_by(|left, right| left.hwnd == right.hwnd);
    state.windows
}

pub fn find_target(process: &str, title: &str) -> Option<WindowTarget> {
    let windows = list_windows();
    let process = process.trim();
    if !process.is_empty()
        && let Some(found) = windows
            .iter()
            .find(|window| window.process.eq_ignore_ascii_case(process))
    {
        return Some(found.clone());
    }

    let title = title.trim().to_lowercase();
    if !title.is_empty() {
        return windows
            .into_iter()
            .find(|window| window.title.to_lowercase().contains(&title));
    }

    None
}

pub fn window_exists(hwnd: isize) -> bool {
    // SAFETY: IsWindow only reads the handle value and does not dereference it.
    unsafe { IsWindow(hwnd as HWND) != 0 }
}

pub fn press_active(enigo: &mut Enigo, key: Key, hold: Duration) -> Result<(), String> {
    enigo
        .key(key, Direction::Press)
        .map_err(|error| format!("Не удалось нажать клавишу: {error}"))?;
    thread::sleep(hold);
    enigo
        .key(key, Direction::Release)
        .map_err(|error| format!("Не удалось отпустить клавишу: {error}"))
}

pub fn press_with_focus(
    hwnd: isize,
    enigo: &mut Enigo,
    key: Key,
    hold: Duration,
) -> Result<(), String> {
    let target = hwnd as HWND;
    if !window_exists(hwnd) {
        return Err("Окно игры закрыто. Нажмите «Обновить» и выберите окно заново.".to_owned());
    }

    // SAFETY: GetForegroundWindow returns an owned handle value, no dereference.
    let previous = unsafe { GetForegroundWindow() };
    if previous == target {
        return press_active(enigo, key, hold);
    }

    focus_window(target)?;
    // Give the game a moment to process the focus change before sending input.
    thread::sleep(Duration::from_millis(80));
    let result = press_active(enigo, key, hold);

    if !previous.is_null() {
        let _ = focus_window(previous);
    }

    result
}

pub fn post_key(hwnd: isize, virtual_key: u32, hold: Duration) -> Result<(), String> {
    let target = hwnd as HWND;
    if !window_exists(hwnd) {
        return Err("Окно игры закрыто. Нажмите «Обновить» и выберите окно заново.".to_owned());
    }

    // SAFETY: MapVirtualKeyW is a pure lookup. PostMessageW copies the message data.
    let scan_code = unsafe { MapVirtualKeyW(virtual_key, MAPVK_VK_TO_VSC) } as isize;
    let extended = if is_extended_key(virtual_key) {
        1isize << 24
    } else {
        0
    };
    let key_down = 1 | (scan_code << 16) | extended;
    let key_up = key_down | (1 << 30) | (1 << 31);

    let posted = unsafe { PostMessageW(target, WM_KEYDOWN, virtual_key as usize, key_down) };
    if posted == 0 {
        return Err(format!(
            "Не удалось отправить клавишу в фоновое окно: {}",
            std::io::Error::last_os_error()
        ));
    }

    thread::sleep(hold);

    let released = unsafe { PostMessageW(target, WM_KEYUP, virtual_key as usize, key_up) };
    if released == 0 {
        return Err(format!(
            "Не удалось отпустить клавишу в фоновом окне: {}",
            std::io::Error::last_os_error()
        ));
    }

    Ok(())
}

fn focus_window(hwnd: HWND) -> Result<(), String> {
    // SAFETY: All calls only use the supplied window handle; AttachThreadInput is
    // detached on every path after a successful attach.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return Err("Окно закрыто.".to_owned());
        }

        ShowWindow(hwnd, SW_RESTORE);
        let foreground = GetForegroundWindow();
        let foreground_thread = if foreground.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, std::ptr::null_mut())
        };
        let current_thread = GetCurrentThreadId();
        let attached = foreground_thread != 0
            && foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, 1) != 0;

        BringWindowToTop(hwnd);
        let activated = SetForegroundWindow(hwnd) != 0;
        SetFocus(hwnd);

        if attached {
            AttachThreadInput(current_thread, foreground_thread, 0);
        }

        if activated {
            Ok(())
        } else {
            Err("Windows не разрешила переключить фокус на выбранное окно.".to_owned())
        }
    }
}

fn is_extended_key(virtual_key: u32) -> bool {
    matches!(virtual_key, 0x21..=0x2E | 0xA3 | 0xA5)
}

unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> i32 {
    // SAFETY: The pointer comes from list_windows and stays valid for the whole enumeration.
    let state = unsafe { &mut *(lparam as *mut EnumState) };

    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return 1;
    }

    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return 1;
    }

    let mut title = vec![0u16; length as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
    if copied <= 0 {
        return 1;
    }
    title.truncate(copied as usize);

    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 || pid == state.own_pid {
        return 1;
    }

    let process = process_name(pid);
    state.windows.push(WindowTarget {
        hwnd: hwnd as isize,
        title: String::from_utf16_lossy(&title),
        process,
    });

    1
}

fn process_name(pid: u32) -> String {
    // SAFETY: The process handle is closed before returning; the buffer is local.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return String::new();
        }

        let mut buffer = [0u16; 1024];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size);
        CloseHandle(handle);

        if ok == 0 {
            return String::new();
        }

        let path = OsString::from_wide(&buffer[..size as usize]);
        Path::new(&path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned()
    }
}
