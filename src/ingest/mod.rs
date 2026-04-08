//! Ingestion engine — source classification, URL/file/PDF/arXiv/tweet ingestion,
//! and incremental content hashing.

pub mod arxiv;
pub mod cache;
pub mod docx;
pub mod pdf;
pub mod tweet;
pub mod url;
pub mod xlsx;

use std::path::Path;

/// Classification of an input source for the `add` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceKind {
    /// Local file on disk (code, document, etc.).
    LocalFile,
    /// Generic web URL (HTML page).
    Url,
    /// arXiv paper URL.
    Arxiv,
    /// Twitter/X tweet URL.
    Tweet,
    /// Local PDF file.
    Pdf,
    /// Local .docx (Word) file.
    Docx,
    /// Local .xlsx (Excel) file.
    Xlsx,
}

/// Classify a source string into a SourceKind.
///
/// Precedence: arXiv > tweet > local PDF > local DOCX > local XLSX > generic URL > local file.
pub fn classify_source(source: &str) -> SourceKind {
    if source.contains("arxiv.org") {
        SourceKind::Arxiv
    } else if tweet::is_tweet_url(source) {
        SourceKind::Tweet
    } else if source.ends_with(".pdf") && Path::new(source).exists() {
        SourceKind::Pdf
    } else if source.ends_with(".docx") && Path::new(source).exists() {
        SourceKind::Docx
    } else if source.ends_with(".xlsx") && Path::new(source).exists() {
        SourceKind::Xlsx
    } else if source.starts_with("http://") || source.starts_with("https://") {
        SourceKind::Url
    } else {
        SourceKind::LocalFile
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_arxiv() {
        assert_eq!(
            classify_source("https://arxiv.org/abs/2301.12345"),
            SourceKind::Arxiv
        );
    }

    #[test]
    fn test_classify_tweet() {
        assert_eq!(
            classify_source("https://x.com/user/status/123"),
            SourceKind::Tweet
        );
        assert_eq!(
            classify_source("https://twitter.com/user/status/456"),
            SourceKind::Tweet
        );
    }

    #[test]
    fn test_classify_url() {
        assert_eq!(
            classify_source("https://example.com"),
            SourceKind::Url
        );
    }

    #[test]
    fn test_classify_local_file() {
        assert_eq!(
            classify_source("src/main.rs"),
            SourceKind::LocalFile
        );
    }
}
