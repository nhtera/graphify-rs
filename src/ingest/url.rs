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

/// Check if an IP address is in a private, reserved, or otherwise non-global range.
/// Covers RFC 1918 (private), RFC 5737 (documentation), RFC 6598 (shared/CGN),
/// RFC 6890 (special-purpose), and link-local ranges — matching Python's
/// `ipaddress.is_private | is_reserved | is_loopback | is_link_local` coverage.
fn is_private_ip(ip: &std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_private()                              // 10.0/8, 172.16/12, 192.168/16
                || v4.is_loopback()                      // 127.0/8
                || v4.is_link_local()                    // 169.254/16
                || v4.is_broadcast()                     // 255.255.255.255
                || v4.is_unspecified()                   // 0.0.0.0
                || v4.octets()[0] == 0                   // 0.0.0.0/8 "this network"
                || v4.octets() == [169, 254, 169, 254]   // Cloud metadata IP
                || {
                    let o = v4.octets();
                    // 100.64.0.0/10 — RFC 6598 shared address space (CGN)
                    (o[0] == 100 && (64..=127).contains(&o[1]))
                    // 192.0.0.0/24 — RFC 6890 IETF protocol assignments
                    || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                    // 192.0.2.0/24 — RFC 5737 documentation (TEST-NET-1)
                    || (o[0] == 192 && o[1] == 0 && o[2] == 2)
                    // 198.51.100.0/24 — RFC 5737 documentation (TEST-NET-2)
                    || (o[0] == 198 && o[1] == 51 && o[2] == 100)
                    // 203.0.113.0/24 — RFC 5737 documentation (TEST-NET-3)
                    || (o[0] == 203 && o[1] == 0 && o[2] == 113)
                    // 198.18.0.0/15 — RFC 2544 benchmarking
                    || (o[0] == 198 && (18..=19).contains(&o[1]))
                    // 224.0.0.0/4 — multicast (RFC 5771)
                    || (224..=239).contains(&o[0])
                    // 240.0.0.0/4 — reserved for future use
                    || o[0] >= 240
                }
        }
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()                             // ::1
                || v6.is_unspecified()                   // ::
                || {
                    let seg = v6.segments();
                    // fc00::/7 — unique local address (ULA, RFC 4193)
                    (seg[0] & 0xfe00) == 0xfc00
                    // fe80::/10 — link-local
                    || (seg[0] & 0xffc0) == 0xfe80
                    // 2001:db8::/32 — documentation range (RFC 3849)
                    || (seg[0] == 0x2001 && seg[1] == 0x0db8)
                    // ::ffff:0:0/96 — IPv4-mapped addresses: extract inner IPv4 and check
                    || (seg[0] == 0 && seg[1] == 0 && seg[2] == 0
                        && seg[3] == 0 && seg[4] == 0 && seg[5] == 0xffff
                        && {
                            let inner = std::net::Ipv4Addr::new(
                                (seg[6] >> 8) as u8, seg[6] as u8,
                                (seg[7] >> 8) as u8, seg[7] as u8,
                            );
                            is_private_ip(&std::net::IpAddr::V4(inner))
                        })
                }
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

    #[test]
    fn test_is_private_ip_rfc6598_cgn() {
        // 100.64.0.0/10 — shared address space (Carrier-Grade NAT)
        let ip: std::net::IpAddr = "100.64.0.1".parse().unwrap();
        assert!(is_private_ip(&ip));
        let ip: std::net::IpAddr = "100.127.255.254".parse().unwrap();
        assert!(is_private_ip(&ip));
        // Just outside the range
        let ip: std::net::IpAddr = "100.128.0.1".parse().unwrap();
        assert!(!is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_rfc5737_documentation() {
        // TEST-NET-1: 192.0.2.0/24
        let ip: std::net::IpAddr = "192.0.2.1".parse().unwrap();
        assert!(is_private_ip(&ip));
        // TEST-NET-2: 198.51.100.0/24
        let ip: std::net::IpAddr = "198.51.100.1".parse().unwrap();
        assert!(is_private_ip(&ip));
        // TEST-NET-3: 203.0.113.0/24
        let ip: std::net::IpAddr = "203.0.113.1".parse().unwrap();
        assert!(is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_rfc2544_benchmarking() {
        // 198.18.0.0/15
        let ip: std::net::IpAddr = "198.18.0.1".parse().unwrap();
        assert!(is_private_ip(&ip));
        let ip: std::net::IpAddr = "198.19.255.254".parse().unwrap();
        assert!(is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_reserved_future() {
        // 240.0.0.0/4
        let ip: std::net::IpAddr = "240.0.0.1".parse().unwrap();
        assert!(is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_v6_ula() {
        // fc00::/7 — unique local address
        let ip: std::net::IpAddr = "fd00::1".parse().unwrap();
        assert!(is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_v6_link_local() {
        // fe80::/10
        let ip: std::net::IpAddr = "fe80::1".parse().unwrap();
        assert!(is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_v6_documentation() {
        // 2001:db8::/32
        let ip: std::net::IpAddr = "2001:db8::1".parse().unwrap();
        assert!(is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_public_v6() {
        // Regular public IPv6 should not be flagged
        let ip: std::net::IpAddr = "2607:f8b0:4004:800::200e".parse().unwrap();
        assert!(!is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_multicast() {
        // 224.0.0.0/4 — multicast range (224-239)
        let ip: std::net::IpAddr = "224.0.0.1".parse().unwrap();
        assert!(is_private_ip(&ip));
        let ip: std::net::IpAddr = "239.255.255.255".parse().unwrap();
        assert!(is_private_ip(&ip));
    }

    #[test]
    fn test_is_private_ip_boundary_negative() {
        // Just outside each range — should NOT be blocked
        let ip: std::net::IpAddr = "100.63.255.255".parse().unwrap();
        assert!(!is_private_ip(&ip), "100.63.x should be public (below CGN range)");
        let ip: std::net::IpAddr = "198.17.255.255".parse().unwrap();
        assert!(!is_private_ip(&ip), "198.17.x should be public (below benchmarking range)");
        let ip: std::net::IpAddr = "198.20.0.1".parse().unwrap();
        assert!(!is_private_ip(&ip), "198.20.x should be public (above benchmarking range)");
        let ip: std::net::IpAddr = "223.255.255.255".parse().unwrap();
        assert!(!is_private_ip(&ip), "223.x should be public (below multicast range)");
    }

    #[test]
    fn test_is_private_ip_v6_ipv4_mapped_private() {
        // ::ffff:127.0.0.1 — IPv4-mapped loopback, should be blocked
        let ip: std::net::IpAddr = "::ffff:127.0.0.1".parse().unwrap();
        assert!(is_private_ip(&ip), "IPv4-mapped loopback should be blocked");
        // ::ffff:10.0.0.1 — IPv4-mapped private
        let ip: std::net::IpAddr = "::ffff:10.0.0.1".parse().unwrap();
        assert!(is_private_ip(&ip), "IPv4-mapped private should be blocked");
    }

    #[test]
    fn test_is_private_ip_v6_ipv4_mapped_public() {
        // ::ffff:8.8.8.8 — IPv4-mapped public, should NOT be blocked
        let ip: std::net::IpAddr = "::ffff:8.8.8.8".parse().unwrap();
        assert!(!is_private_ip(&ip), "IPv4-mapped public IP should be allowed");
        // ::ffff:93.184.216.34 — IPv4-mapped example.com
        let ip: std::net::IpAddr = "::ffff:93.184.216.34".parse().unwrap();
        assert!(!is_private_ip(&ip), "IPv4-mapped example.com should be allowed");
    }

    #[test]
    fn test_is_private_ip_broadcast_and_this_network() {
        let ip: std::net::IpAddr = "255.255.255.255".parse().unwrap();
        assert!(is_private_ip(&ip), "broadcast should be blocked");
        let ip: std::net::IpAddr = "0.1.0.0".parse().unwrap();
        assert!(is_private_ip(&ip), "0.0.0.0/8 'this network' should be blocked");
    }
}
