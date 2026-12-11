//! Input discovery and classification.

use std::path::{Path, PathBuf};

use crate::error::{AnalyzerError, Result};
use crate::report::{InputKind, InputRef};

/// A regular file selected for analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyzerInput {
    /// Absolute or caller-supplied path.
    pub path: PathBuf,
    /// Display form recorded in the report.
    pub display_path: String,
    /// Library media id when applicable.
    pub media_id: Option<String>,
    /// Detected kind.
    pub kind: InputKind,
    /// File size in bytes.
    pub size_bytes: u64,
}

impl AnalyzerInput {
    /// Inspect a filesystem path and classify it by extension.
    pub fn from_file(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let display_path = path.display().to_string();
        let metadata = std::fs::metadata(&path)
            .map_err(|_| AnalyzerError::InputNotFound(display_path.clone()))?;
        if !metadata.is_file() {
            return Err(AnalyzerError::InputNotFound(display_path));
        }
        let kind = kind_for_path(&path);
        Ok(Self {
            path,
            display_path,
            media_id: None,
            kind,
            size_bytes: metadata.len(),
        })
    }

    /// Report view of this input.
    #[must_use]
    pub fn to_ref(&self) -> InputRef {
        InputRef {
            path: self.display_path.clone(),
            media_id: self.media_id.clone(),
            kind: self.kind,
            size_bytes: self.size_bytes,
        }
    }
}

/// Classify a path by its extension. Unknown extensions become [`InputKind::Any`]
/// so byte-oriented analyzers (checksums, metadata) can still run.
#[must_use]
pub fn kind_for_path(path: &Path) -> InputKind {
    let Some(extension) = path.extension().and_then(|e| e.to_str()) else {
        return InputKind::Any;
    };
    match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "heif" | "avif" => {
            InputKind::Image
        }
        "mp4" | "m4v" | "mkv" | "webm" | "mov" | "avi" | "ts" | "m2ts" | "mts" => InputKind::Video,
        "wav" | "mp3" | "aac" | "m4a" | "flac" | "ogg" | "opus" => InputKind::Audio,
        "seq" => InputKind::Sequence,
        _ => InputKind::Any,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_classification_is_case_insensitive() {
        assert_eq!(kind_for_path(Path::new("a.JPG")), InputKind::Image);
        assert_eq!(kind_for_path(Path::new("a.Mp4")), InputKind::Video);
        assert_eq!(kind_for_path(Path::new("a.opus")), InputKind::Audio);
        assert_eq!(kind_for_path(Path::new("a.bin")), InputKind::Any);
        assert_eq!(kind_for_path(Path::new("no-extension")), InputKind::Any);
    }

    #[test]
    fn missing_file_is_reported() {
        let err = AnalyzerInput::from_file("definitely-not-a-real-file.mp4")
            .expect_err("missing file must fail");
        assert!(matches!(err, AnalyzerError::InputNotFound(_)));
    }

    #[test]
    fn temp_file_is_readable() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("clip.MP4");
        std::fs::write(&path, b"data").expect("write");
        let input = AnalyzerInput::from_file(&path).expect("input");
        assert_eq!(input.kind, InputKind::Video);
        assert_eq!(input.size_bytes, 4);
        assert_eq!(input.to_ref().size_bytes, 4);
    }
}
