//! Basic PDF text extraction.
//!
//! Uses a simple byte-scanning approach to extract text streams from PDFs.
//! For complex PDFs, falls back to filename-only node (no content extraction).

use std::path::Path;

/// Extract text content from a PDF file.
/// Returns extracted text or an error if the file cannot be read.
/// Falls back to empty string for encrypted/complex PDFs.
pub fn extract_pdf_text(path: &Path) -> anyhow::Result<String> {
    let bytes = std::fs::read(path)?;
    let text = extract_text_from_bytes(&bytes);
    Ok(text)
}

/// Scan PDF bytes for text between stream/endstream markers.
/// This is a best-effort extraction — works for simple text PDFs.
fn extract_text_from_bytes(bytes: &[u8]) -> String {
    let content = String::from_utf8_lossy(bytes);
    let mut result = String::new();

    // Look for text between BT (begin text) and ET (end text) operators
    let mut remaining = content.as_ref();
    while let Some(bt_pos) = remaining.find("BT") {
        let after_bt = &remaining[bt_pos + 2..];
        if let Some(et_pos) = after_bt.find("ET") {
            let text_block = &after_bt[..et_pos];
            // Extract text from Tj and TJ operators
            extract_tj_text(text_block, &mut result);
            remaining = &after_bt[et_pos + 2..];
        } else {
            break;
        }
    }

    // If no text found via BT/ET, try extracting readable ASCII sequences
    if result.trim().is_empty() {
        result = extract_readable_ascii(bytes);
    }

    result
}

/// Extract text from PDF Tj/TJ text-showing operators.
fn extract_tj_text(block: &str, output: &mut String) {
    for segment in block.split("Tj") {
        if let Some(start) = segment.rfind('(')
            && let Some(end) = segment[start..].find(')')
        {
            let text = &segment[start + 1..start + end];
            if !text.is_empty() {
                if !output.is_empty() {
                    output.push(' ');
                }
                output.push_str(text);
            }
        }
    }
}

/// Last-resort: extract readable ASCII sequences from binary data.
fn extract_readable_ascii(bytes: &[u8]) -> String {
    let mut result = String::new();
    let mut current_word = String::new();

    for &byte in bytes {
        if byte.is_ascii_alphanumeric() || byte == b' ' || byte == b'.' {
            current_word.push(byte as char);
        } else if current_word.len() > 4 {
            // Only keep sequences longer than 4 chars (filter noise)
            if !result.is_empty() {
                result.push(' ');
            }
            result.push_str(current_word.trim());
            current_word.clear();
        } else {
            current_word.clear();
        }
    }

    if current_word.len() > 4 {
        if !result.is_empty() {
            result.push(' ');
        }
        result.push_str(current_word.trim());
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_readable_ascii() {
        let bytes = b"Hello World\x00\x01\x02Short\x00\x01Long enough text";
        let text = extract_readable_ascii(bytes);
        assert!(text.contains("Hello World"));
        assert!(text.contains("Long enough text"));
    }

    #[test]
    fn test_extract_empty_bytes() {
        let text = extract_text_from_bytes(&[]);
        assert!(text.is_empty());
    }
}
