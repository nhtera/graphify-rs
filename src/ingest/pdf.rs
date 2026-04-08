//! PDF text extraction using the `pdf-extract` crate.
//!
//! Replaces the previous best-effort byte-scanning approach with a proper
//! PDF parser that handles text streams, font encoding, and page layout.
//! Falls back to empty string for encrypted or corrupted PDFs.

use std::path::Path;

/// Extract text content from a PDF file.
/// Returns extracted text or an error if the file cannot be read.
/// Falls back to empty string for encrypted/complex PDFs that fail parsing.
pub fn extract_pdf_text(path: &Path) -> anyhow::Result<String> {
    let bytes = std::fs::read(path)?;
    if bytes.is_empty() {
        return Ok(String::new());
    }

    match pdf_extract::extract_text_from_mem(&bytes) {
        Ok(text) => {
            let cleaned = clean_extracted_text(&text);
            Ok(cleaned)
        }
        Err(e) => {
            tracing::warn!(
                "pdf-extract failed for {}: {e}. Returning empty text.",
                path.display()
            );
            Ok(String::new())
        }
    }
}

/// Clean extracted PDF text: collapse whitespace, trim empty lines.
fn clean_extracted_text(raw: &str) -> String {
    raw.lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_empty_pdf() {
        // Empty bytes should return empty string, not error.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.pdf");
        std::fs::write(&path, b"").unwrap();
        let result = extract_pdf_text(&path).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_extract_invalid_pdf() {
        // Invalid/corrupted PDF bytes should return empty string, not error.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.pdf");
        std::fs::write(&path, b"not a real pdf").unwrap();
        let result = extract_pdf_text(&path).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_clean_extracted_text() {
        let raw = "  Hello  \n\n  World  \n\n\n  Test  ";
        let cleaned = clean_extracted_text(raw);
        assert_eq!(cleaned, "Hello\nWorld\nTest");
    }

    #[test]
    fn test_nonexistent_file() {
        let result = extract_pdf_text(Path::new("/nonexistent/file.pdf"));
        assert!(result.is_err());
    }
}
