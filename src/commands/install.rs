//! Platform install — install graphify as a skill for AI coding platforms.
//!
//! Writes SKILL.md to the platform's skill directory and appends a snippet
//! to the project's agent file (CLAUDE.md or AGENTS.md). Idempotent via
//! HTML comment markers.

use crate::commands::install_templates::{
    AGENT_SNIPPET, CURSOR_RULE_TEMPLATE, MARKER, SKILL_TEMPLATE,
};
use std::path::{Path, PathBuf};

/// Arguments for the `install` subcommand.
#[derive(clap::Args, Debug)]
pub struct InstallArgs {
    /// Target platform
    #[command(subcommand)]
    pub platform: InstallPlatform,
}

#[derive(clap::Subcommand, Debug, Clone)]
pub enum InstallPlatform {
    /// Install for Claude Code (Anthropic)
    Claude,
    /// Install for Codex CLI (OpenAI)
    Codex,
    /// Install for OpenCode
    Opencode,
    /// Install for Claw
    Claw,
    /// Install for Droid (Factory)
    Droid,
    /// Install for Windows (AppData)
    Windows,
    /// Install for Cursor
    Cursor,
    /// Install for Gemini CLI
    Gemini,
    /// Install for Trae
    Trae,
    /// Install for Trae CN
    TraeCn,
    /// Install for Aider
    Aider,
    /// Install for GitHub Copilot CLI
    Copilot,
}

impl InstallPlatform {
    /// Map enum variant to the platform key string used in PLATFORMS lookup.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Opencode => "opencode",
            Self::Claw => "claw",
            Self::Droid => "droid",
            Self::Windows => "windows",
            Self::Cursor => "cursor",
            Self::Gemini => "gemini",
            Self::Trae => "trae",
            Self::TraeCn => "trae-cn",
            Self::Aider => "aider",
            Self::Copilot => "copilot",
        }
    }
}

pub(crate) struct PlatformConfig {
    /// Relative path from home dir to skill directory.
    pub skill_dir: &'static str,
    /// Agent file name in project root.
    pub agent_file: &'static str,
    /// Display name for messages.
    pub name: &'static str,
}

pub(crate) const PLATFORMS: &[(&str, PlatformConfig)] = &[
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
        skill_dir: ".factory/skills/graphify",
        agent_file: "AGENTS.md",
        name: "Factory Droid",
    }),
    ("windows", PlatformConfig {
        skill_dir: ".config/graphify/skills",
        agent_file: "CLAUDE.md",
        name: "Windows",
    }),
    ("cursor", PlatformConfig {
        skill_dir: ".cursor/rules",
        agent_file: "",
        name: "Cursor",
    }),
    ("gemini", PlatformConfig {
        skill_dir: ".gemini/skills/graphify",
        agent_file: "GEMINI.md",
        name: "Gemini CLI",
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
    ("aider", PlatformConfig {
        skill_dir: ".aider/graphify",
        agent_file: "AGENTS.md",
        name: "Aider",
    }),
    ("copilot", PlatformConfig {
        skill_dir: ".copilot/skills/graphify",
        agent_file: "",
        name: "GitHub Copilot CLI",
    }),
];

pub async fn run(args: InstallArgs) -> anyhow::Result<()> {
    let key = args.platform.key();

    // Cursor is special — writes .cursor/rules/graphify.mdc, no skill dir or AGENTS.md.
    if key == "cursor" {
        return install_cursor();
    }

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
    if !config.agent_file.is_empty() {
        let agent_path = PathBuf::from(config.agent_file);
        append_if_missing(&agent_path, AGENT_SNIPPET, MARKER)?;
        println!("  Agent:  {}", agent_path.display());
    }

    // 4. Platform-specific hooks/configs
    crate::commands::install_hooks::post_install(key)?;

    println!("✓ Installed graphify for {} (v{})", config.name, env!("CARGO_PKG_VERSION"));
    println!("  Skill:  {}", skill_path.display());
    Ok(())
}

/// Install Cursor rule: writes .cursor/rules/graphify.mdc with alwaysApply frontmatter.
fn install_cursor() -> anyhow::Result<()> {
    let rules_dir = PathBuf::from(".cursor/rules");
    std::fs::create_dir_all(&rules_dir)?;
    let rule_path = rules_dir.join("graphify.mdc");
    std::fs::write(&rule_path, CURSOR_RULE_TEMPLATE)?;
    println!("✓ Installed graphify for Cursor");
    println!("  Rule:   {}", rule_path.display());
    Ok(())
}

/// Check installed skill versions against the current binary version.
/// Warns to stderr if any installed skill is from a different version.
pub fn check_skill_versions() {
    let home = match dirs::home_dir() {
        Some(h) => h,
        None => return,
    };
    let current = env!("CARGO_PKG_VERSION");
    for &(key, ref config) in PLATFORMS {
        // Skip platforms without home-dir skills.
        if key == "cursor" || key == "windows" {
            continue;
        }
        let version_file = home.join(config.skill_dir).join(".graphify_version");
        if let Ok(installed) = std::fs::read_to_string(&version_file) {
            let installed = installed.trim();
            if !installed.is_empty() && installed != current {
                eprintln!(
                    "warning: skill for {} is from graphify-rs {}, binary is {}. \
                     Run 'graphify-rs install {}' to update.",
                    config.name, installed, current, key
                );
            }
        }
    }
}

/// Append snippet to a file if the marker is not already present.
pub(crate) fn append_if_missing(path: &Path, snippet: &str, marker: &str) -> anyhow::Result<()> {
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
