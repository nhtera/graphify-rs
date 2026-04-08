//! Watch event filtering — skip output dir, hidden files, unsupported extensions.

use crate::commands::build_discovery::classify_file;
use notify_debouncer_mini::DebouncedEventKind;
use std::path::{Path, PathBuf};

/// Classifies a file change event.
#[derive(Debug, Clone)]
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
