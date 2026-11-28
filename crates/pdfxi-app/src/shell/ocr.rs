//! Page OCR for the Edit PDF tool.
//!
//! The viewer rasterizes one page with PDFium, writes a 24-bit BMP, and runs
//! the same Windows.Media.Ocr sidecar the CLI uses. Recognized words are
//! returned in raster pixels; [`apply_words`] converts them to page points and
//! hands them to [`pdfxi_edit::apply_ocr_text_layer`].
//!
//! No OCR work touches the network, and the sidecar receives only a generated
//! temporary image path.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pdfxi_core::Document;
use pdfxi_edit::{OcrLayerMode, OcrWordPlacement, apply_ocr_text_layer};
use serde::Deserialize;

/// Recognition resolution. 300 DPI is the accuracy/size sweet spot for print.
pub(crate) const OCR_DPI: f32 = 300.0;
/// Hard cap for the sidecar's stdout, matching the CLI's sidecar budget.
const MAX_OCR_STDOUT: usize = 8 * 1024 * 1024;
/// Sidecar wall-clock limit; a hung PowerShell must not hang the viewer.
const OCR_TIMEOUT: Duration = Duration::from_secs(120);
/// The Windows OCR sidecar embedded at build time.
const WINDOWS_OCR_SCRIPT: &str = include_str!("../../../../scripts/windows-ocr.ps1");

/// What to do with recognized words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OcrMode {
    /// Add invisible text over the scan for search and copy.
    Searchable,
    /// Replace the page image with visible, editable text.
    Editable,
}

impl OcrMode {
    /// Short label for status messages.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Searchable => "searchable text added",
            Self::Editable => "page made editable",
        }
    }

    fn layer(self) -> OcrLayerMode {
        match self {
            Self::Searchable => OcrLayerMode::Searchable,
            Self::Editable => OcrLayerMode::Editable,
        }
    }
}

/// One recognized word in raster pixels, top-left origin.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OcrWord {
    /// Recognized text.
    pub text: String,
    /// Left pixel.
    pub x: f32,
    /// Top pixel.
    pub y: f32,
    /// Box width in pixels.
    pub width: f32,
    /// Box height in pixels.
    pub height: f32,
}

/// A recognized page and the raster dimensions the boxes refer to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RecognizedPage {
    /// Raster width in pixels.
    pub width_px: u32,
    /// Raster height in pixels.
    pub height_px: u32,
    /// Recognized words.
    pub words: Vec<OcrWord>,
}

#[derive(Debug, Deserialize)]
struct WordsFile {
    #[serde(default)]
    words: Vec<WordJson>,
}

#[derive(Debug, Deserialize)]
struct WordJson {
    text: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    #[serde(default)]
    confidence: f32,
}

/// Rasterize one page and recognize its words.
///
/// # Errors
///
/// Returns a message when the page cannot be saved or rendered, when the OCR
/// sidecar is unavailable, fails, times out, or returns no words.
#[cfg(feature = "pdfium")]
pub(crate) fn recognize_document_page(
    document: &Document,
    page: usize,
) -> Result<RecognizedPage, String> {
    let bytes = document.save().map_err(|error| error.to_string())?;
    let renderer = pdfxi_render::PdfiumRenderer::from_bytes(bytes)
        .map_err(|error| format!("cannot render the page for OCR: {error}"))?;
    let cancellation = pdfxi_render::CancellationToken::new();
    let rendered = pdfxi_render::Renderer::render_page(
        &renderer,
        pdfxi_render::PageIndex::new(page),
        OCR_DPI / 72.0,
        &cancellation,
        &mut |_| {},
    )
    .map_err(|error| format!("cannot render the page for OCR: {error}"))?;
    let words = recognize_rgba(rendered.width(), rendered.height(), rendered.pixels())?;
    Ok(RecognizedPage {
        width_px: rendered.width(),
        height_px: rendered.height(),
        words,
    })
}

/// Recognize words without PDFium (used by tests and non-PDF callers).
///
/// # Errors
///
/// Same failures as [`recognize_document_page`] except rendering.
#[cfg(not(feature = "pdfium"))]
pub(crate) fn recognize_document_page(
    _document: &Document,
    _page: usize,
) -> Result<RecognizedPage, String> {
    Err("this build cannot rasterize pages: enable the pdfium feature".to_owned())
}

/// Convert recognized pixel boxes to page points and apply one OCR layer.
///
/// # Errors
///
/// Returns a message when the page geometry is unavailable or the edit layer
/// rejects the words.
pub(crate) fn apply_words(
    document: &mut Document,
    page: usize,
    recognized: &RecognizedPage,
    mode: OcrMode,
) -> Result<usize, String> {
    if recognized.width_px == 0 || recognized.height_px == 0 {
        return Err("the OCR raster has no pixels".to_owned());
    }
    let geometry = document
        .page(page)
        .map_err(|error| format!("cannot read page {}: {error}", page + 1))?;
    let width_pt = geometry.media_box.width();
    let height_pt = geometry.media_box.height();
    if !width_pt.is_finite() || !height_pt.is_finite() || width_pt <= 1.0 || height_pt <= 1.0 {
        return Err("the page has no usable media box".to_owned());
    }
    let scale_x = width_pt / f64::from(recognized.width_px);
    let scale_y = height_pt / f64::from(recognized.height_px);
    let placements: Vec<OcrWordPlacement> = recognized
        .words
        .iter()
        .map(|word| OcrWordPlacement {
            text: word.text.clone(),
            x: (f64::from(word.x) * scale_x) as f32,
            y: (f64::from(word.y) * scale_y) as f32,
            width: (f64::from(word.width) * scale_x) as f32,
            height: (f64::from(word.height) * scale_y) as f32,
        })
        .collect();
    let outcome = apply_ocr_text_layer(document, page, &placements, mode.layer())
        .map_err(|error| error.to_string())?;
    Ok(outcome.words)
}

/// Run the Windows OCR sidecar over an RGBA raster.
fn recognize_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<OcrWord>, String> {
    let bmp = bmp_rgb(width, height, rgba)?;
    let image = temporary_path("bmp");
    let script = temporary_path("ps1");
    let stdout = temporary_path("json");
    let stderr = temporary_path("err");
    std::fs::write(&image, &bmp).map_err(|error| format!("write OCR image: {error}"))?;
    std::fs::write(&script, WINDOWS_OCR_SCRIPT)
        .map_err(|error| format!("write OCR sidecar: {error}"))?;
    let stdout_file =
        File::create(&stdout).map_err(|error| format!("create OCR output: {error}"))?;
    let stderr_file =
        File::create(&stderr).map_err(|error| format!("create OCR error log: {error}"))?;
    let mut child = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script)
        .arg("-Image")
        .arg(&image)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file))
        .spawn()
        .map_err(|error| format!("start the Windows OCR engine: {error}"))?;

    let deadline = Instant::now() + OCR_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                cleanup(&[&image, &script, &stdout, &stderr]);
                return Err("the OCR engine timed out".to_owned());
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                cleanup(&[&image, &script, &stdout, &stderr]);
                return Err(format!("waiting for the OCR engine failed: {error}"));
            }
        }
    };
    let output = std::fs::read(&stdout).unwrap_or_default();
    let errors = std::fs::read_to_string(&stderr).unwrap_or_default();
    cleanup(&[&image, &script, &stdout, &stderr]);
    if !status.success() {
        let message = errors.trim();
        return Err(if message.is_empty() {
            format!("the OCR engine exited with {status}")
        } else {
            format!("the OCR engine failed: {message}")
        });
    }
    if output.len() > MAX_OCR_STDOUT {
        return Err("the OCR engine returned more data than the size limit".to_owned());
    }
    let text = String::from_utf8(output).map_err(|_| "the OCR output is not UTF-8".to_owned())?;
    parse_words(&text)
}

/// Parse the sidecar's `{ "words": [...] }` JSON.
fn parse_words(text: &str) -> Result<Vec<OcrWord>, String> {
    let trimmed = text.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return Err("the OCR engine returned no words".to_owned());
    }
    let file: WordsFile =
        serde_json::from_str(trimmed).map_err(|error| format!("parse OCR output: {error}"))?;
    if file.words.is_empty() {
        return Err("the OCR engine recognized no words on this page".to_owned());
    }
    let mut words = Vec::with_capacity(file.words.len());
    for word in file.words {
        let text = word.text.trim();
        if text.is_empty() {
            continue;
        }
        if !word.x.is_finite()
            || !word.y.is_finite()
            || !word.width.is_finite()
            || !word.height.is_finite()
            || word.width <= 0.0
            || word.height <= 0.0
        {
            continue;
        }
        // The Windows engine reports 100; a caller-supplied low-confidence word
        // is not trusted enough to become page text.
        if word.confidence > 0.0 && word.confidence < 30.0 {
            continue;
        }
        words.push(OcrWord {
            text: text.to_owned(),
            x: word.x,
            y: word.y,
            width: word.width,
            height: word.height,
        });
    }
    if words.is_empty() {
        return Err("the OCR engine recognized no usable words on this page".to_owned());
    }
    if words.len() > pdfxi_edit::MAX_OCR_WORDS {
        return Err("the OCR engine returned too many words".to_owned());
    }
    Ok(words)
}

/// Encode tightly packed RGBA pixels as a 24-bit bottom-up BMP.
///
/// Alpha is composited over white so the OCR engine sees a normal page image.
fn bmp_rgb(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "the OCR raster size overflows".to_owned())?;
    if rgba.len() != expected {
        return Err(format!(
            "the OCR raster has {} bytes, expected {expected}",
            rgba.len()
        ));
    }
    let row = ((width as usize) * 3).div_ceil(4) * 4;
    let padding = row - (width as usize) * 3;
    let image_size = row
        .checked_mul(height as usize)
        .ok_or_else(|| "the OCR raster size overflows".to_owned())?;
    let file_size = 54usize
        .checked_add(image_size)
        .ok_or_else(|| "the OCR raster size overflows".to_owned())?;
    let file_size = u32::try_from(file_size)
        .map_err(|_| "the OCR raster is larger than a BMP can address".to_owned())?;
    let image_size = u32::try_from(image_size)
        .map_err(|_| "the OCR raster is larger than a BMP can address".to_owned())?;
    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&image_size.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..height).rev() {
        let row_start = y as usize * width as usize * 4;
        for x in 0..width as usize {
            let offset = row_start + x * 4;
            let alpha = u32::from(rgba[offset + 3]);
            let mix = |channel: u8| -> u8 {
                let value = u32::from(channel) * alpha + 255 * (255 - alpha);
                u8::try_from(value / 255).unwrap_or(255)
            };
            out.push(mix(rgba[offset + 2]));
            out.push(mix(rgba[offset + 1]));
            out.push(mix(rgba[offset]));
        }
        out.resize(out.len() + padding, 0);
    }
    Ok(out)
}

fn temporary_path(extension: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "pdfxi-ocr-{}-{nanos}.{extension}",
        std::process::id()
    ))
}

fn cleanup(paths: &[&Path]) {
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bmp_is_bottom_up_with_padding() {
        // 2x2: top row red/green, bottom row blue/white.
        let rgba = [
            255, 0, 0, 255, 0, 255, 0, 255, // top
            0, 0, 255, 255, 255, 255, 255, 255, // bottom
        ];
        let bmp = bmp_rgb(2, 2, &rgba).expect("BMP");
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(
            u32::from_le_bytes(bmp[10..14].try_into().expect("offset")),
            54
        );
        assert_eq!(
            u32::from_le_bytes(bmp[18..22].try_into().expect("width")),
            2
        );
        assert_eq!(
            u32::from_le_bytes(bmp[22..26].try_into().expect("height")),
            2
        );
        assert_eq!(u16::from_le_bytes(bmp[28..30].try_into().expect("bpp")), 24);
        assert_eq!(bmp.len(), 54 + 8 * 2, "2 rows padded to 8 bytes");
        // Bottom row first, BGR, then two pad bytes.
        assert_eq!(&bmp[54..60], &[255, 0, 0, 255, 255, 255]);
        assert_eq!(&bmp[60..62], &[0, 0]);
        // Top row second.
        assert_eq!(&bmp[62..68], &[0, 0, 255, 0, 255, 0]);
    }

    #[test]
    fn bmp_rejects_a_mismatched_buffer() {
        assert!(bmp_rgb(2, 2, &[0; 15]).is_err());
    }

    #[test]
    fn sidecar_json_parses_words_and_skips_bad_boxes() {
        let json = r#"{
            "language": "en-US",
            "words": [
                {"text":"Hello","x":10,"y":20,"width":30,"height":12,"confidence":100},
                {"text":"  ","x":1,"y":1,"width":1,"height":1,"confidence":100},
                {"text":"Bad","x":0,"y":0,"width":-1,"height":1,"confidence":100},
                {"text":"Low","x":1,"y":1,"width":5,"height":5,"confidence":5},
                {"text":"OCR","x":50,"y":20,"width":20,"height":12,"confidence":100}
            ]
        }"#;
        let words = parse_words(json).expect("parse");
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].text, "Hello");
        assert_eq!(words[1].text, "OCR");
    }

    #[test]
    fn sidecar_json_empty_is_an_error() {
        assert!(parse_words(r#"{"words":[]}"#).is_err());
        assert!(parse_words("").is_err());
        assert!(parse_words("not json").is_err());
    }

    #[test]
    #[ignore = "requires the Windows OCR language pack"]
    fn windows_ocr_recognizes_a_rendered_page() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/text-hello.pdf");
        let bytes = std::fs::read(path).expect("read fixture");
        let document = Document::from_bytes(bytes).expect("parse fixture");
        let recognized = recognize_document_page(&document, 0).expect("Windows OCR");
        assert!(
            recognized
                .words
                .iter()
                .any(|word| word.text.eq_ignore_ascii_case("Hello")),
            "words: {:?}",
            recognized.words
        );
        let mut candidate = document;
        let count = apply_words(&mut candidate, 0, &recognized, OcrMode::Editable)
            .expect("apply editable OCR");
        assert!(count >= 2);
        let saved = candidate.save().expect("save");
        let reopened = Document::from_bytes(saved).expect("reparse");
        let text = reopened.page_text(0).expect("text");
        assert!(text.contains("Hello"), "text {text:?}");
    }

    #[test]
    fn apply_words_converts_pixels_and_replaces_content() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/text-hello.pdf");
        let bytes = std::fs::read(path).expect("read fixture");
        let mut document = Document::from_bytes(bytes).expect("parse fixture");
        let recognized = RecognizedPage {
            width_px: 2550,
            height_px: 3300,
            words: vec![
                OcrWord {
                    text: "Hello".to_owned(),
                    x: 300.0,
                    y: 250.0,
                    width: 110.0,
                    height: 35.0,
                },
                OcrWord {
                    text: "OCR".to_owned(),
                    x: 420.0,
                    y: 250.0,
                    width: 60.0,
                    height: 35.0,
                },
            ],
        };
        let count = apply_words(&mut document, 0, &recognized, OcrMode::Editable).expect("apply");
        assert_eq!(count, 2);
        let saved = document.save().expect("save");
        let reopened = Document::from_bytes(saved).expect("reparse");
        let text = reopened.page_text(0).expect("text");
        assert!(text.contains("Hello"), "text {text:?}");
        assert!(text.contains("OCR"), "text {text:?}");
        assert!(!text.contains("Hello from PDFXI"), "text {text:?}");
    }
}
