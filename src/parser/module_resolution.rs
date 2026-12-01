//! JS/TS module specifier resolution (`import … from '<spec>'` → repo file).
//!
//! Resolution order for a specifier imported by `importer` (repo-relative):
//! 1. relative (`./x`, `../x`): joined with the importer's directory;
//! 2. tsconfig/jsconfig `paths` aliases, from the nearest config (with `extends`);
//! 3. tsconfig `baseUrl`;
//! 4. workspace packages (`package.json` `name` inside the repo);
//! 5. anything else (`react`, `fs`, `vscode`) is an external package and is
//!    never matched to a repo file.
//!
//! Each candidate path is tried as-is, with `.js`→`.ts`-style suffix mapping,
//! with every known extension appended, and as a directory `index.*`.

use crate::graph::Confidence;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Extensions tried when a specifier has none (in TypeScript's order).
const EXTENSIONS: &[&str] = &[
    ".ts", ".tsx", ".d.ts", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts",
];

/// Outcome of resolving one specifier.
#[derive(Debug, Clone, PartialEq)]
pub enum JsResolution {
    /// Resolved to a repo file (relative path, `/`-separated).
    File { path: String, confidence: Confidence },
    /// Bare package not found in the repo (`react`, `fs`, `vscode`, …).
    External,
    /// Relative/alias path that doesn't exist in the repo.
    Unresolved,
}

/// One tsconfig/jsconfig, flattened through `extends`.
#[derive(Debug, Default, Clone)]
struct TsConfig {
    /// `baseUrl`, resolved to a repo-relative directory.
    base_url: Option<String>,
    /// `paths` entries: (pattern, targets), targets repo-relative.
    paths: Vec<(String, Vec<String>)>,
}

/// A workspace package declared by a `package.json` inside the repo.
#[derive(Debug, Clone)]
struct WorkspacePackage {
    dir: String,
    /// Entry candidates from `types`/`module`/`main`/`source`, repo-relative.
    entries: Vec<String>,
}

/// Resolves JS/TS module specifiers against the repo's file set.
#[derive(Debug, Default)]
pub struct JsModuleResolver {
    files: HashSet<String>,
    /// Directory (repo-relative, "" = root) → config, for dirs that have one.
    configs: HashMap<String, TsConfig>,
    packages: HashMap<String, WorkspacePackage>,
}

impl JsModuleResolver {
    /// Build a resolver from the repo's files (repo-relative paths) and the
    /// tsconfig/jsconfig/package.json files found under `root`.
    pub fn new(root: &Path, files: impl IntoIterator<Item = String>) -> Self {
        let mut resolver = Self {
            files: files.into_iter().map(|f| f.replace('\\', "/")).collect(),
            ..Self::default()
        };
        resolver.scan_configs(root);
        resolver
    }

    /// Build a resolver from in-memory parts (tests).
    #[cfg(test)]
    fn from_parts(files: &[&str], configs: Vec<(&str, TsConfig)>) -> Self {
        Self {
            files: files.iter().map(|s| s.to_string()).collect(),
            configs: configs.into_iter().map(|(d, c)| (d.to_string(), c)).collect(),
            packages: HashMap::new(),
        }
    }

    fn scan_configs(&mut self, root: &Path) {
        let walker = walkdir::WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !crate::commands::build_discovery::should_skip_dir(e));
        for entry in walker.flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            let Ok(rel) = entry.path().strip_prefix(root) else {
                continue;
            };
            let dir = rel
                .parent()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            match name.as_ref() {
                "tsconfig.json" | "jsconfig.json" => {
                    // tsconfig.json wins over jsconfig.json in the same dir.
                    if name == "jsconfig.json" && self.configs.contains_key(&dir) {
                        continue;
                    }
                    if let Some(cfg) = load_tsconfig(root, rel, 0) {
                        self.configs.insert(dir, cfg);
                    }
                }
                "package.json" => {
                    if let Some((pkg_name, pkg)) = load_package(root, rel, &dir) {
                        self.packages.entry(pkg_name).or_insert(pkg);
                    }
                }
                _ => {}
            }
        }
    }

    /// Resolve `spec` as imported from the repo-relative file `importer`.
    pub fn resolve(&self, importer: &str, spec: &str) -> JsResolution {
        let importer = importer.replace('\\', "/");
        let importer_dir = parent_dir(&importer);

        // 1. Relative specifiers.
        if spec == "." || spec == ".." || spec.starts_with("./") || spec.starts_with("../") {
            return match self.try_file(&join(importer_dir, spec)) {
                Some(path) => JsResolution::File { path, confidence: Confidence::Extracted },
                None => JsResolution::Unresolved,
            };
        }
        if spec.starts_with('/') || spec.contains(':') {
            // Absolute paths, URLs and `node:`-style schemes are not repo files.
            return JsResolution::External;
        }

        let inferred = |path| JsResolution::File { path, confidence: Confidence::Inferred };

        // 2 + 3. tsconfig paths and baseUrl from the nearest config.
        if let Some(cfg) = self.nearest_config(importer_dir) {
            if let Some(path) = resolve_paths_alias(cfg, spec, |p| self.try_file(p)) {
                return inferred(path);
            }
            if let Some(base) = &cfg.base_url
                && let Some(path) = self.try_file(&join(base, spec))
            {
                return inferred(path);
            }
        }

        // 4. Workspace packages: `name` or `name/sub/path`.
        if let Some(path) = self.resolve_workspace(spec) {
            return inferred(path);
        }

        JsResolution::External
    }

    fn nearest_config(&self, mut dir: &str) -> Option<&TsConfig> {
        loop {
            if let Some(cfg) = self.configs.get(dir) {
                return Some(cfg);
            }
            if dir.is_empty() {
                return None;
            }
            dir = parent_dir(dir);
        }
    }

    fn resolve_workspace(&self, spec: &str) -> Option<String> {
        // Package name is `@scope/name` or `name`.
        let mut parts = spec.splitn(3, '/');
        let first = parts.next()?;
        let (name, rest) = if first.starts_with('@') {
            let second = parts.next()?;
            (format!("{first}/{second}"), parts.next().unwrap_or(""))
        } else {
            let rest = spec.strip_prefix(first).unwrap_or("").trim_start_matches('/');
            (first.to_string(), rest)
        };
        let pkg = self.packages.get(&name)?;

        if rest.is_empty() {
            let defaults = [join(&pkg.dir, "src/index"), join(&pkg.dir, "index")];
            return pkg.entries.iter().chain(defaults.iter()).find_map(|e| self.try_file(e));
        }
        self.try_file(&join(&pkg.dir, rest))
            .or_else(|| self.try_file(&join(&pkg.dir, &format!("src/{rest}"))))
    }

    /// Find the repo file a module path refers to, trying TypeScript's
    /// extension substitutions, appended extensions and `index.*`.
    fn try_file(&self, path: &str) -> Option<String> {
        let path = path.trim_end_matches('/');
        if path.is_empty() {
            return None;
        }
        if self.files.contains(path) {
            return Some(path.to_string());
        }
        // ESM-style `.js` imports that point at TypeScript sources.
        for (js, ts_variants) in [
            (".js", &[".ts", ".tsx", ".d.ts"][..]),
            (".jsx", &[".tsx"][..]),
            (".mjs", &[".mts", ".d.mts"][..]),
            (".cjs", &[".cts", ".d.cts"][..]),
        ] {
            if let Some(stem) = path.strip_suffix(js) {
                for ts in ts_variants {
                    let candidate = format!("{stem}{ts}");
                    if self.files.contains(&candidate) {
                        return Some(candidate);
                    }
                }
            }
        }
        for ext in EXTENSIONS {
            let candidate = format!("{path}{ext}");
            if self.files.contains(&candidate) {
                return Some(candidate);
            }
        }
        for ext in EXTENSIONS {
            let candidate = format!("{path}/index{ext}");
            if self.files.contains(&candidate) {
                return Some(candidate);
            }
        }
        None
    }
}

/// Match `spec` against tsconfig `paths` (longest literal prefix first).
fn resolve_paths_alias(
    cfg: &TsConfig,
    spec: &str,
    try_file: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let mut matches: Vec<(usize, &Vec<String>, &str)> = Vec::new();
    for (pattern, targets) in &cfg.paths {
        match pattern.split_once('*') {
            Some((prefix, suffix)) => {
                if spec.len() >= prefix.len() + suffix.len()
                    && spec.starts_with(prefix)
                    && spec.ends_with(suffix)
                {
                    let captured = &spec[prefix.len()..spec.len() - suffix.len()];
                    matches.push((prefix.len(), targets, captured));
                }
            }
            None if pattern == spec => matches.push((usize::MAX, targets, "")),
            None => {}
        }
    }
    matches.sort_by(|a, b| b.0.cmp(&a.0));
    matches.into_iter().find_map(|(_, targets, captured)| {
        targets
            .iter()
            .find_map(|t| try_file(&t.replacen('*', captured, 1)))
    })
}

/// Load a tsconfig/jsconfig and the configs it `extends` (relative paths only).
fn load_tsconfig(root: &Path, rel: &Path, depth: usize) -> Option<TsConfig> {
    if depth > 8 {
        return None;
    }
    let content = std::fs::read_to_string(root.join(rel)).ok()?;
    let json: serde_json::Value = serde_json::from_str(&strip_jsonc(&content)).ok()?;
    let dir = rel
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();

    let mut cfg = TsConfig::default();
    if let Some(ext) = json.get("extends").and_then(|v| v.as_str())
        && (ext.starts_with("./") || ext.starts_with("../"))
    {
        let mut parent = join(&dir, ext);
        if !parent.ends_with(".json") {
            parent.push_str(".json");
        }
        if let Some(base) = load_tsconfig(root, Path::new(&parent), depth + 1) {
            cfg = base;
        }
    }

    let options = json.get("compilerOptions");
    let base_url = options
        .and_then(|o| o.get("baseUrl"))
        .and_then(|v| v.as_str())
        .map(|b| join(&dir, b));
    if base_url.is_some() {
        cfg.base_url = base_url;
    }
    if let Some(paths) = options.and_then(|o| o.get("paths")).and_then(|v| v.as_object()) {
        // `paths` targets resolve against baseUrl, or the config's own dir.
        let anchor = cfg.base_url.clone().unwrap_or_else(|| dir.clone());
        cfg.paths = paths
            .iter()
            .map(|(pattern, targets)| {
                let targets = targets
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|t| t.as_str())
                            .map(|t| join(&anchor, t))
                            .collect()
                    })
                    .unwrap_or_default();
                (pattern.clone(), targets)
            })
            .collect();
    }
    Some(cfg)
}

/// Read a workspace `package.json` (name + entry fields).
fn load_package(root: &Path, rel: &Path, dir: &str) -> Option<(String, WorkspacePackage)> {
    let content = std::fs::read_to_string(root.join(rel)).ok()?;
    let json: serde_json::Value = serde_json::from_str(&content).ok()?;
    let name = json.get("name")?.as_str()?.to_string();
    let entries = ["types", "typings", "module", "main", "source"]
        .iter()
        .filter_map(|k| json.get(*k).and_then(|v| v.as_str()))
        .map(|e| join(dir, e))
        .collect();
    Some((name, WorkspacePackage { dir: dir.to_string(), entries }))
}

/// Remove `//` and `/* */` comments and trailing commas (tsconfig is JSONC).
fn strip_jsonc(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            out.push(c as char);
            if c == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            if c == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match (c, bytes.get(i + 1)) {
            (b'"', _) => {
                in_string = true;
                out.push('"');
                i += 1;
            }
            (b'/', Some(b'/')) => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            (b'/', Some(b'*')) => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i += 2;
            }
            (b',', _) => {
                // Drop a comma followed only by whitespace and a closing bracket.
                if !matches!(next_significant(&input[i + 1..]), Some('}') | Some(']')) {
                    out.push(',');
                }
                i += 1;
            }
            _ => {
                // Copy the full UTF-8 character.
                let ch = input[i..].chars().next().unwrap_or(' ');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

/// First character that is not whitespace or inside a comment.
fn next_significant(mut rest: &str) -> Option<char> {
    loop {
        rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix("//") {
            rest = r.split_once('\n').map_or("", |(_, after)| after);
        } else if let Some(r) = rest.strip_prefix("/*") {
            rest = r.split_once("*/").map_or("", |(_, after)| after);
        } else {
            return rest.chars().next();
        }
    }
}

/// Parent directory of a `/`-separated path ("" for top-level files).
fn parent_dir(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

/// Join and normalize `/`-separated paths, resolving `.` and `..`.
fn join(base: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in base.split('/').chain(rel.split('/')) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, confidence: Confidence) -> JsResolution {
        JsResolution::File { path: path.to_string(), confidence }
    }

    fn resolver() -> JsModuleResolver {
        JsModuleResolver::from_parts(
            &[
                "src/app/main.ts",
                "src/app/a.ts",
                "src/b/c.ts",
                "src/dir/index.ts",
                "src/x.tsx",
                "src/y.js",
                "src/z.cjs",
                "src/types.d.ts",
                "src/components/Button.tsx",
                "src/vscode.tsx",
                "src/fs.ts",
            ],
            vec![(
                "",
                TsConfig {
                    base_url: None,
                    paths: vec![("@/*".into(), vec!["src/*".into()])],
                },
            )],
        )
    }

    #[test]
    fn test_relative_resolution() {
        let r = resolver();
        let main = "src/app/main.ts";
        assert_eq!(r.resolve(main, "./a"), file("src/app/a.ts", Confidence::Extracted));
        assert_eq!(r.resolve(main, "../b/c.js"), file("src/b/c.ts", Confidence::Extracted));
        assert_eq!(r.resolve(main, "../dir"), file("src/dir/index.ts", Confidence::Extracted));
        assert_eq!(r.resolve(main, "../x"), file("src/x.tsx", Confidence::Extracted));
        assert_eq!(r.resolve(main, "../y.js"), file("src/y.js", Confidence::Extracted));
        assert_eq!(r.resolve(main, "../z"), file("src/z.cjs", Confidence::Extracted));
        assert_eq!(r.resolve(main, "../types"), file("src/types.d.ts", Confidence::Extracted));
        assert_eq!(r.resolve(main, "./missing"), JsResolution::Unresolved);
    }

    #[test]
    fn test_alias_resolution_is_inferred() {
        let r = resolver();
        assert_eq!(
            r.resolve("src/app/main.ts", "@/components/Button"),
            file("src/components/Button.tsx", Confidence::Inferred)
        );
    }

    #[test]
    fn test_bare_packages_never_match_repo_files() {
        let r = resolver();
        for pkg in ["react", "fs", "vscode", "electron", "node:fs", "@types/node"] {
            assert_eq!(r.resolve("src/app/main.ts", pkg), JsResolution::External, "{pkg}");
        }
    }

    #[test]
    fn test_base_url_resolution() {
        let r = JsModuleResolver::from_parts(
            &["web/src/util/strings.ts"],
            vec![(
                "web",
                TsConfig { base_url: Some("web/src".into()), paths: vec![] },
            )],
        );
        assert_eq!(
            r.resolve("web/src/app.ts", "util/strings"),
            file("web/src/util/strings.ts", Confidence::Inferred)
        );
        // Files outside the config's tree don't see its baseUrl.
        assert_eq!(r.resolve("other/app.ts", "util/strings"), JsResolution::External);
    }

    #[test]
    fn test_workspace_package_resolution() {
        let mut r = JsModuleResolver::from_parts(
            &["packages/core/src/index.ts", "packages/core/src/util.ts"],
            vec![],
        );
        r.packages.insert(
            "@acme/core".into(),
            WorkspacePackage { dir: "packages/core".into(), entries: vec![] },
        );
        assert_eq!(
            r.resolve("apps/web/main.ts", "@acme/core"),
            file("packages/core/src/index.ts", Confidence::Inferred)
        );
        assert_eq!(
            r.resolve("apps/web/main.ts", "@acme/core/util"),
            file("packages/core/src/util.ts", Confidence::Inferred)
        );
    }

    #[test]
    fn test_tsconfig_loading_with_jsonc_and_extends() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("tsconfig.base.json"),
            r#"{
                // comment
                "compilerOptions": {
                    "baseUrl": ".",
                    "paths": { "~lib/*": ["lib/*"], }, /* trailing comma */
                },
            }"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::write(
            root.join("app/tsconfig.json"),
            r#"{ "extends": "../tsconfig.base.json" }"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("lib")).unwrap();
        std::fs::write(root.join("lib/math.ts"), "").unwrap();
        std::fs::write(root.join("app/main.ts"), "").unwrap();

        let r = JsModuleResolver::new(root, ["lib/math.ts".to_string(), "app/main.ts".to_string()]);
        assert_eq!(
            r.resolve("app/main.ts", "~lib/math"),
            file("lib/math.ts", Confidence::Inferred)
        );
    }

    #[test]
    fn test_join_and_strip_jsonc() {
        assert_eq!(join("a/b", "../c/./d"), "a/c/d");
        assert_eq!(join("", "./x"), "x");
        assert_eq!(
            strip_jsonc(r#"{"a": "http://x", /* c */ "b": [1,2,],}"#),
            r#"{"a": "http://x",  "b": [1,2]}"#
        );
    }
}
