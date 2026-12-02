//! Project a `KnowledgeGraph` into symbol-keyed edge lists used by eval.
//!
//! Symbol keys are `file::name` or `file::Parent.name`; file keys are the
//! relative path.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::graph::{Confidence, EdgeKind, KnowledgeGraph, Node, NodeKind};

#[derive(Debug, Clone)]
pub struct GraphCall {
    pub from: String,
    pub to: String,
    pub confidence: Confidence,
}

/// A code symbol node (non-file) with its eval key.
#[derive(Debug, Clone)]
pub struct Symbol {
    pub key: String,
    pub file: String,
    /// Bare name (no parent, no parens).
    pub name: String,
    /// 1-based line.
    pub line: Option<u32>,
}

#[derive(Debug, Default)]
pub struct GraphView {
    pub calls: Vec<GraphCall>,
    pub imports: Vec<(String, String)>,
    pub extends: Vec<(String, String)>,
    pub symbols: Vec<Symbol>,
}

/// Split `file::rest` into (file, rest).
pub fn split_key(key: &str) -> (&str, &str) {
    key.split_once("::").unwrap_or((key, ""))
}

/// Bare callee name of a symbol key (`a.py::P.m` -> `m`).
pub fn bare_name(key: &str) -> &str {
    let rest = split_key(key).1;
    rest.rsplit('.').next().unwrap_or(rest)
}

pub fn clean_label(label: &str) -> String {
    label
        .trim()
        .trim_start_matches('.')
        .trim_end_matches("()")
        .to_string()
}

fn parse_line(loc: &Option<String>) -> Option<u32> {
    let s = loc.as_deref()?;
    s.trim_start_matches('L').split(['-', ':']).next()?.parse().ok()
}

fn is_file_node(n: &Node) -> bool {
    n.source_file.as_deref() == Some(n.label.as_str())
}

impl GraphView {
    pub fn from_graph(g: &KnowledgeGraph) -> Self {
        let edges = g.edges();
        // child id -> parent label (contains edge from a non-file node)
        let mut parent: HashMap<&str, String> = HashMap::new();
        for (f, t, e) in &edges {
            if e.kind == EdgeKind::Contains
                && let Some(p) = g.get_node(f)
                && !is_file_node(p)
            {
                parent.insert(t, clean_label(&p.label));
            }
        }
        let mut keys: HashMap<&str, String> = HashMap::new();
        let mut symbols = Vec::new();
        for id in g.node_ids() {
            let Some(n) = g.get_node(id) else { continue };
            let Some(file) = n.source_file.as_deref() else { continue };
            if n.kind != NodeKind::Code {
                continue;
            }
            let file = file.replace('\\', "/");
            if is_file_node(n) {
                keys.insert(id, file);
                continue;
            }
            let name = clean_label(&n.label);
            let key = match parent.get(id) {
                Some(p) => format!("{file}::{p}.{name}"),
                None => format!("{file}::{name}"),
            };
            symbols.push(Symbol {
                key: key.clone(),
                file,
                name: name.rsplit('.').next().unwrap_or(&name).to_string(),
                line: parse_line(&n.source_location),
            });
            keys.insert(id, key);
        }

        let mut calls: BTreeMap<(String, String), Confidence> = BTreeMap::new();
        let mut imports = BTreeSet::new();
        let mut extends = BTreeSet::new();
        for (f, t, e) in &edges {
            let (Some(fk), Some(tk)) = (keys.get(f), keys.get(t)) else { continue };
            match e.kind {
                EdgeKind::Calls if fk != tk => {
                    // An EXTRACTED edge wins over a weaker duplicate.
                    let slot = calls
                        .entry((fk.clone(), tk.clone()))
                        .or_insert_with(|| e.confidence.clone());
                    if e.confidence == Confidence::Extracted {
                        *slot = Confidence::Extracted;
                    }
                }
                EdgeKind::ImportsFrom => {
                    let (a, b) = (split_key(fk).0.to_string(), split_key(tk).0.to_string());
                    if a != b {
                        imports.insert((a, b));
                    }
                }
                EdgeKind::Extends | EdgeKind::Implements => {
                    extends.insert((fk.clone(), tk.clone()));
                }
                _ => {}
            }
        }
        GraphView {
            calls: calls
                .into_iter()
                .map(|((from, to), confidence)| GraphCall { from, to, confidence })
                .collect(),
            imports: imports.into_iter().collect(),
            extends: extends.into_iter().collect(),
            symbols,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_helpers() {
        assert_eq!(split_key("a/b.py::P.m"), ("a/b.py", "P.m"));
        assert_eq!(bare_name("a/b.py::P.m"), "m");
        assert_eq!(clean_label(".run()"), "run");
    }
}
