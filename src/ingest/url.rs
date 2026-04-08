//! URL fetching and HTML-to-text conversion for web page ingestion.

use anyhow::Context;
use std::time::Duration;

/// Fetch a URL and return plain text content (HTML tags stripped).
/// Timeout: 10 seconds.
pub async fn fetch_url_text(url: &str) -> anyhow::Result<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .context("Failed to build HTTP client")?;

    let resp = client
        .get(url)
        .header("User-Agent", "graphify-rs/0.1")
        .send()
        .await
        .context("Failed to fetch URL")?;

    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("HTTP {status} fetching {url}");
    }

    let html = resp.text().await.context("Failed to read response body")?;
    Ok(strip_html(&html))
}

/// Strip HTML tags and extract text content using scraper.
fn strip_html(html: &str) -> String {
    let document = scraper::Html::parse_document(html);
    let mut text = String::new();

    for node in document.root_element().text() {
        let trimmed = node.trim();
        if !trimmed.is_empty() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(trimmed);
        }
    }

    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_html_basic() {
        let html = "<html><body><h1>Hello</h1><p>World</p></body></html>";
        let text = strip_html(html);
        assert!(text.contains("Hello"));
        assert!(text.contains("World"));
    }

    #[test]
    fn test_strip_html_empty() {
        assert!(strip_html("").is_empty());
    }

    #[test]
    fn test_strip_html_no_tags() {
        let text = strip_html("plain text");
        assert_eq!(text, "plain text");
    }
}
