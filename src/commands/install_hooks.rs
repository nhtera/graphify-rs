//! Platform-specific hook/config writers for install and uninstall.
//!
//! Each platform beyond skill dir + agent file may need additional config:
//! - Claude: `.claude/settings.json` with PreToolUse hook
//! - Codex: `.codex/hooks.json` with PreToolUse hook
//! - OpenCode: `.opencode/plugins/graphify.js` + `opencode.json` plugin registration
//! - Gemini: `.gemini/settings.json` with BeforeTool hook

use crate::commands::install_templates;
use std::path::Path;

/// Run platform-specific post-install hooks (called after generic skill+agent install).
pub fn post_install(platform_key: &str) -> anyhow::Result<()> {
    match platform_key {
        "claude" => install_claude_hook(),
        "codex" => install_codex_hook(),
        "opencode" => install_opencode_plugin(),
        "gemini" => install_gemini_hook(),
        _ => Ok(()),
    }
}

/// Remove platform-specific hooks/configs (called during uninstall).
pub fn post_uninstall(platform_key: &str) -> anyhow::Result<()> {
    match platform_key {
        "claude" => remove_json_hook(Path::new(".claude/settings.json"), &["hooks", "PreToolUse"]),
        "codex" => remove_json_hook(Path::new(".codex/hooks.json"), &["hooks", "PreToolUse"]),
        "opencode" => uninstall_opencode_plugin(),
        "gemini" => remove_json_hook(Path::new(".gemini/settings.json"), &["hooks", "BeforeTool"]),
        "cursor" => uninstall_cursor(),
        _ => Ok(()),
    }
}

// ── Claude ────────────────────────────────────────────────────────────────

/// Merge PreToolUse hook into `.claude/settings.json`.
fn install_claude_hook() -> anyhow::Result<()> {
    let hook_entry = serde_json::json!({
        "matcher": install_templates::CLAUDE_HOOK_MATCHER,
        "hooks": [{
            "type": "command",
            "command": install_templates::CLAUDE_HOOK_COMMAND,
        }]
    });
    merge_hook_array(
        Path::new(".claude/settings.json"),
        &["hooks", "PreToolUse"],
        hook_entry,
        "graphify",
    )?;
    println!("  Hook:   .claude/settings.json (PreToolUse)");
    Ok(())
}

// ── Codex ─────────────────────────────────────────────────────────────────

/// Merge PreToolUse hook into `.codex/hooks.json`.
fn install_codex_hook() -> anyhow::Result<()> {
    let hook_entry = serde_json::json!({
        "matcher": "Bash",
        "hooks": [{
            "type": "command",
            "command": install_templates::CODEX_HOOK_COMMAND,
        }]
    });
    merge_hook_array(
        Path::new(".codex/hooks.json"),
        &["hooks", "PreToolUse"],
        hook_entry,
        "graphify",
    )?;
    println!("  Hook:   .codex/hooks.json (PreToolUse)");
    Ok(())
}

// ── Gemini ────────────────────────────────────────────────────────────────

/// Merge BeforeTool hook into `.gemini/settings.json`.
fn install_gemini_hook() -> anyhow::Result<()> {
    let hook_entry = serde_json::json!({
        "matcher": "read_file|list_directory",
        "hooks": [{
            "type": "command",
            "command": install_templates::GEMINI_HOOK_COMMAND,
        }]
    });
    merge_hook_array(
        Path::new(".gemini/settings.json"),
        &["hooks", "BeforeTool"],
        hook_entry,
        "graphify",
    )?;
    println!("  Hook:   .gemini/settings.json (BeforeTool)");
    Ok(())
}

// ── OpenCode ──────────────────────────────────────────────────────────────

/// Write `.opencode/plugins/graphify.js` and register in `opencode.json`.
fn install_opencode_plugin() -> anyhow::Result<()> {
    // 1. Write plugin JS
    let plugin_dir = Path::new(".opencode/plugins");
    std::fs::create_dir_all(plugin_dir)?;
    let plugin_path = plugin_dir.join("graphify.js");
    std::fs::write(&plugin_path, install_templates::OPENCODE_PLUGIN_JS)?;
    println!("  Plugin: .opencode/plugins/graphify.js");

    // 2. Register in opencode.json
    let config_path = Path::new("opencode.json");
    let mut config: serde_json::Value = if config_path.exists() {
        let text = std::fs::read_to_string(config_path)?;
        serde_json::from_str(&text).unwrap_or(serde_json::json!({}))
    } else {
        serde_json::json!({})
    };

    let entry = ".opencode/plugins/graphify.js";
    let plugins = config
        .as_object_mut()
        .unwrap()
        .entry("plugin")
        .or_insert_with(|| serde_json::json!([]))
        .as_array_mut()
        .ok_or_else(|| anyhow::anyhow!("opencode.json 'plugin' is not an array"))?;

    if !plugins.iter().any(|v| v.as_str() == Some(entry)) {
        plugins.push(serde_json::json!(entry));
        std::fs::write(config_path, serde_json::to_string_pretty(&config)?)?;
        println!("  Config: opencode.json (plugin registered)");
    } else {
        println!("  Config: opencode.json (plugin already registered)");
    }
    Ok(())
}

/// Remove OpenCode plugin file and deregister from opencode.json.
fn uninstall_opencode_plugin() -> anyhow::Result<()> {
    // Remove plugin file
    let plugin_path = Path::new(".opencode/plugins/graphify.js");
    if plugin_path.exists() {
        std::fs::remove_file(plugin_path)?;
        println!("  Removed .opencode/plugins/graphify.js");
    }

    // Deregister from opencode.json
    let config_path = Path::new("opencode.json");
    if config_path.exists() {
        let text = std::fs::read_to_string(config_path)?;
        if let Ok(mut config) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(plugins) = config.get_mut("plugin").and_then(|v| v.as_array_mut()) {
                let entry = ".opencode/plugins/graphify.js";
                plugins.retain(|v| v.as_str() != Some(entry));
                std::fs::write(config_path, serde_json::to_string_pretty(&config)?)?;
                println!("  Deregistered from opencode.json");
            }
        }
    }
    Ok(())
}

// ── Cursor ────────────────────────────────────────────────────────────────

/// Remove .cursor/rules/graphify.mdc.
fn uninstall_cursor() -> anyhow::Result<()> {
    let rule_path = Path::new(".cursor/rules/graphify.mdc");
    if rule_path.exists() {
        std::fs::remove_file(rule_path)?;
        println!("  Removed .cursor/rules/graphify.mdc");
    }
    Ok(())
}

// ── Shared JSON merge utility ─────────────────────────────────────────────

/// Merge a hook entry into a JSON array at the given key path.
///
/// Creates the file and intermediate keys if they don't exist.
/// Idempotent: skips if any existing entry contains `dedup_marker` when serialized.
fn merge_hook_array(
    path: &Path,
    key_path: &[&str],
    entry: serde_json::Value,
    dedup_marker: &str,
) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut root: serde_json::Value = if path.exists() {
        let text = std::fs::read_to_string(path)?;
        serde_json::from_str(&text)
            .map_err(|e| anyhow::anyhow!("Cannot parse {}: {}", path.display(), e))?
    } else {
        serde_json::json!({})
    };

    // Navigate to the target array, creating intermediate objects.
    let mut current = &mut root;
    for &key in key_path {
        current = current
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!("{} is not a JSON object", path.display()))?
            .entry(key)
            .or_insert_with(|| {
                // Last key in path should be an array; others are objects.
                if key == key_path[key_path.len() - 1] {
                    serde_json::json!([])
                } else {
                    serde_json::json!({})
                }
            });
    }

    let arr = current
        .as_array_mut()
        .ok_or_else(|| anyhow::anyhow!("Expected array at {:?} in {}", key_path, path.display()))?;

    // Idempotency: skip if any existing entry contains the marker.
    if arr.iter().any(|v| v.to_string().contains(dedup_marker)) {
        return Ok(());
    }

    arr.push(entry);
    std::fs::write(path, serde_json::to_string_pretty(&root)?)?;
    Ok(())
}

/// Remove all graphify entries from a JSON hook array.
fn remove_json_hook(path: &Path, key_path: &[&str]) -> anyhow::Result<()> {
    if !path.exists() {
        return Ok(());
    }

    let text = std::fs::read_to_string(path)?;
    let mut root: serde_json::Value = serde_json::from_str(&text)?;

    let mut current = &mut root;
    for &key in key_path {
        match current.get_mut(key) {
            Some(v) => current = v,
            None => return Ok(()),
        }
    }

    if let Some(arr) = current.as_array_mut() {
        arr.retain(|v| !v.to_string().contains("graphify"));
        std::fs::write(path, serde_json::to_string_pretty(&root)?)?;
        println!("  Removed graphify hook from {}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_merge_hook_array_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let entry = serde_json::json!({"matcher": "test", "hooks": [{"command": "graphify check"}]});

        merge_hook_array(&path, &["hooks", "PreToolUse"], entry, "graphify").unwrap();

        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let arr = content["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert!(arr[0].to_string().contains("graphify"));
    }

    #[test]
    fn test_merge_hook_array_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let entry = serde_json::json!({"matcher": "test", "hooks": [{"command": "graphify check"}]});

        merge_hook_array(&path, &["hooks", "PreToolUse"], entry.clone(), "graphify").unwrap();
        merge_hook_array(&path, &["hooks", "PreToolUse"], entry, "graphify").unwrap();

        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let arr = content["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(arr.len(), 1); // Not duplicated
    }

    #[test]
    fn test_merge_preserves_existing_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{"existing_key": "value"}"#).unwrap();

        let entry = serde_json::json!({"matcher": "test"});
        merge_hook_array(&path, &["hooks", "PreToolUse"], entry, "graphify").unwrap();

        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(content["existing_key"], "value");
        assert!(content["hooks"]["PreToolUse"].as_array().unwrap().len() == 1);
    }

    #[test]
    fn test_remove_json_hook() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let entry = serde_json::json!({"matcher": "test", "hooks": [{"command": "graphify check"}]});
        merge_hook_array(&path, &["hooks", "PreToolUse"], entry, "graphify").unwrap();

        remove_json_hook(&path, &["hooks", "PreToolUse"]).unwrap();

        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(content["hooks"]["PreToolUse"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_remove_json_hook_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nonexistent.json");
        // Should not error
        remove_json_hook(&path, &["hooks", "PreToolUse"]).unwrap();
    }
}
