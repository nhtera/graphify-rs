//! JS/TS module specifier resolution (`import … from '<spec>'` → repo file).
//!
//! Resolution order for a specifier imported by `importer` (repo-relative):
//! 1. relative (`./x`, `../x`): joined with the importer's directory;
//! 2. tsconfig/jsconfig `paths` aliases, from the nearest config (with `extends`);
//! 3. tsconfig `baseUrl`;
//! 4. workspace packages (`package.json` `name` inside the repo);
//! 5. anything not found by 2–4 (`react`, `fs`, `vscode`) is an external
//!    package. As in `tsc`, a configured `baseUrl` is tried for bare names
//!    too, so `import 'vscode'` resolves to `<baseUrl>/vscode.ts` only when
//!    that file exists.
//!
//! Each candidate path is tried as-is, with `.js`→`.ts`-style suffix mapping,
//! with every known extension appended, and as a directory `index.*`.

use crate::graph::Confidence;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Extensions tried when a specifier has none (in TypeScript's order).
const EXTENSIONS: &[&str] = &[
    ".ts", ".tsx", ".d.ts", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".d.mts", ".d.cts",
];

/// ESM-style imports of compiled names that point at TypeScript sources
/// (`./x.js` -> `./x.ts`).
const JS_TO_TS: &[(&str, &[&str])] = &[
    (".js", &[".ts", ".tsx", ".d.ts"]),
    (".jsx", &[".tsx"]),
    (".mjs", &[".mts", ".d.mts"]),
    (".cjs", &[".cts", ".d.cts"]),
];

/// Config files the resolver reads, in priority order within a directory.
const CONFIG_FILES: &[&str] = &["tsconfig.json", "jsconfig.json"];

/// Longest `extends` chain followed; guards against cycles.
const MAX_EXTENDS_DEPTH: usize = 8;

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
    /// tsconfig/jsconfig/package.json files in the directories that hold JS/TS
    /// files, or in their ancestors. Only those configs can affect resolution,
    /// and the discovered file set already honours the ignore rules.
    pub fn new(root: &Path, files: impl IntoIterator<Item = String>) -> Self {
        let mut resolver = Self {
            files: files.into_iter().map(|f| to_slash(&f)).collect(),
            ..Self::default()
        };
        resolver.load_configs(root);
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

    fn load_configs(&mut self, root: &Path) {
        let mut dirs: HashSet<&str> = HashSet::new();
        for f in self.files.iter().filter(|f| EXTENSIONS.iter().any(|e| f.ends_with(e))) {
            let mut dir = parent_dir(f);
            while dirs.insert(dir) && !dir.is_empty() {
                dir = parent_dir(dir);
            }
        }
        let mut dirs: Vec<String> = dirs.into_iter().map(str::to_string).collect();
        dirs.sort();
        for dir in dirs {
            if let Some(cfg) = CONFIG_FILES.iter().find_map(|name| {
                let rel = join(&dir, name);
                root.join(&rel).is_file().then(|| load_tsconfig(root, &rel, 0)).flatten()
            }) {
                self.configs.insert(dir.clone(), cfg);
            }
            let pkg_json = join(&dir, "package.json");
            if root.join(&pkg_json).is_file()
                && let Some((name, pkg)) = load_package(root, &pkg_json, &dir)
            {
                self.packages.entry(name).or_insert(pkg);
            }
        }
    }

    /// Resolve `spec` as imported from the repo-relative file `importer`.
    pub fn resolve(&self, importer: &str, spec: &str) -> JsResolution {
        let importer = to_slash(importer);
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
        // Package name is `@scope/name` or `name`; the rest is a subpath.
        let name_len = if spec.starts_with('@') {
            let scope_end = spec.find('/')?;
            spec[scope_end + 1..].find('/').map_or(spec.len(), |i| scope_end + 1 + i)
        } else {
            spec.find('/').unwrap_or(spec.len())
        };
        let (name, rest) = spec.split_at(name_len);
        let rest = rest.trim_start_matches('/');
        let pkg = self.packages.get(name)?;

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
        // One buffer for every probe: `<prefix><suffix>`.
        let mut buf = String::with_capacity(path.len() + 12);
        let mut probe = |prefix: &str, suffix: &str| {
            buf.clear();
            buf.push_str(prefix);
            buf.push_str(suffix);
            self.files.contains(buf.as_str()).then(|| buf.clone())
        };
        for (js, ts_variants) in JS_TO_TS {
            if let Some(stem) = path.strip_suffix(js)
                && let Some(hit) = ts_variants.iter().find_map(|ts| probe(stem, ts))
            {
                return Some(hit);
            }
        }
        if let Some(hit) = EXTENSIONS.iter().find_map(|ext| probe(path, ext)) {
            return Some(hit);
        }
        let index = format!("{path}/index");
        EXTENSIONS.iter().find_map(|ext| probe(&index, ext))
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
    matches.sort_by_key(|m| std::cmp::Reverse(m.0));
    matches.into_iter().find_map(|(_, targets, captured)| {
        targets
            .iter()
            .find_map(|t| try_file(&t.replacen('*', captured, 1)))
    })
}

/// Read a JSON(C) config file, tolerating a UTF-8 BOM. Failures are logged
/// and yield `None`.
fn read_json(root: &Path, rel: &str, jsonc: bool) -> Option<serde_json::Value> {
    let content = match std::fs::read_to_string(root.join(rel)) {
        Ok(c) => c,
        Err(e) => {
            tracing::debug!("skipping {rel}: {e}");
            return None;
        }
    };
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let parsed = if jsonc {
        serde_json::from_str(&strip_jsonc(content))
    } else {
        serde_json::from_str(content)
    };
    match parsed {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::warn!("skipping {rel}: not valid JSON ({e})");
            None
        }
    }
}

/// Load a tsconfig/jsconfig (repo-relative path) and the configs it
/// `extends` (relative paths only).
fn load_tsconfig(root: &Path, rel: &str, depth: usize) -> Option<TsConfig> {
    if depth > MAX_EXTENDS_DEPTH {
        return None;
    }
    let json = read_json(root, rel, true)?;
    let dir = parent_dir(rel);

    let mut cfg = TsConfig::default();
    if let Some(ext) = json.get("extends").and_then(|v| v.as_str())
        && (ext.starts_with("./") || ext.starts_with("../"))
    {
        let mut parent = join(dir, ext);
        if !parent.ends_with(".json") {
            parent.push_str(".json");
        }
        if let Some(base) = load_tsconfig(root, &parent, depth + 1) {
            cfg = base;
        }
    }

    let options = json.get("compilerOptions");
    if let Some(base) = options.and_then(|o| o.get("baseUrl")).and_then(|v| v.as_str()) {
        cfg.base_url = Some(join(dir, base));
    }
    if let Some(paths) = options.and_then(|o| o.get("paths")).and_then(|v| v.as_object()) {
        // `paths` targets resolve against baseUrl, or the config's own dir.
        let anchor = cfg.base_url.clone().unwrap_or_else(|| dir.to_string());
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
fn load_package(root: &Path, rel: &str, dir: &str) -> Option<(String, WorkspacePackage)> {
    let json = read_json(root, rel, false)?;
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
            // Copy whole UTF-8 characters; an escape copies the next one too.
            let mut chars = input[i..].chars();
            let ch = chars.next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
            if ch == '\\'
                && let Some(next) = chars.next()
            {
                out.push(next);
                i += next.len_utf8();
            } else if ch == '"' {
                in_string = false;
            }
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

/// `path` with `/` separators.
fn to_slash(path: &str) -> String {
    path.replace('\\', "/")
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

    #[test]
    fn test_strip_jsonc_keeps_non_ascii_strings() {
        let src = "{\"paths\": {\"@c/*\": [\"src/café/日本/*\"]}, // ü\n \"x\": \"\\\"é\"}";
        let v: serde_json::Value = serde_json::from_str(&strip_jsonc(src)).unwrap();
        assert_eq!(v["paths"]["@c/*"][0], "src/café/日本/*");
        assert_eq!(v["x"], "\"é");
    }

    #[test]
    fn test_tsconfig_with_bom_and_non_ascii_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("tsconfig.json"),
            "\u{feff}{ \"compilerOptions\": { \"paths\": { \"@c/*\": [\"src/café/*\"] } } }",
        )
        .unwrap();
        let r = JsModuleResolver::new(root, ["src/café/x.ts".to_string(), "main.ts".to_string()]);
        assert_eq!(r.resolve("main.ts", "@c/x"), file("src/café/x.ts", Confidence::Inferred));
    }

    #[test]
    fn test_configs_come_from_the_file_set_not_a_walk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // A config under a directory with no discovered JS/TS files (e.g. an
        // ignored folder) must not be loaded.
        std::fs::create_dir_all(root.join("ignored")).unwrap();
        std::fs::write(
            root.join("ignored/package.json"),
            r#"{"name": "ghost", "main": "index.ts"}"#,
        )
        .unwrap();
        std::fs::write(root.join("ignored/index.ts"), "").unwrap();
        let r = JsModuleResolver::new(root, ["main.ts".to_string()]);
        assert!(r.packages.is_empty());
    }

    /// TypeScript itself tries `baseUrl` for bare specifiers before
    /// node_modules, so a repo file that matches wins (as in tsc).
    #[test]
    fn test_base_url_applies_to_bare_names_like_tsc() {
        let r = JsModuleResolver::from_parts(
            &["src/vscode.ts"],
            vec![("", TsConfig { base_url: Some("src".into()), paths: vec![] })],
        );
        assert_eq!(r.resolve("src/a.ts", "vscode"), file("src/vscode.ts", Confidence::Inferred));
        assert_eq!(r.resolve("src/a.ts", "react"), JsResolution::External);
    }
}
