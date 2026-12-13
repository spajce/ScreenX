//! Subject cutouts away from Apple platforms.
//!
//! The macOS build asks Vision for a foreground mask, which needs no model.
//! Everything else runs a small U²-Net segmentation model through RTen: the
//! same pure-Rust inference engine the OCR path already ships, so the app stays
//! free of a native ONNX runtime. The model is downloaded once (4.4 MB) and
//! verified against a pinned digest.

use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{GrayImage, RgbaImage};
use rten::{Model, RunOptions};
use rten_tensor::{AsView, NdTensor, Tensor};
use screenx_core::{Result, ScreenxError};

const MODEL_FILE: &str = "u2netp.onnx";
const MODEL_URL: &str = "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx";
const MODEL_SHA: &str = "309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8";

/// The model works on 320×320 crops; the matte is scaled back afterwards.
const INPUT: u32 = 320;

/// Downloads the segmentation model into `dir` when it is missing or stale.
pub fn ensure_model(dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)
        .map_err(|error| ScreenxError::Storage(format!("create {}: {error}", dir.display())))?;
    let path = dir.join(MODEL_FILE);
    crate::models::fetch_verified(MODEL_URL, &path, MODEL_SHA)?;
    Ok(path)
}

/// Returns a copy of `image` whose alpha follows the detected subject.
pub fn subject_cutout(image: &RgbaImage, models_dir: &Path) -> Result<RgbaImage> {
    let model_path = ensure_model(models_dir)?;
    let model = Model::load_file(&model_path)
        .map_err(|error| failed(format!("load {}: {error}", model_path.display())))?;

    let small = image::imageops::resize(image, INPUT, INPUT, FilterType::Triangle);
    let mut input = NdTensor::<f32, 4>::zeros([1, 3, INPUT as usize, INPUT as usize]);
    for (x, y, pixel) in small.enumerate_pixels() {
        let [red, green, blue, _alpha] = pixel.0;
        input[[0, 0, y as usize, x as usize]] = normalize(red, 0.485, 0.229);
        input[[0, 1, y as usize, x as usize]] = normalize(green, 0.456, 0.224);
        input[[0, 2, y as usize, x as usize]] = normalize(blue, 0.406, 0.225);
    }

    let output = model
        .run_one(input.into(), Some(RunOptions::default()))
        .map_err(|error| failed(format!("run segmentation: {error}")))?;
    let tensor: Tensor<f32> = output
        .try_into()
        .map_err(|error: rten::TryFromValueError| failed(format!("read matte: {error}")))?;
    let values: Vec<f32> = tensor.iter().copied().collect();
    let expected = (INPUT * INPUT) as usize;
    if values.len() != expected {
        return Err(failed(format!(
            "matte has {} values, expected {expected}",
            values.len()
        )));
    }

    let small_matte = GrayImage::from_raw(INPUT, INPUT, stretch(&values))
        .ok_or_else(|| failed("matte buffer is empty".into()))?;
    let matte = image::imageops::resize(
        &small_matte,
        image.width(),
        image.height(),
        FilterType::Triangle,
    );

    let mut cutout = image.clone();
    for (x, y, pixel) in cutout.enumerate_pixels_mut() {
        pixel.0[3] = matte.get_pixel(x, y).0[0];
    }
    Ok(cutout)
}

/// ImageNet normalization, as the model was trained.
fn normalize(component: u8, mean: f32, deviation: f32) -> f32 {
    (f32::from(component) / 255.0 - mean) / deviation
}

/// Stretches the matte's raw scores over the full 0–255 range.
fn stretch(values: &[f32]) -> Vec<u8> {
    let smallest = values.iter().copied().fold(f32::INFINITY, f32::min);
    let largest = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (largest - smallest).max(f32::EPSILON);
    values
        .iter()
        .map(|value| {
            (((value - smallest) / span) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8
        })
        .collect()
}

fn failed(message: String) -> ScreenxError {
    ScreenxError::Storage(format!("background removal: {message}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_scores_over_the_full_range() {
        let matte = stretch(&[0.25, 0.5, 0.75]);
        assert_eq!(matte.first(), Some(&0));
        assert_eq!(matte.last(), Some(&255));
        assert_eq!(matte.get(1), Some(&128));
    }

    #[test]
    fn flat_mattes_do_not_divide_by_zero() {
        assert_eq!(stretch(&[0.4, 0.4, 0.4]), vec![0, 0, 0]);
    }
}
