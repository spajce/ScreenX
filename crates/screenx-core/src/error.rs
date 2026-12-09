use thiserror::Error;

pub type Result<T> = std::result::Result<T, ScreenxError>;

/// The single error type crossing crate boundaries. Variants map to stable
/// IPC codes so the UI can offer a fix instead of a stack trace.
#[derive(Debug, Error)]
pub enum ScreenxError {
    #[error("screen recording permission is not granted")]
    PermissionDenied,

    #[error("capture backend failed: {0}")]
    Capture(String),

    #[error("no monitor matches id {0}")]
    MonitorNotFound(u32),

    #[error("a capture is already open")]
    Busy,

    #[error("storage failed: {0}")]
    Storage(String),

    #[error("not found")]
    NotFound,

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("{0}")]
    Other(String),
}

impl ScreenxError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::PermissionDenied => "CAPTURE_PERMISSION_DENIED",
            Self::Capture(_) => "CAPTURE_FAILED",
            Self::MonitorNotFound(_) => "MONITOR_NOT_FOUND",
            Self::Busy => "CAPTURE_BUSY",
            Self::Storage(_) => "STORAGE_FAILED",
            Self::NotFound => "NOT_FOUND",
            Self::InvalidInput(_) => "INVALID_INPUT",
            Self::Other(_) => "UNKNOWN",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable() {
        assert_eq!(
            ScreenxError::PermissionDenied.code(),
            "CAPTURE_PERMISSION_DENIED"
        );
        assert_eq!(ScreenxError::MonitorNotFound(2).code(), "MONITOR_NOT_FOUND");
        assert_eq!(ScreenxError::Busy.code(), "CAPTURE_BUSY");
        assert_eq!(
            ScreenxError::InvalidInput("x".into()).code(),
            "INVALID_INPUT"
        );
    }
}
