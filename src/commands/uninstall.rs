//! Platform uninstall — reverse of install for all AI coding platforms.
//!
//! Removes SKILL.md directory, agent file section (between markers),
//! and any platform-specific hooks/configs.

use crate::commands::install::{InstallPlatform, PLATFORMS};
use crate::commands::install_templates::{MARKER, MARKER_END};
use std::path::{Path, PathBuf};

/// Arguments for the `uninstall` subcommand.
#[derive(clap::Args, Debug)]
pub struct UninstallArgs {
    /// Target platform to uninstall
    #[command(subcommand)]
    pub platform: InstallPlatform,
}

pub async fn run(args: UninstallArgs) -> anyhow::Result<()> {
    let key = args.platform.key();

    let config = PLATFORMS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, c)| c)
        .expect("platform config exists");

    // 1. Remove skill directory
    let home = dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Cannot determine home directory"))?;
    let skill_dir = if key == "windows" {
        let base = dirs::config_dir().unwrap_or_else(|| home.clone());
        base.join("graphify").join("skills")
    } else if key == "cursor" {
        // Cursor uses project-local .cursor/rules/graphify.mdc — no home dir skill.
        PathBuf::new()
    } else {
        home.join(config.skill_dir)
    };

    if !skill_dir.as_os_str().is_empty() && skill_dir.exists() {
        std::fs::remove_dir_all(&skill_dir)?;
        println!("✓ Removed {}", skill_dir.display());
    } else if key != "cursor" {
        println!("  (skill directory not found, skipping)");
    }

    // 2. Remove agent file section
    if !config.agent_file.is_empty() {
        let agent_path = PathBuf::from(config.agent_file);
        remove_section(&agent_path, MARKER, MARKER_END)?;
    }

    // 3. Remove platform-specific hooks/configs
    crate::commands::install_hooks::post_uninstall(key)?;

    // 4. Remove MCP config entry
    let mcp_paths: &[&str] = match key {
        "claude" => &[".mcp.json"],
        "cursor" => &[".cursor/mcp.json"],
        _ => &[],
    };
    for mcp_path in mcp_paths {
        crate::commands::install::remove_mcp_config(Path::new(mcp_path))?;
    }

    println!("✓ Uninstalled graphify for {}", config.name);
    Ok(())
}

/// Remove the section between start and end markers from a file.
/// Preserves all content outside the markers.
pub(crate) fn remove_section(path: &Path, marker_start: &str, marker_end: &str) -> anyhow::Result<()> {
    if !path.exists() {
        println!("  (agent file {} not found, skipping)", path.display());
        return Ok(());
    }

    let content = std::fs::read_to_string(path)?;
    if !content.contains(marker_start) {
        println!("  (no graphify section in {}, skipping)", path.display());
        return Ok(());
    }

    // Remove everything from marker_start line to marker_end line (inclusive),
    // plus any surrounding blank lines.
    let mut result = String::new();
    let mut inside_section = false;
    for line in content.lines() {
        if line.contains(marker_start) {
            inside_section = true;
            continue;
        }
        if inside_section {
            if line.contains(marker_end) {
                inside_section = false;
                continue;
            }
            continue; // Skip lines inside the section.
        }
        result.push_str(line);
        result.push('\n');
    }

    // Trim trailing blank lines but keep one final newline.
    let trimmed = result.trim_end();
    if trimmed.is_empty() {
        // File was only the graphify section — delete it.
        std::fs::remove_file(path)?;
        println!("  Removed {} (was empty after removal)", path.display());
    } else {
        std::fs::write(path, format!("{trimmed}\n"))?;
        println!("  Removed graphify section from {}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_remove_section_between_markers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        std::fs::write(
            &path,
            "# Existing\n\n<!-- graphify -->\n## Knowledge Graph\nstuff\n<!-- /graphify -->\n\n# More\n",
        )
        .unwrap();

        remove_section(&path, MARKER, MARKER_END).unwrap();

        let content = std::fs::read_to_string(&path).unwrap();
        assert!(!content.contains("graphify"));
        assert!(content.contains("# Existing"));
        assert!(content.contains("# More"));
    }

    #[test]
    fn test_remove_section_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("AGENTS.md");
        std::fs::write(&path, "# Content\nNo markers here\n").unwrap();

        // Should not error when markers absent
        remove_section(&path, MARKER, MARKER_END).unwrap();

        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("# Content"));
    }

    #[test]
    fn test_remove_section_deletes_empty_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        std::fs::write(
            &path,
            "<!-- graphify -->\n## Knowledge Graph\n<!-- /graphify -->\n",
        )
        .unwrap();

        remove_section(&path, MARKER, MARKER_END).unwrap();

        assert!(!path.exists());
    }

    #[test]
    fn test_remove_section_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nonexistent.md");
        // Should not error
        remove_section(&path, MARKER, MARKER_END).unwrap();
    }
}
