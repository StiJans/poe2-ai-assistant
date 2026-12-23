use super::{CursorPos, PlatformAdapter};
use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use tauri::WebviewWindow;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, POINT};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_C, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_MENU, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowTextW,
    GetWindowThreadProcessId, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

pub struct WindowsAdapter;

impl PlatformAdapter for WindowsAdapter {
    fn is_poe2_focused(&self) -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }

            // 1. Check process executable name
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != 0 {
                if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    let mut buf = [0u16; 512];
                    let mut len = buf.len() as u32;
                    let ok = QueryFullProcessImageNameW(
                        handle,
                        PROCESS_NAME_WIN32,
                        PWSTR(buf.as_mut_ptr()),
                        &mut len,
                    );
                    let _ = CloseHandle(handle);
                    if ok.is_ok() {
                        let path = OsString::from_wide(&buf[..len as usize])
                            .to_string_lossy()
                            .to_lowercase();
                        if path.contains("pathofexile") {
                            return true;
                        }
                    }
                }
            }

            // 2. Fallback: check window title
            let mut title_buf = [0u16; 256];
            let title_len = GetWindowTextW(hwnd, &mut title_buf);
            if title_len > 0 {
                let title = OsString::from_wide(&title_buf[..title_len as usize])
                    .to_string_lossy()
                    .to_lowercase();
                if title.contains("path of exile") {
                    return true;
                }
            }

            false
        }
    }

    fn cursor_position(&self) -> Option<CursorPos> {
        unsafe {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_ok() {
                Some(CursorPos { x: pt.x, y: pt.y })
            } else {
                None
            }
        }
    }

    fn poll_dismiss_inputs(&self) -> (bool, bool, bool) {
        unsafe {
            let lmb = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
            let rmb = (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0;
            let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
            (lmb, rmb, esc)
        }
    }

    fn send_copy_chord(&self, advanced_tiers: bool) -> Result<(), String> {
        use std::thread;
        use std::time::Duration;

        // Give PoE 2 a brief moment after Alt+E trigger and after clipboard sentinel unlock
        thread::sleep(Duration::from_millis(35));

        let send_slice = |slice: &[INPUT]| -> Result<(), String> {
            let sent = unsafe { SendInput(slice, size_of::<INPUT>() as i32) };
            if sent == 0 {
                return Err(
                    "Win32 SendInput failed (check if PoE 2 runs as Administrator)".to_string(),
                );
            }
            Ok(())
        };

        // Hold modifiers across real game frames so PoE 2's input loop never misses the chord
        if advanced_tiers {
            send_slice(&[key_input(VK_CONTROL, false), key_input(VK_MENU, false)])?;
            thread::sleep(Duration::from_millis(25));
            send_slice(&[key_input(VK_C, false)])?;
            thread::sleep(Duration::from_millis(25));
            send_slice(&[
                key_input(VK_C, true),
                key_input(VK_MENU, true),
                key_input(VK_CONTROL, true),
            ])?;
        } else {
            send_slice(&[key_input(VK_MENU, true), key_input(VK_CONTROL, false)])?;
            thread::sleep(Duration::from_millis(25));
            send_slice(&[key_input(VK_C, false)])?;
            thread::sleep(Duration::from_millis(25));
            send_slice(&[key_input(VK_C, true), key_input(VK_CONTROL, true)])?;
        }

        Ok(())
    }

    fn apply_overlay_no_activate(&self, window: &WebviewWindow) {
        if let Ok(hwnd_raw) = window.hwnd() {
            unsafe {
                let hwnd = HWND(hwnd_raw.0);
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let desired =
                    ex | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
                // Re-assert HWND_TOPMOST without activating so Windows DWM composites
                // the transparent WebView2 overlay cleanly over DX12/Vulkan fullscreen games.
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    fn os_name(&self) -> &'static str {
        "windows"
    }
}

fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
