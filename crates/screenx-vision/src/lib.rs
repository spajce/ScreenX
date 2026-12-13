pub mod background;
mod models;
pub mod ocr;
pub mod qr;
pub mod segment;

pub use ocr::{OcrLine, OcrModels, OcrRuntime, ensure_models};
pub use qr::{QrDetection, generate as generate_qr, scan as scan_qr};

use screenx_core::{Rect, Result, ScreenxError};

/// A recognized text block with a confidence score in `0..=1`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextBlock {
    pub text: String,
    pub confidence: f32,
    /// Region in the source image, physical pixels.
    pub bounds: Rect,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrOutput {
    pub engine: String,
    pub blocks: Vec<TextBlock>,
}

impl OcrOutput {
    /// Plain text with paragraphs separated by blank lines, suitable for the
    /// clipboard.
    pub fn to_text(&self) -> String {
        self.blocks
            .iter()
            .map(|block| block.text.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// The seam every OCR backend implements. The Tesseract backend ships first
/// (`eng`, `tesseract`); `ocrs` is the dependency-free fallback used when the
/// native library is unavailable (PLAN.md §3.3).
pub trait OcrEngine: Send + Sync {
    fn name(&self) -> &'static str;

    /// Language codes are BCP-47-ish tags (`eng`, `deu`, `chi_sim`), normalized
    /// by [`normalize_language`].
    fn installed_languages(&self) -> Vec<String>;

    fn recognize(&self, image: &image::RgbaImage, languages: &[String]) -> Result<OcrOutput>;
}

/// Lower-cases and trims a language tag; Tesseract's data files use
/// underscores for script variants (`chi_sim`, `chi_tra`).
pub fn normalize_language(tag: &str) -> String {
    tag.trim().to_ascii_lowercase().replace('-', "_")
}

pub fn parse_languages(input: &str) -> Result<Vec<String>> {
    let languages: Vec<String> = input
        .split([',', '+'])
        .map(normalize_language)
        .filter(|tag| !tag.is_empty())
        .collect();

    if languages.is_empty() {
        return Err(ScreenxError::InvalidInput(
            "choose at least one recognition language".into(),
        ));
    }
    if languages.len() > 4 {
        return Err(ScreenxError::InvalidInput(
            "choose at most four recognition languages".into(),
        ));
    }
    Ok(languages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_normalizes_language_tags() {
        assert_eq!(
            parse_languages("ENG, chi_sim + deu").expect("parsed"),
            vec!["eng", "chi_sim", "deu"]
        );
    }

    #[test]
    fn rejects_empty_and_overlong_lists() {
        assert!(parse_languages(" , ").is_err());
        assert!(parse_languages("eng,deu,fra,spa,ita").is_err());
    }

    #[test]
    fn joins_blocks_with_blank_lines() {
        let output = OcrOutput {
            engine: "tesseract".into(),
            blocks: vec![
                TextBlock {
                    text: "first line".into(),
                    confidence: 0.98,
                    bounds: Rect::new(0, 0, 100, 20),
                },
                TextBlock {
                    text: "  ".into(),
                    confidence: 0.1,
                    bounds: Rect::new(0, 30, 100, 20),
                },
                TextBlock {
                    text: "second block".into(),
                    confidence: 0.9,
                    bounds: Rect::new(0, 60, 100, 20),
                },
            ],
        };
        assert_eq!(output.to_text(), "first line\n\nsecond block");
    }
}
