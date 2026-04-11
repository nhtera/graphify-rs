//! TypeScript tsconfig.json path alias resolution.
//!
//! Parses `compilerOptions.paths` and `baseUrl` from tsconfig.json to resolve
//! aliased imports like `@/components/Button` → `src/components/Button`.

use std::collections::HashMap;
use std::path::Path;

/// Path alias map: alias prefix → list of directory replacements.
/// E.g., `"@/" → vec!["src/"]`, `"@components/" → vec!["src/components/"]`
pub type PathAliasMap = HashMap<String, Vec<String>>;

/// Load path aliases from tsconfig.json at the given project root.
/// Returns `None` if no tsconfig.json or no `paths` config found.
pub fn load_tsconfig_paths(root: &Path) -> Option<PathAliasMap> {
    let tsconfig_path = root.join("tsconfig.json");
    let content = std::fs::read_to_string(&tsconfig_path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&content).ok()?;

    let compiler_options = json.get("compilerOptions")?;
    let paths = compiler_options.get("paths")?.as_object()?;
    let base_url = compiler_options
        .get("baseUrl")
        .and_then(|v| v.as_str())
        .unwrap_or(".");

    let mut alias_map = PathAliasMap::new();

    for (pattern, targets) in paths {
        let targets = targets.as_array()?;
        // Strip trailing "/*" from pattern: "@/*" → "@/"
        let prefix = pattern.trim_end_matches('*');
        // Build resolved directories from each target
        let dirs: Vec<String> = targets
            .iter()
            .filter_map(|t| t.as_str())
            .map(|t| {
                let dir = t.trim_end_matches('*');
                if base_url == "." {
                    dir.to_string()
                } else {
                    format!("{base_url}/{dir}")
                }
            })
            .collect();

        if !dirs.is_empty() {
            alias_map.insert(prefix.to_string(), dirs);
        }
    }

    if alias_map.is_empty() {
        None
    } else {
        Some(alias_map)
    }
}

/// Resolve an import module path using the alias map.
/// Returns the resolved path if an alias matched, or `None` if no alias applies.
pub fn resolve_alias(module: &str, aliases: &PathAliasMap) -> Option<String> {
    // Sort by prefix length descending so longest (most specific) match wins.
    let mut sorted_prefixes: Vec<&String> = aliases.keys().collect();
    sorted_prefixes.sort_by(|a, b| b.len().cmp(&a.len()));

    for prefix in sorted_prefixes {
        if module.starts_with(prefix.as_str()) {
            let dirs = &aliases[prefix];
            if let Some(dir) = dirs.first() {
                let remainder = &module[prefix.len()..];
                return Some(format!("{dir}{remainder}"));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_load_tsconfig_basic() {
        let tmp = tempfile::TempDir::new().unwrap();
        let tsconfig = r#"{
            "compilerOptions": {
                "baseUrl": ".",
                "paths": {
                    "@/*": ["src/*"],
                    "@components/*": ["src/components/*"]
                }
            }
        }"#;
        let mut f = std::fs::File::create(tmp.path().join("tsconfig.json")).unwrap();
        f.write_all(tsconfig.as_bytes()).unwrap();

        let aliases = load_tsconfig_paths(tmp.path()).unwrap();
        assert_eq!(aliases.len(), 2);
        assert_eq!(aliases["@/"], vec!["src/"]);
        assert_eq!(aliases["@components/"], vec!["src/components/"]);
    }

    #[test]
    fn test_load_tsconfig_with_base_url() {
        let tmp = tempfile::TempDir::new().unwrap();
        let tsconfig = r#"{
            "compilerOptions": {
                "baseUrl": "app",
                "paths": { "~/*": ["lib/*"] }
            }
        }"#;
        std::fs::write(tmp.path().join("tsconfig.json"), tsconfig).unwrap();

        let aliases = load_tsconfig_paths(tmp.path()).unwrap();
        assert_eq!(aliases["~/"], vec!["app/lib/"]);
    }

    #[test]
    fn test_load_tsconfig_missing() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert!(load_tsconfig_paths(tmp.path()).is_none());
    }

    #[test]
    fn test_resolve_alias_match() {
        let mut aliases = PathAliasMap::new();
        aliases.insert("@/".to_string(), vec!["src/".to_string()]);

        assert_eq!(
            resolve_alias("@/utils/helper", &aliases),
            Some("src/utils/helper".to_string())
        );
    }

    #[test]
    fn test_resolve_alias_no_match() {
        let mut aliases = PathAliasMap::new();
        aliases.insert("@/".to_string(), vec!["src/".to_string()]);

        assert!(resolve_alias("./local/file", &aliases).is_none());
        assert!(resolve_alias("react", &aliases).is_none());
    }

    #[test]
    fn test_resolve_alias_longest_prefix_wins() {
        let mut aliases = PathAliasMap::new();
        aliases.insert("@/".to_string(), vec!["src/".to_string()]);
        aliases.insert(
            "@components/".to_string(),
            vec!["src/components/".to_string()],
        );

        // Should match @components/ (longer) not @/
        assert_eq!(
            resolve_alias("@components/Button", &aliases),
            Some("src/components/Button".to_string())
        );
        // Should match @/ (only match)
        assert_eq!(
            resolve_alias("@/utils/helper", &aliases),
            Some("src/utils/helper".to_string())
        );
    }
}
