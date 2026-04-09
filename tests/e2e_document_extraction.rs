//! E2E tests for PDF, DOCX, and XLSX text extraction.

mod common;

use graphify_rs::commands::build_discovery::{classify_file, discover_files};
use graphify_rs::graph::NodeKind;
use graphify_rs::ingest::{docx, pdf, xlsx};
use std::fs;
use std::io::Write;
use std::path::Path;
use tempfile::TempDir;

// --- File classification ---

#[test]
fn test_classify_docx_as_document() {
    assert_eq!(classify_file(Path::new("report.docx")), Some(NodeKind::Document));
}

#[test]
fn test_classify_xlsx_as_document() {
    assert_eq!(classify_file(Path::new("data.xlsx")), Some(NodeKind::Document));
}

#[test]
fn test_classify_pdf_as_paper() {
    assert_eq!(classify_file(Path::new("paper.pdf")), Some(NodeKind::Paper));
}

// --- Discovery integration ---

#[test]
fn test_discover_docx_files() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("report.docx"), "fake docx").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1, NodeKind::Document);
}

#[test]
fn test_discover_xlsx_files() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("data.xlsx"), "fake xlsx").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1, NodeKind::Document);
}

// --- PDF extraction ---

#[test]
fn test_pdf_empty_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("empty.pdf");
    fs::write(&path, b"").unwrap();
    let result = pdf::extract_pdf_text(&path).unwrap();
    assert!(result.is_empty());
}

#[test]
fn test_pdf_invalid_bytes() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("bad.pdf");
    fs::write(&path, b"this is not a PDF").unwrap();
    let result = pdf::extract_pdf_text(&path).unwrap();
    assert!(result.is_empty());
}

// --- DOCX extraction ---

/// Create a minimal valid .docx file (ZIP with word/document.xml).
fn create_test_docx(path: &Path, paragraphs: &[&str]) {
    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);

    // Content types (required by OOXML but we skip validation)
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored);

    // Write word/document.xml with test paragraphs
    zip.start_file("word/document.xml", options).unwrap();
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:body>"#,
    );
    for para in paragraphs {
        xml.push_str(&format!(
            r#"<w:p><w:r><w:t>{para}</w:t></w:r></w:p>"#
        ));
    }
    xml.push_str("</w:body></w:document>");
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap();
}

#[test]
fn test_docx_extract_single_paragraph() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test.docx");
    create_test_docx(&path, &["Hello World"]);
    let text = docx::extract_docx_text(&path).unwrap();
    assert_eq!(text, "Hello World");
}

#[test]
fn test_docx_extract_multiple_paragraphs() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test.docx");
    create_test_docx(&path, &["First paragraph", "Second paragraph", "Third"]);
    let text = docx::extract_docx_text(&path).unwrap();
    assert_eq!(text, "First paragraph\nSecond paragraph\nThird");
}

#[test]
fn test_docx_empty_document() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("empty.docx");
    create_test_docx(&path, &[]);
    let text = docx::extract_docx_text(&path).unwrap();
    assert!(text.is_empty());
}

#[test]
fn test_docx_invalid_zip() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("bad.docx");
    fs::write(&path, b"not a zip").unwrap();
    let text = docx::extract_docx_text(&path).unwrap();
    assert!(text.is_empty());
}

#[test]
fn test_docx_zip_without_document_xml() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("no_doc.docx");

    // Create a valid ZIP but without word/document.xml
    let file = fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("other.txt", options).unwrap();
    zip.write_all(b"not a docx").unwrap();
    zip.finish().unwrap();

    let text = docx::extract_docx_text(&path).unwrap();
    assert!(text.is_empty());
}

// --- XLSX extraction ---

#[test]
fn test_xlsx_invalid_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("bad.xlsx");
    fs::write(&path, b"not an xlsx").unwrap();
    let text = xlsx::extract_xlsx_text(&path).unwrap();
    assert!(text.is_empty());
}

// --- Source classification ---

#[test]
fn test_source_classify_docx() {
    use graphify_rs::ingest::{classify_source, SourceKind};
    // Non-existent .docx falls to LocalFile (file must exist for Docx classification).
    let kind = classify_source("nonexistent.docx");
    assert_eq!(kind, SourceKind::LocalFile);
}

#[test]
fn test_source_classify_existing_docx() {
    use graphify_rs::ingest::{classify_source, SourceKind};
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test.docx");
    fs::write(&path, b"fake").unwrap();
    let kind = classify_source(path.to_str().unwrap());
    assert_eq!(kind, SourceKind::Docx);
}

#[test]
fn test_source_classify_existing_xlsx() {
    use graphify_rs::ingest::{classify_source, SourceKind};
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test.xlsx");
    fs::write(&path, b"fake").unwrap();
    let kind = classify_source(path.to_str().unwrap());
    assert_eq!(kind, SourceKind::Xlsx);
}
