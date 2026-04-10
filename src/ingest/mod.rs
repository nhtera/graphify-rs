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
    /// Remote image URL (.png, .jpg, .webp, .gif, .svg).
    ImageUrl,
    /// Remote PDF URL (not a local file).
    RemotePdf,
    /// YouTube video URL (feature-gated).
    #[cfg(feature = "video")]
    YouTube,
}

/// Classify a source string into a SourceKind.
///
/// Precedence: arXiv > tweet > YouTube > local PDF > local DOCX > local XLSX
/// > remote PDF > image URL > generic URL > local file.
pub fn classify_source(source: &str) -> SourceKind {
    if source.contains("arxiv.org") {
        SourceKind::Arxiv
    } else if tweet::is_tweet_url(source) {
        SourceKind::Tweet
    } else if is_youtube_url(source) {
        #[cfg(feature = "video")]
        return SourceKind::YouTube;
        // Without video feature, fall through to generic URL.
        #[cfg(not(feature = "video"))]
        SourceKind::Url
    } else if source.ends_with(".pdf") && Path::new(source).exists() {
        SourceKind::Pdf
    } else if source.ends_with(".docx") && Path::new(source).exists() {
        SourceKind::Docx
    } else if source.ends_with(".xlsx") && Path::new(source).exists() {
        SourceKind::Xlsx
    } else if is_remote_pdf_url(source) {
        SourceKind::RemotePdf
    } else if is_image_url(source) {
        SourceKind::ImageUrl
    } else if source.starts_with("http://") || source.starts_with("https://") {
        SourceKind::Url
    } else {
        SourceKind::LocalFile
    }
}

/// Check if a URL points to YouTube.
fn is_youtube_url(source: &str) -> bool {
    source.contains("youtube.com/watch") || source.contains("youtu.be/")
}

/// Check if a URL points to a remote PDF (not a local file).
fn is_remote_pdf_url(source: &str) -> bool {
    (source.starts_with("http://") || source.starts_with("https://"))
        && source.to_lowercase().ends_with(".pdf")
}

/// Check if a URL points to a remote image.
fn is_image_url(source: &str) -> bool {
    let lower = source.to_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && [".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg"]
            .iter()
            .any(|ext| lower.ends_with(ext))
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

    #[test]
    fn test_classify_remote_pdf() {
        assert_eq!(
            classify_source("https://example.com/paper.pdf"),
            SourceKind::RemotePdf
        );
    }

    #[test]
    fn test_classify_image_url() {
        assert_eq!(
            classify_source("https://example.com/photo.png"),
            SourceKind::ImageUrl
        );
        assert_eq!(
            classify_source("https://example.com/photo.jpg"),
            SourceKind::ImageUrl
        );
        assert_eq!(
            classify_source("https://example.com/photo.webp"),
            SourceKind::ImageUrl
        );
    }

    #[test]
    fn test_classify_youtube_without_feature() {
        // Without the video feature, YouTube URLs classify as generic Url.
        #[cfg(not(feature = "video"))]
        assert_eq!(
            classify_source("https://youtube.com/watch?v=abc"),
            SourceKind::Url
        );
    }

    #[test]
    fn test_is_youtube_url() {
        assert!(is_youtube_url("https://youtube.com/watch?v=abc"));
        assert!(is_youtube_url("https://youtu.be/abc"));
        assert!(!is_youtube_url("https://example.com"));
    }

    #[test]
    fn test_is_remote_pdf_url() {
        assert!(is_remote_pdf_url("https://example.com/file.pdf"));
        assert!(!is_remote_pdf_url("file.pdf"));
        assert!(!is_remote_pdf_url("https://example.com/file.txt"));
    }

    #[test]
    fn test_is_image_url() {
        assert!(is_image_url("https://example.com/img.png"));
        assert!(is_image_url("https://example.com/img.JPG"));
        assert!(!is_image_url("img.png"));
        assert!(!is_image_url("https://example.com/file.txt"));
    }
}
