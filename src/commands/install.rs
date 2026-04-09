//! Platform install — install graphify as a skill for AI coding platforms.
//!
//! Writes SKILL.md to the platform's skill directory and appends a snippet
//! to the project's agent file (CLAUDE.md or AGENTS.md). Idempotent via
//! HTML comment markers.

use crate::commands::install_templates::{AGENT_SNIPPET, MARKER, SKILL_TEMPLATE};
use std::path::{Path, PathBuf};

/// Arguments for the `install` subcommand.
#[derive(clap::Args, Debug)]
pub struct InstallArgs {
    /// Target platform
    #[command(subcommand)]
    pub platform: InstallPlatform,
}

#[derive(clap::Subcommand, Debug)]
pub enum InstallPlatform {
    /// Install for Claude Code (Anthropic)
    Claude,
    /// Install for Codex CLI (OpenAI)
    Codex,
    /// Install for OpenCode
    Opencode,
    /// Install for Claw
    Claw,
    /// Install for Droid
    Droid,
    /// Install for Windows (AppData)
    Windows,
    /// Install for Cursor
    Cursor,
    /// Install for Trae
    Trae,
    /// Install for Trae CN
    TraeCn,
}

struct PlatformConfig {
    /// Relative path from home dir to skill directory.
    skill_dir: &'static str,
    /// Agent file name in project root.
    agent_file: &'static str,
    /// Display name for messages.
    name: &'static str,
}

const PLATFORMS: &[(&str, PlatformConfig)] = &[
    ("claude", PlatformConfig {
        skill_dir: ".claude/skills/graphify",
        agent_file: "CLAUDE.md",
        name: "Claude Code",
    }),
    ("codex", PlatformConfig {
        skill_dir: ".agents/skills/graphify",
        agent_file: "AGENTS.md",
        name: "Codex CLI",
    }),
    ("opencode", PlatformConfig {
        skill_dir: ".config/opencode/skills/graphify",
        agent_file: "AGENTS.md",
        name: "OpenCode",
    }),
    ("claw", PlatformConfig {
        skill_dir: ".claw/skills/graphify",
        agent_file: "AGENTS.md",
        name: "Claw",
    }),
    ("droid", PlatformConfig {
        skill_dir: ".droid/skills/graphify",
        agent_file: "AGENTS.md",
        name: "Droid",
    }),
    ("windows", PlatformConfig {
        skill_dir: ".config/graphify/skills",
        agent_file: "CLAUDE.md",
        name: "Windows",
    }),
    ("cursor", PlatformConfig {
        skill_dir: ".cursor/skills/graphify",
        agent_file: "AGENTS.md",
        name: "Cursor",
    }),
    ("trae", PlatformConfig {
        skill_dir: ".trae/skills/graphify",
        agent_file: "AGENTS.md",
        name: "Trae",
    }),
    ("trae-cn", PlatformConfig {
        skill_dir: ".trae-cn/skills/graphify",
        agent_file: "AGENTS.md",
        name: "Trae CN",
    }),
];

pub async fn run(args: InstallArgs) -> anyhow::Result<()> {
    let key = match args.platform {
        InstallPlatform::Claude => "claude",
        InstallPlatform::Codex => "codex",
        InstallPlatform::Opencode => "opencode",
        InstallPlatform::Claw => "claw",
        InstallPlatform::Droid => "droid",
        InstallPlatform::Windows => "windows",
        InstallPlatform::Cursor => "cursor",
        InstallPlatform::Trae => "trae",
        InstallPlatform::TraeCn => "trae-cn",
    };

    let config = PLATFORMS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, c)| c)
        .expect("platform config exists");

    let home = dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Cannot determine home directory"))?;
    let skill_dir = if key == "windows" {
        // On Windows, use %APPDATA% (config_dir); on other platforms, fall back to home.
        let base = dirs::config_dir().unwrap_or_else(|| home.clone());
        base.join("graphify").join("skills")
    } else {
        home.join(config.skill_dir)
    };

    // 1. Write SKILL.md
    std::fs::create_dir_all(&skill_dir)?;
    let skill_path = skill_dir.join("SKILL.md");
    std::fs::write(&skill_path, SKILL_TEMPLATE)?;
    println!("✓ Wrote {}", skill_path.display());

    // 2. Write version file
    let version_path = skill_dir.join(".graphify_version");
    std::fs::write(&version_path, env!("CARGO_PKG_VERSION"))?;

    // 3. Append to agent file (idempotent)
    let agent_path = PathBuf::from(config.agent_file);
    append_if_missing(&agent_path, AGENT_SNIPPET, MARKER)?;

    println!("✓ Installed graphify for {} (v{})", config.name, env!("CARGO_PKG_VERSION"));
    println!("  Skill:  {}", skill_path.display());
    println!("  Agent:  {}", agent_path.display());
    Ok(())
}

/// Append snippet to a file if the marker is not already present.
fn append_if_missing(path: &Path, snippet: &str, marker: &str) -> anyhow::Result<()> {
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    if existing.contains(marker) {
        println!("  (agent file already contains graphify section, skipping)");
        return Ok(());
    }

    let mut content = existing;
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(snippet);
    std::fs::write(path, content)?;
    println!("✓ Appended graphify section to {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_append_if_missing_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        append_if_missing(&path, AGENT_SNIPPET, MARKER).unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains(MARKER));
        assert!(content.contains("Knowledge Graph"));
    }

    #[test]
    fn test_append_if_missing_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        append_if_missing(&path, AGENT_SNIPPET, MARKER).unwrap();
        let first = std::fs::read_to_string(&path).unwrap();

        // Second install should not duplicate.
        append_if_missing(&path, AGENT_SNIPPET, MARKER).unwrap();
        let second = std::fs::read_to_string(&path).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn test_append_preserves_existing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("AGENTS.md");
        std::fs::write(&path, "# Existing content\n").unwrap();

        append_if_missing(&path, AGENT_SNIPPET, MARKER).unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.starts_with("# Existing content"));
        assert!(content.contains(MARKER));
    }

    #[test]
    fn test_skill_template_not_empty() {
        assert!(!SKILL_TEMPLATE.is_empty());
        assert!(SKILL_TEMPLATE.contains("graphify-rs"));
    }
}
