//! Model downloads shared by the OCR and segmentation engines.
//!
//! Every model is fetched once into the app's data directory, verified against
//! a pinned SHA-256 digest, and reused offline afterwards.

use std::io::Read;
use std::path::Path;

use screenx_core::{Result, ScreenxError};
use sha2::{Digest, Sha256};

/// Downloads `url` into `path` unless that file already matches `digest`.
pub fn fetch_verified(url: &str, path: &Path, digest: &str) -> Result<()> {
    if path.exists() && file_digest(path)?.as_deref() == Some(digest) {
        return Ok(());
    }

    tracing::info!(url, path = %path.display(), "downloading model");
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
            "model {url} has digest {actual}, expected {digest}"
        )));
    }

    let extension = path
        .extension()
        .map(|value| format!("{}.part", value.to_string_lossy()))
        .unwrap_or_else(|| "part".into());
    let temporary = path.with_extension(extension);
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

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(DIGITS[(byte >> 4) as usize] as char);
        text.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::hex;

    #[test]
    fn hex_digest_format() {
        assert_eq!(hex(&[0x00, 0xab, 0xff]), "00abff");
    }
}
