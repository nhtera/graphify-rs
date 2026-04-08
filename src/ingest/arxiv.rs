//! arXiv paper metadata fetching via the arXiv API.

use anyhow::Context;
use regex::Regex;
use std::time::Duration;

/// Metadata extracted from an arXiv paper.
#[derive(Debug, Clone)]
pub struct ArxivMeta {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub authors: Vec<String>,
}

/// Extract arXiv ID from a URL (e.g., "2301.12345" from "https://arxiv.org/abs/2301.12345").
pub fn parse_arxiv_id(url: &str) -> Option<String> {
    let re = Regex::new(r"(\d{4}\.\d{4,5})").ok()?;
    re.captures(url).map(|c| c[1].to_string())
}

/// Fetch arXiv paper metadata by ID using the arXiv Atom API.
pub async fn fetch_arxiv(arxiv_id: &str) -> anyhow::Result<ArxivMeta> {
    let api_url = format!("https://export.arxiv.org/api/query?id_list={arxiv_id}");

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .context("Failed to build HTTP client")?;

    let resp = client
        .get(&api_url)
        .header("User-Agent", "graphify-rs/0.1")
        .send()
        .await
        .context("Failed to fetch arXiv API")?;

    let xml = resp.text().await.context("Failed to read arXiv response")?;
    parse_arxiv_xml(&xml, arxiv_id)
}

/// Parse arXiv Atom XML response to extract metadata.
/// Uses simple string scanning (no heavy XML crate needed).
fn parse_arxiv_xml(xml: &str, arxiv_id: &str) -> anyhow::Result<ArxivMeta> {
    let title = extract_tag(xml, "title")
        .filter(|t| !t.starts_with("Error"))
        .unwrap_or_else(|| format!("arXiv:{arxiv_id}"));

    let summary = extract_tag(xml, "summary").unwrap_or_default();

    // Extract author names from <author><name>...</name></author> blocks
    let authors = extract_all_tags(xml, "name");

    Ok(ArxivMeta {
        id: arxiv_id.to_string(),
        title: title.trim().to_string(),
        summary: summary.trim().to_string(),
        authors,
    })
}

/// Extract text content of the first occurrence of a simple XML tag.
fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start_idx = xml.find(&open)?;
    let after_open = &xml[start_idx..];
    let content_start = after_open.find('>')? + 1;
    let content = &after_open[content_start..];
    let end_idx = content.find(&close)?;
    Some(content[..end_idx].to_string())
}

/// Extract text content from all occurrences of a simple XML tag.
fn extract_all_tags(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut results = Vec::new();
    let mut remaining = xml;

    while let Some(start) = remaining.find(&open) {
        let after_open = &remaining[start + open.len()..];
        if let Some(end) = after_open.find(&close) {
            results.push(after_open[..end].trim().to_string());
            remaining = &after_open[end + close.len()..];
        } else {
            break;
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_arxiv_id_from_abs_url() {
        let url = "https://arxiv.org/abs/2301.12345";
        assert_eq!(parse_arxiv_id(url), Some("2301.12345".to_string()));
    }

    #[test]
    fn test_parse_arxiv_id_from_pdf_url() {
        let url = "https://arxiv.org/pdf/2301.12345";
        assert_eq!(parse_arxiv_id(url), Some("2301.12345".to_string()));
    }

    #[test]
    fn test_parse_arxiv_id_no_match() {
        assert_eq!(parse_arxiv_id("https://example.com"), None);
    }

    #[test]
    fn test_extract_tag() {
        let xml = "<entry><title>My Paper</title></entry>";
        assert_eq!(extract_tag(xml, "title"), Some("My Paper".to_string()));
    }

    #[test]
    fn test_extract_all_tags() {
        let xml = "<name>Alice</name><name>Bob</name>";
        assert_eq!(extract_all_tags(xml, "name"), vec!["Alice", "Bob"]);
    }
}
