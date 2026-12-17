use super::{CursorPos, PlatformAdapter};
use tauri::WebviewWindow;

/// Compile-ready cross-platform fallback for Linux (X11/Wayland) and macOS.
/// Passive clipboard mode works out of the box; OS-native input/window hooks can be added per-OS.
pub struct FallbackAdapter;

impl PlatformAdapter for FallbackAdapter {
    fn is_poe2_focused(&self) -> bool {
        true
    }

    fn cursor_position(&self) -> Option<CursorPos> {
        None
    }

    fn poll_dismiss_inputs(&self) -> (bool, bool, bool) {
        (false, false, false)
    }

    fn send_copy_chord(&self, _advanced_tiers: bool) -> Result<(), String> {
        Err("1-click synthetic copy is currently implemented for Windows; enable Passive Clipboard Mode in Settings".to_string())
    }

    fn apply_overlay_no_activate(&self, _window: &WebviewWindow) {}

    fn os_name(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "macos"
        }
        #[cfg(target_os = "linux")]
        {
            "linux"
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            "other"
        }
    }
}
