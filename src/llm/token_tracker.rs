//! Thread-safe token usage accumulator for LLM cost accounting.
//!
//! Tracks input/output tokens across parallel extractions.
//! Display totals in build summary output.

use std::sync::atomic::{AtomicU32, Ordering};

/// Accumulates token usage across multiple LLM extractions (thread-safe).
#[derive(Debug, Default)]
pub struct TokenTracker {
    input_tokens: AtomicU32,
    output_tokens: AtomicU32,
    request_count: AtomicU32,
    error_count: AtomicU32,
}

impl TokenTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record tokens from a single extraction.
    pub fn record(&self, input: u32, output: u32) {
        self.input_tokens.fetch_add(input, Ordering::Relaxed);
        self.output_tokens.fetch_add(output, Ordering::Relaxed);
        self.request_count.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a failed extraction.
    pub fn record_error(&self) {
        self.error_count.fetch_add(1, Ordering::Relaxed);
    }

    /// Total input tokens consumed.
    pub fn total_input(&self) -> u32 {
        self.input_tokens.load(Ordering::Relaxed)
    }

    /// Total output tokens generated.
    pub fn total_output(&self) -> u32 {
        self.output_tokens.load(Ordering::Relaxed)
    }

    /// Total tokens (input + output).
    pub fn total_tokens(&self) -> u32 {
        self.total_input() + self.total_output()
    }

    /// Number of successful extraction requests.
    pub fn requests(&self) -> u32 {
        self.request_count.load(Ordering::Relaxed)
    }

    /// Number of failed extraction requests.
    pub fn errors(&self) -> u32 {
        self.error_count.load(Ordering::Relaxed)
    }

    /// Format a human-readable summary line.
    pub fn summary(&self) -> String {
        let input = self.total_input();
        let output = self.total_output();
        let reqs = self.requests();
        let errs = self.errors();

        if reqs == 0 && errs == 0 {
            return "LLM: no extractions".to_string();
        }

        let label = if reqs == 1 { "extraction" } else { "extractions" };
        let mut parts = vec![format!(
            "LLM: {reqs} {label}, {input} in / {output} out tokens"
        )];

        if errs > 0 {
            parts.push(format!("{errs} errors"));
        }

        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_record_and_totals() {
        let tracker = TokenTracker::new();
        tracker.record(100, 50);
        tracker.record(200, 75);

        assert_eq!(tracker.total_input(), 300);
        assert_eq!(tracker.total_output(), 125);
        assert_eq!(tracker.total_tokens(), 425);
        assert_eq!(tracker.requests(), 2);
    }

    #[test]
    fn test_error_tracking() {
        let tracker = TokenTracker::new();
        tracker.record_error();
        tracker.record_error();
        assert_eq!(tracker.errors(), 2);
    }

    #[test]
    fn test_summary_no_requests() {
        let tracker = TokenTracker::new();
        assert_eq!(tracker.summary(), "LLM: no extractions");
    }

    #[test]
    fn test_summary_with_data() {
        let tracker = TokenTracker::new();
        tracker.record(500, 200);
        let summary = tracker.summary();
        assert!(summary.contains("1 extraction,"));
        assert!(summary.contains("500 in"));
        assert!(summary.contains("200 out"));
    }
}
