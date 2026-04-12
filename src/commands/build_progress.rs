//! Build progress UX — multi-stage progress tracking with summary table.
//!
//! Wraps `indicatif::MultiProgress` to provide labeled progress bars and spinners
//! for each build pipeline stage. Prints a formatted summary table at the end.

use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use std::time::{Duration, Instant};

/// Record of a completed build stage for the summary table.
struct StageRecord {
    name: &'static str,
    duration: Duration,
    items: u64,
    unit: &'static str,
}

/// Multi-stage progress tracker for the build pipeline.
pub struct BuildProgress {
    multi: MultiProgress,
    start: Instant,
    stages: Vec<StageRecord>,
}

impl BuildProgress {
    pub fn new() -> Self {
        Self {
            multi: MultiProgress::new(),
            start: Instant::now(),
            stages: Vec::new(),
        }
    }

    /// Create a bounded progress bar for a stage with known item count.
    pub fn stage_bar(&self, name: &'static str, total: u64) -> ProgressBar {
        let style = ProgressStyle::default_bar()
            .template("[{elapsed_precise}] {prefix} {bar:30} {pos}/{len} {msg}")
            .expect("valid template");
        let pb = self.multi.add(ProgressBar::new(total));
        pb.set_style(style);
        pb.set_prefix(name);
        pb
    }

    /// Create a spinner for unbounded stages (discovery, clustering).
    pub fn stage_spinner(&self, name: &'static str) -> ProgressBar {
        let style = ProgressStyle::default_spinner()
            .template("[{elapsed_precise}] {prefix} {spinner} {msg}")
            .expect("valid template");
        let pb = self.multi.add(ProgressBar::new_spinner());
        pb.set_style(style);
        pb.set_prefix(name);
        pb.enable_steady_tick(Duration::from_millis(120));
        pb
    }

    /// Record a completed stage for the summary table.
    pub fn record_stage(
        &mut self,
        name: &'static str,
        duration: Duration,
        items: u64,
        unit: &'static str,
    ) {
        self.stages.push(StageRecord {
            name,
            duration,
            items,
            unit,
        });
    }

    /// Print the final summary table with timing, counts, and graph stats.
    pub fn print_summary(
        &self,
        nodes: usize,
        edges: usize,
        communities: usize,
        modularity: f64,
        tokens_in: u32,
        tokens_out: u32,
    ) {
        let total = self.start.elapsed();

        // Calculate column widths.
        let name_w = self
            .stages
            .iter()
            .map(|s| s.name.len())
            .max()
            .unwrap_or(12)
            .max(12);
        let inner_w = name_w + 28; // name + time + items columns + separators

        // Top border.
        println!("\n\u{250C}{}\u{2510}", "\u{2500}".repeat(inner_w + 2));
        println!(
            "\u{2502} Build Complete {:>w$} \u{2502}",
            format!("Total: {:.1}s", total.as_secs_f64()),
            w = inner_w - 15
        );

        // Header separator.
        println!(
            "\u{251C}{}\u{252C}{}\u{252C}{}\u{2524}",
            "\u{2500}".repeat(name_w + 2),
            "\u{2500}".repeat(8),
            "\u{2500}".repeat(inner_w - name_w - 10)
        );
        println!(
            "\u{2502} {:<nw$} \u{2502} {:>6} \u{2502} {:<iw$} \u{2502}",
            "Stage",
            "Time",
            "Items",
            nw = name_w,
            iw = inner_w - name_w - 12
        );
        println!(
            "\u{251C}{}\u{253C}{}\u{253C}{}\u{2524}",
            "\u{2500}".repeat(name_w + 2),
            "\u{2500}".repeat(8),
            "\u{2500}".repeat(inner_w - name_w - 10)
        );

        // Stage rows.
        for stage in &self.stages {
            let time_str = format_duration(stage.duration);
            let items_str = if stage.items > 0 {
                format!("{} {}", stage.items, stage.unit)
            } else {
                String::new()
            };
            println!(
                "\u{2502} {:<nw$} \u{2502} {:>6} \u{2502} {:<iw$} \u{2502}",
                stage.name,
                time_str,
                items_str,
                nw = name_w,
                iw = inner_w - name_w - 12
            );
        }

        // Footer separator.
        println!(
            "\u{251C}{}\u{2534}{}\u{2534}{}\u{2524}",
            "\u{2500}".repeat(name_w + 2),
            "\u{2500}".repeat(8),
            "\u{2500}".repeat(inner_w - name_w - 10)
        );

        // Graph stats.
        println!(
            "\u{2502} Graph: {} nodes \u{00B7} {} edges \u{00B7} {} communities (Q={:.3}){} \u{2502}",
            nodes,
            edges,
            communities,
            modularity,
            " ".repeat(
                inner_w
                    .saturating_sub(
                        format!(
                            "Graph: {} nodes \u{00B7} {} edges \u{00B7} {} communities (Q={:.3})",
                            nodes, edges, communities, modularity
                        )
                        .len()
                    )
            ),
        );

        // LLM token stats (only if tokens were used).
        if tokens_in > 0 || tokens_out > 0 {
            let token_line = format!(
                "LLM: {} tokens in \u{00B7} {} tokens out",
                tokens_in, tokens_out
            );
            let pad = inner_w.saturating_sub(token_line.len());
            println!("\u{2502} {token_line}{} \u{2502}", " ".repeat(pad));
        }

        // Bottom border.
        println!("\u{2514}{}\u{2518}", "\u{2500}".repeat(inner_w + 2));
    }
}

/// Format a duration as a human-readable short string (e.g., "1.2s", "42ms").
fn format_duration(d: Duration) -> String {
    let ms = d.as_millis();
    if ms < 1000 {
        format!("{}ms", ms)
    } else {
        format!("{:.1}s", d.as_secs_f64())
    }
}
