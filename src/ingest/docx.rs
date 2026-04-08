//! DOCX (Word) text extraction.
//!
//! A .docx file is a ZIP archive containing XML files. The main document
//! body lives in `word/document.xml`. This module unzips, parses the XML,
//! and extracts all `<w:t>` text runs into plain text.

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use std::io::Read;
use std::path::Path;

/// Maximum decompressed size for document.xml (50 MB) — ZIP bomb protection.
const MAX_DOCX_XML_SIZE: u64 = 50 * 1024 * 1024;

/// Extract text content from a .docx file.
/// Returns extracted text or an error if the file cannot be read/parsed.
/// Returns empty string for corrupted/empty archives.
pub fn extract_docx_text(path: &Path) -> anyhow::Result<String> {
    let file = std::fs::File::open(path)?;
    let mut archive = match zip::ZipArchive::new(file) {
        Ok(a) => a,
        Err(e) => {
            tracing::warn!("Failed to open .docx as ZIP {}: {e}", path.display());
            return Ok(String::new());
        }
    };

    // Read word/document.xml — the main body of the document.
    let xml_content = match archive.by_name("word/document.xml") {
        Ok(mut entry) => {
            // ZIP bomb protection: reject oversized document.xml.
            if entry.size() > MAX_DOCX_XML_SIZE {
                tracing::warn!(
                    "document.xml exceeds {}MB limit in {}",
                    MAX_DOCX_XML_SIZE / (1024 * 1024),
                    path.display()
                );
                return Ok(String::new());
            }
            let mut buf = String::new();
            entry.read_to_string(&mut buf)?;
            buf
        }
        Err(_) => {
            tracing::warn!("No word/document.xml in {}", path.display());
            return Ok(String::new());
        }
    };

    let text = extract_text_from_document_xml(&xml_content);
    Ok(text)
}

/// Parse `word/document.xml` and extract text from `<w:t>` elements.
/// Each paragraph becomes a newline-separated block.
fn extract_text_from_document_xml(xml: &str) -> String {
    let mut reader = Reader::from_str(xml);
    let mut output = String::new();
    let mut in_text_run = false;
    let mut current_paragraph = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e) | Event::Empty(ref e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    // <w:t> or <w:t xml:space="preserve">
                    b"t" => in_text_run = true,
                    // <w:tab/> — insert a tab character
                    b"tab" => current_paragraph.push('\t'),
                    // <w:br/> — line break within paragraph
                    b"br" => current_paragraph.push('\n'),
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"t" => in_text_run = false,
                    // End of paragraph — flush to output
                    b"p" => {
                        let trimmed = current_paragraph.trim();
                        if !trimmed.is_empty() {
                            if !output.is_empty() {
                                output.push('\n');
                            }
                            output.push_str(trimmed);
                        }
                        current_paragraph.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) if in_text_run => {
                if let Ok(text) = e.unescape() {
                    current_paragraph.push_str(&text);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                tracing::warn!("XML parse error in document.xml: {e}");
                break;
            }
            _ => {}
        }
    }

    // Flush any remaining paragraph text.
    let trimmed = current_paragraph.trim();
    if !trimmed.is_empty() {
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(trimmed);
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_text_from_simple_xml() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:r><w:t>Hello </w:t></w:r>
      <w:r><w:t>World</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t>Second paragraph</w:t></w:r>
    </w:p>
  </w:body>
</w:document>"#;
        let result = extract_text_from_document_xml(xml);
        assert_eq!(result, "Hello World\nSecond paragraph");
    }

    #[test]
    fn test_extract_empty_xml() {
        let xml = r#"<?xml version="1.0"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body></w:body>
</w:document>"#;
        let result = extract_text_from_document_xml(xml);
        assert!(result.is_empty());
    }

    #[test]
    fn test_nonexistent_file() {
        let result = extract_docx_text(Path::new("/nonexistent/file.docx"));
        assert!(result.is_err());
    }

    #[test]
    fn test_invalid_zip_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.docx");
        std::fs::write(&path, b"not a zip file").unwrap();
        let result = extract_docx_text(&path).unwrap();
        assert!(result.is_empty());
    }
}
