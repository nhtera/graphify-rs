//! Watch event filtering — skip output dir, hidden files, unsupported extensions.
//! Also classifies files as code vs non-code for differential rebuild behavior.

use crate::commands::build_discovery::classify_file;
use crate::graph::NodeKind;
use notify_debouncer_mini::DebouncedEventKind;
use std::path::{Path, PathBuf};

/// Check if a file path is a code file (delegates to classify_file).
pub(super) fn is_code_file(path: &Path) -> bool {
    matches!(classify_file(path), Some(NodeKind::Code))
}

/// Check if a file path is a non-code file (document, paper, or image).
pub(super) fn is_non_code_file(path: &Path) -> bool {
    matches!(
        classify_file(path),
        Some(NodeKind::Document | NodeKind::Paper | NodeKind::Image)
    )
}

/// Classifies a file change event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ChangeKind {
    /// File exists (new or modified — caller disambiguates via graph lookup).
    Upsert,
    /// File was deleted.
    Deleted,
}

/// Filter debounced events: skip output dir, hidden files, unsupported extensions.
/// Returns deduplicated list of `(path, change_kind)`.
pub(super) fn filter_events(
    events: &[notify_debouncer_mini::DebouncedEvent],
    output_dir: &Path,
) -> Vec<(PathBuf, ChangeKind)> {
    let mut changes = Vec::new();

    for event in events {
        let path = &event.path;

        // Skip events inside output directory.
        let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
        if canonical.starts_with(output_dir) {
            continue;
        }

        // Skip hidden files (filename starts with '.', e.g. .DS_Store, .gitignore).
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('.'))
        {
            continue;
        }

        // Must have a classifiable extension.
        if classify_file(path).is_none() {
            continue;
        }

        let kind = match event.kind {
            DebouncedEventKind::Any => {
                if path.exists() {
                    ChangeKind::Upsert
                } else {
                    ChangeKind::Deleted
                }
            }
            DebouncedEventKind::AnyContinuous => continue,
            _ => continue,
        };

        // Deduplicate by path.
        if !changes.iter().any(|(p, _)| p == path) {
            changes.push((path.clone(), kind));
        }
    }

    changes
}
