//! Tweet fetching via Twitter/X oEmbed API.

use anyhow::Context;
use std::time::Duration;

/// Data extracted from a tweet.
#[derive(Debug, Clone)]
pub struct TweetData {
    pub text: String,
    pub author: Option<String>,
    pub url: String,
}

/// Fetch tweet content via the oEmbed API.
/// Works without authentication for public tweets.
pub async fn fetch_tweet(tweet_url: &str) -> anyhow::Result<TweetData> {
    let oembed_url = format!(
        "https://publish.twitter.com/oembed?url={}&omit_script=true",
        urlencoding::encode(tweet_url)
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .context("Failed to build HTTP client")?;

    let resp = client
        .get(&oembed_url)
        .header("User-Agent", "graphify-rs/0.1")
        .send()
        .await
        .context("Failed to fetch oEmbed API")?;

    if !resp.status().is_success() {
        anyhow::bail!("oEmbed API returned HTTP {}", resp.status());
    }

    let json: serde_json::Value = resp.json().await.context("Failed to parse oEmbed JSON")?;

    let html = json["html"]
        .as_str()
        .unwrap_or("")
        .to_string();

    let author = json["author_name"].as_str().map(|s| s.to_string());

    // Strip HTML from the embedded tweet to get plain text.
    let text = strip_tweet_html(&html);

    Ok(TweetData {
        text,
        author,
        url: tweet_url.to_string(),
    })
}

/// Strip HTML tags from tweet embed HTML to extract plain text.
fn strip_tweet_html(html: &str) -> String {
    let document = scraper::Html::parse_fragment(html);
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

/// Check if a URL is a Twitter/X tweet URL.
pub fn is_tweet_url(url: &str) -> bool {
    (url.contains("x.com/") || url.contains("twitter.com/")) && url.contains("/status/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_tweet_url_x() {
        assert!(is_tweet_url("https://x.com/user/status/123"));
    }

    #[test]
    fn test_is_tweet_url_twitter() {
        assert!(is_tweet_url("https://twitter.com/user/status/456"));
    }

    #[test]
    fn test_is_not_tweet_url() {
        assert!(!is_tweet_url("https://example.com"));
        assert!(!is_tweet_url("https://x.com/user"));
    }

    #[test]
    fn test_strip_tweet_html() {
        let html = "<blockquote><p>Hello world</p>&mdash; Author</blockquote>";
        let text = strip_tweet_html(html);
        assert!(text.contains("Hello world"));
    }
}
