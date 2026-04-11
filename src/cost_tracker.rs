//! Cumulative LLM token cost tracking across builds.
//!
//! Persists per-run and lifetime totals to `graphify-out/cost.json`.
//! Each `graphify-rs build` with LLM extraction appends a run entry.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Cumulative cost data persisted to disk.
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct CostTracker {
    pub runs: Vec<CostRun>,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
}

/// A single build run's token usage.
#[derive(Serialize, Deserialize, Debug)]
pub struct CostRun {
    pub date: String,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub files: usize,
}

impl CostTracker {
    /// Load existing cost data or return empty tracker.
    pub fn load(path: &Path) -> Self {
        if path.exists() {
            std::fs::read_to_string(path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default()
        } else {
            Self::default()
        }
    }

    /// Record a new build run and update totals.
    pub fn record(&mut self, input: u32, output: u32, files: usize) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.runs.push(CostRun {
            date: format_iso8601(now),
            input_tokens: input,
            output_tokens: output,
            files,
        });
        self.total_input_tokens += input as u64;
        self.total_output_tokens += output as u64;
    }

    /// Persist to disk as pretty JSON.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json).context("Failed to write cost.json")?;
        Ok(())
    }
}

/// Format a Unix timestamp as ISO 8601 UTC string.
fn format_iso8601(secs: u64) -> String {
    let s = secs % 60;
    let m = (secs / 60) % 60;
    let h = (secs / 3600) % 24;
    let mut days = secs / 86400;

    // Convert days since epoch to y/m/d (simplified Gregorian).
    let mut year = 1970u64;
    loop {
        let days_in_year = if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
            366
        } else {
            365
        };
        if days < days_in_year {
            break;
        }
        days -= days_in_year;
        year += 1;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let months_days = [
        31,
        if leap { 29 } else { 28 },
        31, 30, 31, 30, 31, 31, 30, 31, 30, 31,
    ];
    let mut month = 0usize;
    for md in &months_days {
        if days < *md {
            break;
        }
        days -= md;
        month += 1;
    }

    format!(
        "{year:04}-{:02}-{:02}T{h:02}:{m:02}:{s:02}Z",
        month + 1,
        days + 1
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_load_empty() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("cost.json");
        let tracker = CostTracker::load(&path);
        assert!(tracker.runs.is_empty());
        assert_eq!(tracker.total_input_tokens, 0);
    }

    #[test]
    fn test_record_and_save_round_trip() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("cost.json");

        let mut tracker = CostTracker::default();
        tracker.record(500, 200, 10);
        tracker.save(&path).unwrap();

        let loaded = CostTracker::load(&path);
        assert_eq!(loaded.runs.len(), 1);
        assert_eq!(loaded.total_input_tokens, 500);
        assert_eq!(loaded.total_output_tokens, 200);
        assert_eq!(loaded.runs[0].files, 10);
    }

    #[test]
    fn test_cumulative_totals() {
        let mut tracker = CostTracker::default();
        tracker.record(100, 50, 5);
        tracker.record(200, 75, 8);

        assert_eq!(tracker.runs.len(), 2);
        assert_eq!(tracker.total_input_tokens, 300);
        assert_eq!(tracker.total_output_tokens, 125);
    }

    #[test]
    fn test_format_iso8601_epoch_zero() {
        assert_eq!(format_iso8601(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn test_format_iso8601_leap_year() {
        // 2000-02-29T00:00:00Z
        let secs = 951_782_400;
        assert_eq!(format_iso8601(secs), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn test_format_iso8601_known_date() {
        // 2025-11-01T12:00:00Z
        let secs = 1_761_998_400;
        assert_eq!(format_iso8601(secs), "2025-11-01T12:00:00Z");
    }
}
