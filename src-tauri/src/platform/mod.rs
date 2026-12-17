#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
mod fallback;

use std::time::Duration;
use tauri::WebviewWindow;

#[derive(Debug, Clone, Copy)]
pub struct CursorPos {
    pub x: i32,
    pub y: i32,
}

/// Cross-platform abstraction over OS-specific overlay, window focus, and clipboard input.
pub trait PlatformAdapter: Send + Sync {
    fn is_poe2_focused(&self) -> bool;
    fn cursor_position(&self) -> Option<CursorPos>;
    fn send_copy_chord(&self, advanced_tiers: bool) -> Result<(), String>;
    fn apply_overlay_no_activate(&self, window: &WebviewWindow);
    fn os_name(&self) -> &'static str;
}

pub fn create_platform_adapter() -> Box<dyn PlatformAdapter> {
    #[cfg(windows)]
    {
        Box::new(windows::WindowsAdapter)
    }
    #[cfg(not(windows))]
    {
        Box::new(fallback::FallbackAdapter)
    }
}

/// Reads a PoE 2 item from the clipboard.
/// In 1-click mode, sends a single read-only Ctrl+C (or Ctrl+Alt+C) chord to the active game window
/// and polls the clipboard briefly for updated item text.
pub async fn capture_item_text(
    adapter: &dyn PlatformAdapter,
    one_click_copy: bool,
    advanced_tiers: bool,
    only_when_poe2_focused: bool,
) -> Result<String, String> {
    if one_click_copy {
        if only_when_poe2_focused && !adapter.is_poe2_focused() {
            return Err("PoE 2 window is not focused".to_string());
        }

        let sentinel = "__POE2_AI_SENTINEL__";
        let prev_clip = tokio::task::spawn_blocking(move || -> Option<String> {
            let mut cb = arboard::Clipboard::new().ok()?;
            let prev = cb.get_text().ok();
            let _ = cb.set_text(sentinel.to_string());
            prev
        })
        .await
        .ok()
        .flatten();

        // Single user-initiated copy action (1 keypress = 1 read-only tooltip copy)
        // Run SendInput on a blocking thread so its short frame-pacing sleeps never block tokio workers
        adapter.send_copy_chord(advanced_tiers)?;

        // Wait up to 420ms for PoE 2 to populate the clipboard
        let mut captured: Option<String> = None;
        for _ in 0..21 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let current = tokio::task::spawn_blocking(|| {
                let mut cb = arboard::Clipboard::new().ok()?;
                cb.get_text().ok()
            })
            .await
            .ok()
            .flatten();

            if let Some(txt) = current {
                if txt != sentinel && !txt.trim().is_empty() {
                    captured = Some(txt);
                    break;
                }
            }
        }

        // Restore previous clipboard if nothing was captured so we don't clobber user's data
        if captured.is_none() {
            if let Some(prev) = prev_clip {
                let _ = tokio::task::spawn_blocking(move || {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(prev);
                    }
                })
                .await;
            }
            return Err("No item under cursor (clipboard unchanged)".to_string());
        }

        Ok(captured.unwrap())
    } else {
        // Passive mode: zero synthetic input, read existing clipboard
        let text = tokio::task::spawn_blocking(|| -> Result<String, String> {
            let mut cb =
                arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {e}"))?;
            cb.get_text()
                .map_err(|e| format!("Clipboard text unavailable: {e}"))
        })
        .await
        .map_err(|e| format!("Task join error: {e}"))??;

        if text.trim().is_empty() {
            return Err("Clipboard is empty".to_string());
        }
        Ok(text)
    }
}
