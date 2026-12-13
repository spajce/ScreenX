//! Reads text out of a real capture with the real models.
//!
//! The unit suite stubs the engine, so this is the one path that proves ONNX
//! inference works on a machine. It is ignored because it needs the downloaded
//! models and an image that contains text:
//!
//! ```text
//! SCREENX_OCR_MODELS="%APPDATA%\app.screenx.desktop\models\ocrs" \
//! SCREENX_OCR_IMAGE="C:\path\to\a\screenshot.png" \
//!   cargo test -p screenx-vision --test ocr_live -- --ignored --nocapture
//! ```

use std::path::Path;

use screenx_vision::ocr::{OcrRuntime, ensure_models};

#[test]
#[ignore = "needs the downloaded models and a text-rich image"]
fn reads_text_from_a_capture() {
    let models_dir = std::env::var("SCREENX_OCR_MODELS").expect("SCREENX_OCR_MODELS");
    let image_path = std::env::var("SCREENX_OCR_IMAGE").expect("SCREENX_OCR_IMAGE");

    let models = ensure_models(Path::new(&models_dir)).expect("models");
    let runtime = OcrRuntime::new(models);

    let image = image::open(&image_path)
        .expect("decode the capture")
        .to_rgba8();
    let lines = runtime.recognize(&image).expect("recognize");
    let text = lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    println!(
        "--- recognized {} line(s) ---\n{text}\n----------------------------",
        lines.len()
    );

    let normalized = text.to_lowercase();
    assert!(
        normalized.contains("screenx")
            || normalized.contains("history")
            || normalized.contains("settings"),
        "expected interface words in the capture, got:\n{text}"
    );
}
