//! Corpus size check — count total words across source files and warn on thresholds.

use std::path::Path;

/// Corpus size analysis result.
pub struct CorpusCheck {
    /// Total word count across all source files.
    pub total_words: usize,
    /// Number of files counted.
    pub file_count: usize,
    /// Warning message if corpus is too small or too large.
    pub warning: Option<String>,
}

/// Minimum word count below which the graph is "not worth it".
const MIN_WORDS: usize = 50_000;
/// Maximum word count above which token cost becomes significant.
const MAX_WORDS: usize = 500_000;

/// Count total words across all source files referenced in the graph.
/// Falls back to counting unique source_file entries from nodes.
pub fn check_corpus(source_files: &[String], graph_dir: &Path) -> CorpusCheck {
    let mut total_words = 0usize;
    let mut file_count = 0usize;

    for file_path in source_files {
        // Try resolving relative to graph_dir parent (project root).
        let abs = if Path::new(file_path).is_absolute() {
            std::path::PathBuf::from(file_path)
        } else {
            graph_dir
                .parent()
                .unwrap_or(graph_dir)
                .join(file_path)
        };

        if let Ok(content) = std::fs::read_to_string(&abs) {
            total_words += content.split_whitespace().count();
            file_count += 1;
        }
    }

    let warning = if total_words > 0 && total_words < MIN_WORDS {
        Some(format!(
            "⚠ Corpus is small ({total_words} words < {MIN_WORDS}). \
             Graph may lack meaningful structure — not worth a graph."
        ))
    } else if total_words > MAX_WORDS {
        Some(format!(
            "⚠ Corpus is large ({total_words} words > {MAX_WORDS}). \
             Expect high token cost for LLM extraction."
        ))
    } else {
        None
    };

    CorpusCheck {
        total_words,
        file_count,
        warning,
    }
}
