//! Hand-written expected-edges JSON reference.

use anyhow::Context;
use serde::Deserialize;
use std::path::Path;

use super::metrics::Reference;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    from: String,
    to: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ExpectedFile {
    #[serde(default)]
    calls: Vec<Pair>,
    #[serde(default)]
    imports: Vec<Pair>,
    #[serde(default)]
    extends: Option<Vec<Pair>>,
}

fn norm(s: &str) -> String {
    s.replace('\\', "/")
}

fn file_of(s: &str) -> String {
    norm(s.split_once("::").map(|(f, _)| f).unwrap_or(s))
}

pub fn parse(text: &str) -> anyhow::Result<Reference> {
    let f: ExpectedFile = serde_json::from_str(text).context("invalid expected-edges JSON")?;
    let extends_len = f.extends.as_ref().map_or(0, Vec::len);
    if f.calls.is_empty() && f.imports.is_empty() && extends_len == 0 {
        anyhow::bail!("expected-edges JSON has no calls, imports or extends edges");
    }
    let mut r = Reference::default();
    let mut add = |pairs: &[Pair], set: &mut std::collections::HashSet<(String, String)>| {
        for p in pairs {
            r.scope_files.insert(file_of(&p.from));
            r.scope_files.insert(file_of(&p.to));
            set.insert((norm(&p.from), norm(&p.to)));
        }
    };
    let mut calls = Default::default();
    let mut imports = Default::default();
    let mut extends = Default::default();
    add(&f.calls, &mut calls);
    add(&f.imports, &mut imports);
    if let Some(e) = &f.extends {
        add(e, &mut extends);
    }
    r.calls = calls;
    r.imports = imports;
    r.extends = extends;
    r.has_extends = f.extends.is_some();
    Ok(r)
}

pub fn load(path: &Path) -> anyhow::Result<Reference> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading {}", path.display()))?;
    parse(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_scopes() {
        let r = parse(
            r#"{"calls":[{"from":"src/a.py::main","to":"src/b.py::P.helper"}],
                "imports":[{"from":"src/a.py","to":"src/b.py"}],
                "extends":[]}"#,
        )
        .unwrap();
        assert_eq!(r.calls.len(), 1);
        assert_eq!(r.imports.len(), 1);
        assert!(r.has_extends);
        assert!(r.scope_files.contains("src/a.py") && r.scope_files.contains("src/b.py"));
    }

    #[test]
    fn rejects_bad_json() {
        assert!(parse("not json").is_err());
    }

    #[test]
    fn rejects_unknown_keys() {
        let err = parse(r#"{"call":[{"from":"a.py::f","to":"b.py::g"}]}"#).unwrap_err();
        assert!(format!("{err:#}").contains("unknown field"));
        assert!(parse(r#"{"calls":[{"from":"a.py::f","to":"b.py::g","kind":"x"}]}"#).is_err());
    }

    #[test]
    fn rejects_empty_reference() {
        assert!(parse("{}").is_err());
        assert!(parse(r#"{"calls":[],"imports":[]}"#).is_err());
    }
}
