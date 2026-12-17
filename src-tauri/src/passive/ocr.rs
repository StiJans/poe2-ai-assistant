use super::capture::CapturedRegion;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrResult {
    pub lines: Vec<String>,
    pub raw_text: String,
    pub engine: String,
}

/// Cross-platform OCR abstraction: native OS OCR on Windows (`Windows.Media.Ocr`),
/// Tesseract CLI fallback on Linux/macOS, plus optional Vision-LLM fallback.
pub trait OcrProvider: Send + Sync {
    fn recognize(&self, region: &CapturedRegion) -> Result<OcrResult, String>;
}

pub fn create_native_ocr() -> Box<dyn OcrProvider> {
    #[cfg(windows)]
    {
        Box::new(WindowsOcrProvider)
    }
    #[cfg(not(windows))]
    {
        Box::new(TesseractCliOcrProvider)
    }
}

#[cfg(windows)]
pub struct WindowsOcrProvider;

#[cfg(windows)]
impl OcrProvider for WindowsOcrProvider {
    fn recognize(&self, region: &CapturedRegion) -> Result<OcrResult, String> {
        use windows::core::HSTRING;
        use windows::Globalization::Language;
        use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
        use windows::Media::Ocr::OcrEngine;
        use windows::Storage::Streams::DataWriter;

        // 1. Choose Windows OCR engine (user profile languages -> fallback en-US)
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .or_else(|_| {
                let lang = Language::CreateLanguage(&HSTRING::from("en-US"))?;
                OcrEngine::TryCreateFromLanguage(&lang)
            })
            .map_err(|e| format!("Windows.Media.Ocr unavailable (install OS language pack): {e}"))?;

        // 2. Wrap BGRA8 bytes into WinRT IBuffer via DataWriter (safe, zero raw COM)
        let writer = DataWriter::new().map_err(|e| format!("DataWriter init error: {e}"))?;
        writer
            .WriteBytes(&region.bgra)
            .map_err(|e| format!("DataWriter write error: {e}"))?;
        let ibuf = writer
            .DetachBuffer()
            .map_err(|e| format!("DataWriter detach error: {e}"))?;

        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &ibuf,
            BitmapPixelFormat::Bgra8,
            region.width as i32,
            region.height as i32,
        )
        .map_err(|e| format!("SoftwareBitmap creation error: {e}"))?;

        let ocr_op = engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| format!("Windows OCR start error: {e}"))?;
        let result = ocr_op
            .get()
            .map_err(|e| format!("Windows OCR execution error: {e}"))?;

        let mut lines = Vec::new();
        if let Ok(win_lines) = result.Lines() {
            let count = win_lines.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(line) = win_lines.GetAt(i) {
                    if let Ok(txt) = line.Text() {
                        let s = txt.to_string().trim().to_string();
                        if !s.is_empty() {
                            lines.push(s);
                        }
                    }
                }
            }
        }

        let raw_text = lines.join("\n");
        Ok(OcrResult {
            lines,
            raw_text,
            engine: "windows-ocr".to_string(),
        })
    }
}

#[cfg(not(windows))]
pub struct TesseractCliOcrProvider;

#[cfg(not(windows))]
impl OcrProvider for TesseractCliOcrProvider {
    fn recognize(&self, region: &CapturedRegion) -> Result<OcrResult, String> {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let png = region.to_png_bytes()?;
        let mut child = Command::new("tesseract")
            .args(["stdin", "stdout", "-l", "eng+rus", "--psm", "6"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| {
                "Tesseract OCR not found on PATH. Install tesseract or enable Vision-LLM fallback."
                    .to_string()
            })?;

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&png);
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("Tesseract wait error: {e}"))?;
        let raw = String::from_utf8_lossy(&output.stdout).to_string();
        let lines: Vec<String> = raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();

        Ok(OcrResult {
            raw_text: lines.join("\n"),
            lines,
            engine: "tesseract".to_string(),
        })
    }
}

#[derive(Debug, Deserialize)]
struct VisionResp {
    choices: Vec<VisionChoice>,
}

#[derive(Debug, Deserialize)]
struct VisionChoice {
    message: VisionMsg,
}

#[derive(Debug, Deserialize)]
struct VisionMsg {
    content: Option<String>,
}

/// Optional multimodal Vision-LLM OCR fallback when stylized Fontin text fails native OCR.
pub async fn recognize_with_vision_llm(
    region: &CapturedRegion,
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
) -> Result<OcrResult, String> {
    let png = region.to_png_bytes()?;
    let b64 = STANDARD.encode(png);
    let data_url = format!("data:image/png;base64,{b64}");

    let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let body = json!({
        "model": model.trim(),
        "temperature": 0.0,
        "max_tokens": 180,
        "messages": [{
            "role": "user",
            "content": [
                {
                    "type": "text",
                    "text": "Extract ONLY the Path of Exile 2 passive skill node title on line 1, followed by its exact stat lines (one per line). No extra commentary."
                },
                {
                    "type": "image_url",
                    "image_url": { "url": data_url }
                }
            ]
        }]
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(18))
        .build()
        .map_err(|e| format!("Vision HTTP error: {e}"))?;

    let mut req = client.post(&endpoint).json(&body);
    if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        req = req.bearer_auth(k);
    } else {
        req = req.bearer_auth("local");
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Vision OCR request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Vision OCR HTTP {}", resp.status()));
    }

    let parsed: VisionResp = resp
        .json()
        .await
        .map_err(|e| format!("Invalid Vision OCR JSON: {e}"))?;
    let content = parsed
        .choices
        .into_iter()
        .next()
        .and_then(|c| c.message.content)
        .unwrap_or_default();

    let lines: Vec<String> = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .map(String::from)
        .collect();

    Ok(OcrResult {
        raw_text: lines.join("\n"),
        lines,
        engine: format!("vision:{model}"),
    })
}
