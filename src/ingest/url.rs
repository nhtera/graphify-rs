//! URL fetching and HTML-to-text conversion for web page ingestion.
//!
//! Includes SSRF protections: redirect validation (no file:// redirects),
//! DNS resolution validation (no private IPs via DNS rebinding).

use anyhow::Context;
use std::net::ToSocketAddrs;
use std::time::Duration;

/// Maximum number of redirects to follow.
const MAX_REDIRECTS: usize = 10;

/// Max response body size (10 MB).
const MAX_BODY_SIZE: u64 = 10 * 1024 * 1024;

/// Max binary download size (50 MB) — for images and PDFs.
const MAX_BINARY_SIZE: u64 = 50 * 1024 * 1024;

/// Fetch a URL and return plain text content (HTML tags stripped).
/// Applies SSRF protections: DNS resolution check + redirect validation.
pub async fn fetch_url_text(url: &str) -> anyhow::Result<String> {
    // Pre-flight: validate the initial URL's DNS resolves to a public IP.
    validate_dns(url)?;

    // Build client with no automatic redirects — we handle them manually.
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("Failed to build HTTP client")?;

    let mut current_url = url.to_string();
    let mut redirects = 0;

    loop {
        let resp = client
            .get(&current_url)
            .header("User-Agent", "graphify-rs/0.1")
            .send()
            .await
            .context("Failed to fetch URL")?;

        let status = resp.status();

        // Follow redirects manually with validation.
        if status.is_redirection() {
            redirects += 1;
            if redirects > MAX_REDIRECTS {
                anyhow::bail!("Too many redirects (>{MAX_REDIRECTS}) fetching {url}");
            }

            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| anyhow::anyhow!("Redirect without Location header"))?;

            // Resolve relative redirects against current URL.
            let redirect_url = reqwest::Url::parse(location)
                .or_else(|_| reqwest::Url::parse(&current_url).and_then(|base| base.join(location)))
                .context("Invalid redirect URL")?;

            // Block non-http(s) redirect schemes (e.g., file://, ftp://).
            match redirect_url.scheme() {
                "http" | "https" => {}
                scheme => {
                    anyhow::bail!(
                        "Blocked redirect to disallowed scheme '{scheme}': {redirect_url}"
                    );
                }
            }

            // Validate DNS of redirect target.
            validate_dns(redirect_url.as_str())?;

            current_url = redirect_url.to_string();
            continue;
        }

        if !status.is_success() {
            anyhow::bail!("HTTP {status} fetching {current_url}");
        }

        // Enforce body size limit.
        if let Some(len) = resp.content_length() {
            if len > MAX_BODY_SIZE {
                anyhow::bail!("Response too large ({len} bytes, max {MAX_BODY_SIZE})");
            }
        }

        let html = resp.text().await.context("Failed to read response body")?;
        return Ok(strip_html(&html));
    }
}

/// Fetch raw binary content from a URL with full SSRF protection.
/// Used for image and PDF downloads (max 50 MB).
pub async fn fetch_url_binary(url: &str) -> anyhow::Result<Vec<u8>> {
    validate_dns(url)?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("Failed to build HTTP client")?;

    let mut current_url = url.to_string();
    let mut redirects = 0;

    loop {
        let resp = client
            .get(&current_url)
            .header("User-Agent", "graphify-rs/0.1")
            .send()
            .await
            .context("Failed to fetch URL")?;

        let status = resp.status();

        if status.is_redirection() {
            redirects += 1;
            if redirects > MAX_REDIRECTS {
                anyhow::bail!("Too many redirects (>{MAX_REDIRECTS}) fetching {url}");
            }

            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| anyhow::anyhow!("Redirect without Location header"))?;

            let redirect_url = reqwest::Url::parse(location)
                .or_else(|_| reqwest::Url::parse(&current_url).and_then(|base| base.join(location)))
                .context("Invalid redirect URL")?;

            match redirect_url.scheme() {
                "http" | "https" => {}
                scheme => {
                    anyhow::bail!(
                        "Blocked redirect to disallowed scheme '{scheme}': {redirect_url}"
                    );
                }
            }

            validate_dns(redirect_url.as_str())?;
            current_url = redirect_url.to_string();
            continue;
        }

        if !status.is_success() {
            anyhow::bail!("HTTP {status} fetching {current_url}");
        }

        if let Some(len) = resp.content_length() {
            if len > MAX_BINARY_SIZE {
                anyhow::bail!("Response too large ({len} bytes, max {MAX_BINARY_SIZE})");
            }
        }

        let bytes = resp.bytes().await.context("Failed to read response body")?;
        return Ok(bytes.to_vec());
    }
}

/// Validate that a URL's hostname does not resolve to a private/loopback IP.
/// Prevents DNS rebinding SSRF attacks.
fn validate_dns(url: &str) -> anyhow::Result<()> {
    let parsed = reqwest::Url::parse(url).context("Invalid URL for DNS check")?;
    let host = parsed.host_str().unwrap_or("");
    let port = parsed.port_or_known_default().unwrap_or(443);

    // Only validate hostnames (not raw IPs — those are checked by validate_url).
    if host.is_empty() {
        return Ok(());
    }

    // Resolve DNS.
    let addr_str = format!("{host}:{port}");
    let addrs: Vec<_> = match addr_str.to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(_) => return Ok(()), // DNS failure is handled by reqwest later
    };

    for addr in &addrs {
        let ip = addr.ip();
        if ip.is_loopback()
            || ip.is_unspecified()
            || is_private_ip(&ip)
        {
            anyhow::bail!(
                "DNS for '{host}' resolved to private/loopback IP {ip} — possible DNS rebinding"
            );
        }
    }

    Ok(())
}

/// Check if an IP address is in a private range.
fn is_private_ip(ip: &std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.octets() == [169, 254, 169, 254] // Cloud metadata
        }
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback() || v6.is_unspecified()
        }
    }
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

    #[test]
    fn test_is_private_ip_v4() {
        let ip: std::net::IpAddr = "10.0.0.1".parse().unwrap();
        assert!(is_private_ip(&ip));
        let ip: std::net::IpAddr = "192.168.1.1".parse().unwrap();
        assert!(is_private_ip(&ip));
        let ip: std::net::IpAddr = "8.8.8.8".parse().unwrap();
        assert!(!is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_loopback() {
        let ip: std::net::IpAddr = "127.0.0.1".parse().unwrap();
        assert!(is_private_ip(&ip));
    }
}
