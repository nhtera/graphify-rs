//! Security utilities for URL validation, path traversal prevention, and label sanitization.

use crate::error::SecurityError;
use std::path::{Path, PathBuf};
use url::Url;

/// Cloud metadata hostnames blocked to prevent SSRF to cloud provider metadata APIs.
fn is_cloud_metadata(host: &str) -> bool {
    host == "metadata.google.internal"
        || host == "metadata.google.com"
        || host == "169.254.169.254" // AWS/GCP/Azure metadata IP
}

/// Check if a host string matches the 172.16.0.0/12 private range (172.16–172.31).
fn is_private_172(host: &str) -> bool {
    if let Some(rest) = host.strip_prefix("172.")
        && let Some(octet_str) = rest.split('.').next()
            && let Ok(octet) = octet_str.parse::<u8>() {
                return (16..=31).contains(&octet);
            }
    false
}

/// Validate a URL string — only allow http/https schemes.
/// Rejects file://, ftp://, localhost, 127.0.0.1, and private IPs.
pub fn validate_url(input: &str) -> Result<Url, SecurityError> {
    let parsed = Url::parse(input)
        .map_err(|e| SecurityError::InvalidUrl(format!("failed to parse: {e}")))?;

    // Only allow http/https
    match parsed.scheme() {
        "http" | "https" => {}
        scheme => {
            return Err(SecurityError::InvalidUrl(format!(
                "scheme '{scheme}' not allowed, only http/https"
            )));
        }
    }

    // Reject localhost, private IPs, and cloud metadata endpoints
    if let Some(host) = parsed.host_str() {
        let lower = host.to_lowercase();
        if lower == "localhost"
            || lower == "127.0.0.1"
            || lower == "0.0.0.0"
            || lower == "::1"
            || lower.starts_with("10.")
            || lower.starts_with("192.168.")
            || is_private_172(host)
            || is_cloud_metadata(&lower)
        {
            return Err(SecurityError::InvalidUrl(format!(
                "private/local/metadata host '{host}' not allowed"
            )));
        }
    }

    Ok(parsed)
}

/// Sanitize a label for safe display.
/// Strips control characters, caps at 256 chars, HTML-escapes angle brackets & ampersands.
pub fn sanitize_label(label: &str) -> String {
    let cleaned: String = label.chars().filter(|c| !c.is_control()).collect();
    let truncated: String = if cleaned.chars().count() > 256 {
        cleaned.chars().take(256).collect()
    } else {
        cleaned
    };
    truncated
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Prevent path traversal — ensure the resolved path stays inside the root directory.
/// Returns the canonicalized path if safe, or a SecurityError if traversal detected.
pub fn prevent_path_traversal(path: &Path, root: &Path) -> Result<PathBuf, SecurityError> {
    let canonical_root = root
        .canonicalize()
        .map_err(|e| SecurityError::PathTraversal(format!("cannot resolve root: {e}")))?;

    let canonical_path = path
        .canonicalize()
        .map_err(|e| SecurityError::PathTraversal(format!("cannot resolve path: {e}")))?;

    if canonical_path.starts_with(&canonical_root) {
        Ok(canonical_path)
    } else {
        Err(SecurityError::PathTraversal(format!(
            "path '{}' escapes root '{}'",
            canonical_path.display(),
            canonical_root.display()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_valid_https_url() {
        assert!(validate_url("https://example.com/page").is_ok());
    }

    #[test]
    fn test_valid_http_url() {
        assert!(validate_url("http://example.com").is_ok());
    }

    #[test]
    fn test_reject_file_scheme() {
        assert!(validate_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn test_reject_localhost() {
        assert!(validate_url("http://localhost:8080").is_err());
    }

    #[test]
    fn test_reject_private_ip() {
        assert!(validate_url("http://192.168.1.1/api").is_err());
    }

    #[test]
    fn test_sanitize_strips_control_chars() {
        let input = "hello\x00world\x07!";
        let result = sanitize_label(input);
        assert_eq!(result, "helloworld!");
    }

    #[test]
    fn test_sanitize_caps_length() {
        let long = "a".repeat(300);
        let result = sanitize_label(&long);
        assert_eq!(result.len(), 256);
    }

    #[test]
    fn test_sanitize_escapes_html() {
        let result = sanitize_label("<script>alert('xss')</script>");
        assert!(!result.contains('<'));
        assert!(result.contains("&lt;"));
    }

    #[test]
    fn test_reject_cloud_metadata_google_internal() {
        assert!(validate_url("http://metadata.google.internal/computeMetadata/v1/").is_err());
    }

    #[test]
    fn test_reject_cloud_metadata_ip() {
        assert!(validate_url("http://169.254.169.254/latest/meta-data/").is_err());
    }

    #[test]
    fn test_reject_metadata_google_com() {
        assert!(validate_url("http://metadata.google.com/").is_err());
    }

    #[test]
    fn test_path_traversal_safe() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("safe.txt");
        std::fs::write(&file, "ok").unwrap();
        assert!(prevent_path_traversal(&file, dir.path()).is_ok());
    }

    #[test]
    fn test_path_traversal_blocked() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("safe.txt");
        std::fs::write(&file, "ok").unwrap();
        // Use /tmp as the evil path that escapes our dir
        let evil = PathBuf::from("/tmp");
        assert!(prevent_path_traversal(&evil, dir.path()).is_err());
    }
}
