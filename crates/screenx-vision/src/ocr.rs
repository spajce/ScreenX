//! OCR through the pure-Rust `ocrs` engine (RTen inference).
//!
//! The two ONNX models are downloaded once into the app's data directory,
//! verified against pinned SHA-256 digests, and reused offline afterwards.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use image::RgbaImage;
use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
use rten::Model;
use screenx_core::{Result, ScreenxError};
use sha2::{Digest, Sha256};

const DETECTION_URL: &str = "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx";
const RECOGNITION_URL: &str =
    "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx";
const DETECTION_SHA: &str = "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe";
const RECOGNITION_SHA: &str = "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5";

/// One recognized line of text.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrLine {
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct OcrModels {
    pub detection: PathBuf,
    pub recognition: PathBuf,
}

/// Downloads any missing model into `dir` and verifies its digest.
pub fn ensure_models(dir: &Path) -> Result<OcrModels> {
    std::fs::create_dir_all(dir)
        .map_err(|error| ScreenxError::Storage(format!("create {}: {error}", dir.display())))?;
    let detection = dir.join("text-detection.onnx");
    let recognition = dir.join("text-recognition.onnx");
    fetch_verified(DETECTION_URL, &detection, DETECTION_SHA)?;
    fetch_verified(RECOGNITION_URL, &recognition, RECOGNITION_SHA)?;
    Ok(OcrModels {
        detection,
        recognition,
    })
}

fn fetch_verified(url: &str, path: &Path, digest: &str) -> Result<()> {
    if path.exists() && file_digest(path)?.as_deref() == Some(digest) {
        return Ok(());
    }

    tracing::info!(url, path = %path.display(), "downloading OCR model");
    let response = ureq::get(url)
        .call()
        .map_err(|error| ScreenxError::Storage(format!("download {url}: {error}")))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|error| ScreenxError::Storage(format!("read {url}: {error}")))?;

    let actual = hex(&Sha256::digest(&bytes));
    if actual != digest {
        return Err(ScreenxError::Storage(format!(
            "OCR model {url} has digest {actual}, expected {digest}"
        )));
    }

    let temporary = path.with_extension("onnx.part");
    std::fs::write(&temporary, &bytes).map_err(|error| {
        ScreenxError::Storage(format!("write {}: {error}", temporary.display()))
    })?;
    std::fs::rename(&temporary, path)
        .map_err(|error| ScreenxError::Storage(format!("install {}: {error}", path.display())))?;
    Ok(())
}

fn file_digest(path: &Path) -> Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(hex(&Sha256::digest(&bytes)))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ScreenxError::Storage(format!(
            "read {}: {error}",
            path.display()
        ))),
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(DIGITS[(byte >> 4) as usize] as char);
        text.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    text
}

/// A lazily initialized OCR engine bound to one model directory. Runs on a
/// worker thread; the engine is created once and reused.
pub struct OcrRuntime {
    models: OcrModels,
    engine: Mutex<Option<OcrEngine>>,
}

impl OcrRuntime {
    pub fn new(models: OcrModels) -> Self {
        Self {
            models,
            engine: Mutex::new(None),
        }
    }

    /// Recognizes text, returning one trimmed line per detected text line.
    pub fn recognize(&self, image: &RgbaImage) -> Result<Vec<OcrLine>> {
        let mut guard = self
            .engine
            .lock()
            .map_err(|_| ScreenxError::Other("OCR engine lock was poisoned".into()))?;
        if guard.is_none() {
            let detection = Model::load_file(&self.models.detection)
                .map_err(|error| ScreenxError::Other(format!("load detection model: {error}")))?;
            let recognition = Model::load_file(&self.models.recognition)
                .map_err(|error| ScreenxError::Other(format!("load recognition model: {error}")))?;
            let params = OcrEngineParams {
                detection_model: Some(detection),
                recognition_model: Some(recognition),
                ..Default::default()
            };
            let engine = OcrEngine::new(params)
                .map_err(|error| ScreenxError::Other(format!("OCR engine: {error}")))?;
            *guard = Some(engine);
        }

        let engine = guard.as_ref().expect("engine was just created");
        let rgb = image::DynamicImage::ImageRgba8(image.clone()).into_rgb8();
        let source = ImageSource::from_bytes(rgb.as_raw(), rgb.dimensions())
            .map_err(|error| ScreenxError::InvalidInput(format!("image: {error}")))?;
        let input = engine
            .prepare_input(source)
            .map_err(|error| ScreenxError::Other(format!("OCR prepare: {error}")))?;
        let lines = engine
            .get_text(&input)
            .map_err(|error| ScreenxError::Other(format!("OCR: {error}")))?;

        Ok(lines
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| OcrLine {
                text: line.to_string(),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::hex;

    #[test]
    fn hex_digest_format() {
        assert_eq!(hex(&[0x00, 0xab, 0xff]), "00abff");
    }
}
