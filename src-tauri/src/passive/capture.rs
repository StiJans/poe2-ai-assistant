use std::io::Cursor;

#[derive(Debug, Clone)]
pub struct CapturedRegion {
    pub width: u32,
    pub height: u32,
    /// Raw BGRA8 pixel buffer (top-down row order).
    pub bgra: Vec<u8>,
}

impl CapturedRegion {
    /// Enhances PoE 2's stylized Fontin serif tooltip text (bright gold title + blue stat lines
    /// on dark obsidian) for higher OCR accuracy before passing into Windows.Media.Ocr.
    pub fn enhance_for_fontin_ocr(&mut self) {
        for px in self.bgra.chunks_exact_mut(4) {
            let b = px[0] as u32;
            let g = px[1] as u32;
            let r = px[2] as u32;
            let max_c = r.max(g).max(b);
            let luma = (r * 299 + g * 587 + b * 114) / 1000;
            // Blue stat lines in PoE 2 have high B (~120-230) but lower luma (~80-130);
            // Keep pixels above dark tooltip background (max_c >= 75) and boost contrast.
            let signal = max_c.max(luma);
            let out = if signal >= 75 {
                ((signal.saturating_sub(50)) * 255 / 155).min(255) as u8
            } else {
                0u8
            };
            px[0] = out;
            px[1] = out;
            px[2] = out;
            px[3] = 255;
        }
    }

    /// Encodes the region into compact PNG bytes (only used if optional Vision-LLM fallback is called).
    pub fn to_png_bytes(&self) -> Result<Vec<u8>, String> {
        let mut rgba = Vec::with_capacity(self.bgra.len());
        for px in self.bgra.chunks_exact(4) {
            rgba.push(px[2]); // R
            rgba.push(px[1]); // G
            rgba.push(px[0]); // B
            rgba.push(255); // A
        }

        let mut buf = Vec::new();
        {
            let mut encoder = png::Encoder::new(Cursor::new(&mut buf), self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder
                .write_header()
                .map_err(|e| format!("PNG header error: {e}"))?;
            writer
                .write_image_data(&rgba)
                .map_err(|e| format!("PNG encode error: {e}"))?;
        }
        Ok(buf)
    }
}

/// Captures a read-only screen region around the cursor to read the passive tooltip.
#[cfg(windows)]
pub fn capture_around_cursor(cursor_x: i32, cursor_y: i32) -> Result<CapturedRegion, String> {
    use std::mem::size_of;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    const CAP_W: i32 = 760;
    const CAP_H: i32 = 520;

    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(CAP_W);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(CAP_H);

        // Center crop around cursor so tooltips opening above, below, left, or right are always captured in full
        let left = (cursor_x - CAP_W / 2).clamp(vx, (vx + vw - CAP_W).max(vx));
        let top = (cursor_y - CAP_H / 2 - 20).clamp(vy, (vy + vh - CAP_H).max(vy));

        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return Err("Win32 GetDC failed".to_string());
        }

        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            ReleaseDC(None, hdc_screen);
            return Err("Win32 CreateCompatibleDC failed".to_string());
        }

        let hbm = CreateCompatibleBitmap(hdc_screen, CAP_W, CAP_H);
        if hbm.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);
            return Err("Win32 CreateCompatibleBitmap failed".to_string());
        }

        let old_obj = SelectObject(hdc_mem, hbm);
        let blt_ok = BitBlt(hdc_mem, 0, 0, CAP_W, CAP_H, hdc_screen, left, top, SRCCOPY);

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: CAP_W,
                biHeight: -CAP_H, // negative height = top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bgra = vec![0u8; (CAP_W * CAP_H * 4) as usize];
        let lines = if blt_ok.is_ok() {
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                CAP_H as u32,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(hdc_mem, old_obj);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);

        if blt_ok.is_err() || lines == 0 {
            return Err("Win32 BitBlt/GetDIBits failed (ensure PoE 2 is Windowed Fullscreen)".to_string());
        }

        Ok(CapturedRegion {
            width: CAP_W as u32,
            height: CAP_H as u32,
            bgra,
        })
    }
}

#[cfg(not(windows))]
pub fn capture_around_cursor(_cursor_x: i32, _cursor_y: i32) -> Result<CapturedRegion, String> {
    Err(
        "Cursor region capture is currently native on Windows; Linux/macOS capture adapter is planned in Stage 4."
            .to_string(),
    )
}
