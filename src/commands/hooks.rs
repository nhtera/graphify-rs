//! Git hook management — install/uninstall/status for post-commit and post-checkout hooks.
//!
//! Uses marker comments (`# graphify-hook-start` / `# graphify-hook-end`) to
//! coexist with existing hooks. Never overwrites content outside markers.

use std::path::{Path, PathBuf};

/// Arguments for the `hooks` subcommand.
#[derive(clap::Args, Debug)]
pub struct HooksArgs {
    #[command(subcommand)]
    pub action: HooksAction,
}

#[derive(clap::Subcommand, Debug)]
pub enum HooksAction {
    /// Install graphify git hooks (post-commit, post-checkout)
    Install(HooksInstallArgs),
    /// Remove graphify git hooks
    Uninstall,
    /// Check hook installation status
    Status,
}

#[derive(clap::Args, Debug)]
pub struct HooksInstallArgs {
    /// Graph output directory (passed to hook scripts)
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub output: PathBuf,
}

const MARKER_START: &str = "# graphify-hook-start";
const MARKER_END: &str = "# graphify-hook-end";
const HOOK_NAMES: &[&str] = &["post-commit", "post-checkout"];

pub async fn run(args: HooksArgs) -> anyhow::Result<()> {
    match args.action {
        HooksAction::Install(install_args) => run_install(&install_args),
        HooksAction::Uninstall => run_uninstall(),
        HooksAction::Status => run_status(),
    }
}

fn run_install(args: &HooksInstallArgs) -> anyhow::Result<()> {
    let hooks_dir = find_hooks_dir()?;
    std::fs::create_dir_all(&hooks_dir)?;

    let graph_dir = args.output.display().to_string();

    // Reject paths with shell metacharacters to prevent injection.
    if graph_dir.chars().any(|c| matches!(c, ';' | '|' | '&' | '$' | '`' | '\'' | '"' | '\n' | '\r')) {
        anyhow::bail!("Output path contains shell metacharacters. Use a simple path without special characters.");
    }

    let post_commit = format!(
        "{MARKER_START}\n\
         # Auto-rebuild graph on commit (graphify-rs)\n\
         if command -v graphify-rs >/dev/null 2>&1; then\n\
         \x20 graphify-rs build --update . -o '{graph_dir}' 2>/dev/null &\n\
         fi\n\
         {MARKER_END}"
    );
    let post_checkout = format!(
        "{MARKER_START}\n\
         # Rebuild graph on branch switch (graphify-rs)\n\
         if [ \"$3\" = \"1\" ] && [ -d '{graph_dir}' ]; then\n\
         \x20 if command -v graphify-rs >/dev/null 2>&1; then\n\
         \x20   graphify-rs build -o '{graph_dir}' 2>/dev/null &\n\
         \x20 fi\n\
         fi\n\
         {MARKER_END}"
    );

    install_hook(&hooks_dir, "post-commit", &post_commit)?;
    install_hook(&hooks_dir, "post-checkout", &post_checkout)?;

    println!("✓ Installed graphify hooks in {}", hooks_dir.display());
    println!("  post-commit:  auto-rebuild on commit");
    println!("  post-checkout: rebuild on branch switch");
    Ok(())
}

fn run_uninstall() -> anyhow::Result<()> {
    let hooks_dir = find_hooks_dir()?;
    let mut removed = 0;
    for name in HOOK_NAMES {
        if uninstall_hook(&hooks_dir, name)? {
            removed += 1;
            println!("✓ Removed graphify hook: {name}");
        }
    }
    if removed == 0 {
        println!("No graphify hooks found.");
    }
    Ok(())
}

fn run_status() -> anyhow::Result<()> {
    let hooks_dir = find_hooks_dir()?;
    for name in HOOK_NAMES {
        let installed = check_hook(&hooks_dir, name);
        let icon = if installed { "✓" } else { "✗" };
        let status = if installed { "installed" } else { "not installed" };
        println!("  {icon} {name}: {status}");
    }
    Ok(())
}

/// Locate the git hooks directory via `git rev-parse --git-dir`.
fn find_hooks_dir() -> anyhow::Result<PathBuf> {
    let output = std::process::Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .output()
        .map_err(|e| anyhow::anyhow!("Failed to run git: {e}"))?;

    if !output.status.success() {
        anyhow::bail!("Not a git repository (or git is not installed)");
    }

    let git_dir = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(PathBuf::from(git_dir).join("hooks"))
}

/// Install a hook: append or replace content between markers.
fn install_hook(hooks_dir: &Path, hook_name: &str, content: &str) -> anyhow::Result<()> {
    let path = hooks_dir.join(hook_name);
    let existing = std::fs::read_to_string(&path).unwrap_or_default();

    let new_content = if existing.contains(MARKER_START) {
        // Replace existing graphify section.
        replace_between_markers(&existing, content)
    } else if existing.is_empty() {
        // New file — add shebang.
        format!("#!/bin/sh\n{content}\n")
    } else {
        // Append to existing hook.
        format!("{existing}\n{content}\n")
    };

    std::fs::write(&path, &new_content)?;
    set_executable(&path)?;
    Ok(())
}

/// Remove content between markers. Returns true if markers were found.
fn uninstall_hook(hooks_dir: &Path, hook_name: &str) -> anyhow::Result<bool> {
    let path = hooks_dir.join(hook_name);
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return Ok(false),
    };

    if !content.contains(MARKER_START) {
        return Ok(false);
    }

    let cleaned = remove_between_markers(&content);
    let trimmed = cleaned.trim();

    if trimmed.is_empty() || trimmed == "#!/bin/sh" {
        std::fs::remove_file(&path)?;
    } else {
        std::fs::write(&path, format!("{trimmed}\n"))?;
    }

    Ok(true)
}

/// Check if a hook file contains graphify markers.
fn check_hook(hooks_dir: &Path, hook_name: &str) -> bool {
    let path = hooks_dir.join(hook_name);
    std::fs::read_to_string(&path)
        .map(|c| c.contains(MARKER_START))
        .unwrap_or(false)
}

/// Replace content between markers (inclusive) with new content.
fn replace_between_markers(text: &str, replacement: &str) -> String {
    let mut result = String::new();
    let mut skipping = false;
    for line in text.lines() {
        if line.trim() == MARKER_START {
            skipping = true;
            continue;
        }
        if line.trim() == MARKER_END {
            skipping = false;
            continue;
        }
        if !skipping {
            result.push_str(line);
            result.push('\n');
        }
    }
    // Insert replacement before trailing newline.
    let trimmed = result.trim_end();
    if trimmed.is_empty() {
        format!("{replacement}\n")
    } else {
        format!("{trimmed}\n{replacement}\n")
    }
}

/// Remove content between markers (inclusive).
fn remove_between_markers(text: &str) -> String {
    let mut result = String::new();
    let mut skipping = false;
    for line in text.lines() {
        if line.trim() == MARKER_START {
            skipping = true;
            continue;
        }
        if line.trim() == MARKER_END {
            skipping = false;
            continue;
        }
        if !skipping {
            result.push_str(line);
            result.push('\n');
        }
    }
    result
}

/// Set file as executable (Unix only).
#[cfg(unix)]
fn set_executable(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let perms = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> anyhow::Result<()> {
    Ok(()) // No-op on non-Unix platforms.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_replace_between_markers() {
        let existing = "#!/bin/sh\n# graphify-hook-start\nold content\n# graphify-hook-end\nother stuff\n";
        let result = replace_between_markers(existing, "# graphify-hook-start\nnew content\n# graphify-hook-end");
        assert!(result.contains("new content"));
        assert!(result.contains("other stuff"));
        assert!(!result.contains("old content"));
    }

    #[test]
    fn test_remove_between_markers() {
        let text = "#!/bin/sh\n# graphify-hook-start\nhook content\n# graphify-hook-end\nkeep this\n";
        let result = remove_between_markers(text);
        assert!(!result.contains("hook content"));
        assert!(result.contains("keep this"));
        assert!(result.contains("#!/bin/sh"));
    }

    #[test]
    fn test_check_hook_false() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!check_hook(dir.path(), "post-commit"));
    }

    #[test]
    fn test_install_and_check() {
        let dir = tempfile::tempdir().unwrap();
        let content = "# graphify-hook-start\ntest\n# graphify-hook-end";
        install_hook(dir.path(), "post-commit", content).unwrap();
        assert!(check_hook(dir.path(), "post-commit"));

        let file_content = std::fs::read_to_string(dir.path().join("post-commit")).unwrap();
        assert!(file_content.starts_with("#!/bin/sh"));
        assert!(file_content.contains("test"));
    }

    #[test]
    fn test_uninstall_removes_content() {
        let dir = tempfile::tempdir().unwrap();
        let content = "# graphify-hook-start\ntest\n# graphify-hook-end";
        install_hook(dir.path(), "post-commit", content).unwrap();
        assert!(check_hook(dir.path(), "post-commit"));

        let removed = uninstall_hook(dir.path(), "post-commit").unwrap();
        assert!(removed);
        // File should be deleted since only shebang + markers.
        assert!(!dir.path().join("post-commit").exists());
    }

    #[test]
    fn test_install_preserves_existing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("post-commit");
        std::fs::write(&path, "#!/bin/sh\necho 'existing hook'\n").unwrap();

        let content = "# graphify-hook-start\ngraphify stuff\n# graphify-hook-end";
        install_hook(dir.path(), "post-commit", content).unwrap();

        let result = std::fs::read_to_string(&path).unwrap();
        assert!(result.contains("existing hook"));
        assert!(result.contains("graphify stuff"));
    }
}
