//! Node resolution — maps a user-supplied name to graph nodes, reporting
//! ambiguity instead of silently picking the first match.
//!
//! Accepted forms:
//! - exact node ID
//! - `label` (case-insensitive), or `Type.method` (parent-qualified label)
//! - `path/to/file.go::name` / `path/to/file.go::Type.method`
//! - `path/to/file.go:876` (node at that line, else nearest symbol before it)

use crate::graph::{EdgeKind, KnowledgeGraph};
use petgraph::Direction;
use petgraph::stable_graph::NodeIndex;
use petgraph::visit::EdgeRef;
use serde::Serialize;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

/// Outcome of resolving a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Unique(NodeIndex),
    Ambiguous(Vec<NodeIndex>),
    NotFound,
}

/// Pre-built lowercase name index (label, qualified name and ID) → nodes.
pub struct NodeLookup {
    by_name: HashMap<String, Vec<NodeIndex>>,
}

impl NodeLookup {
    pub fn new(graph: &KnowledgeGraph) -> Self {
        let mut by_name: HashMap<String, Vec<NodeIndex>> = HashMap::new();
        for idx in graph.node_indices() {
            let Some(node) = graph.inner().node_weight(idx) else {
                continue;
            };
            let mut keys = vec![
                node.label.to_lowercase(),
                node.id.to_lowercase(),
                qualified_name(graph, idx).to_lowercase(),
            ];
            keys.sort();
            keys.dedup();
            for k in keys {
                by_name.entry(k).or_default().push(idx);
            }
        }
        Self { by_name }
    }
}

/// A candidate node shown to the user when a name is ambiguous.
#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub id: String,
    pub label: String,
    pub source_file: Option<String>,
    pub line: Option<usize>,
    pub kind: String,
    pub degree: usize,
}

/// Error raised when a name matches more than one node.
#[derive(Debug, Clone)]
pub struct Ambiguous {
    pub name: String,
    pub candidates: Vec<Candidate>,
}

/// Maximum candidates listed for an ambiguous name (CLI and MCP).
pub const MAX_LISTED_CANDIDATES: usize = 25;

impl Ambiguous {
    /// The first `MAX_LISTED_CANDIDATES` candidates (sorted by file, line).
    pub fn listed(&self) -> &[Candidate] {
        &self.candidates[..self.candidates.len().min(MAX_LISTED_CANDIDATES)]
    }

    /// Explanation without the candidate list (also used by MCP).
    pub fn message(&self) -> String {
        format!(
            "'{n}' is ambiguous ({} matches). Disambiguate with `<file>::{n}`, `<file>:<line>`, \
             `Type.{n}`, the exact node ID, or the --file option (--from-file/--to-file for path and why).",
            self.candidates.len(),
            n = self.name,
        )
    }
}

impl std::fmt::Display for Ambiguous {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "{}", self.message())?;
        writeln!(f, "Candidates:")?;
        for (i, c) in self.listed().iter().enumerate() {
            let file = c.source_file.as_deref().unwrap_or("?");
            let loc = match c.line {
                Some(l) => format!("{file}:{l}"),
                None => file.to_string(),
            };
            writeln!(
                f,
                "  {}. {} — {} — {} — degree {}   (id: {})",
                i + 1,
                c.label,
                loc,
                c.kind,
                c.degree,
                c.id
            )?;
        }
        let hidden = self.candidates.len() - self.listed().len();
        if hidden > 0 {
            writeln!(f, "  … and {hidden} more (narrow with --file <path substring>)")?;
        }
        Ok(())
    }
}

impl std::error::Error for Ambiguous {}

/// Parse the line number from a `source_location` such as `L42` or `L42-50`.
pub fn node_line(graph: &KnowledgeGraph, idx: NodeIndex) -> Option<usize> {
    let loc = graph.inner().node_weight(idx)?.source_location.as_deref()?;
    let digits: String = loc
        .trim_start_matches(['L', 'l'])
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn is_file_node(graph: &KnowledgeGraph, idx: NodeIndex) -> bool {
    graph
        .inner()
        .node_weight(idx)
        .is_some_and(|n| n.source_file.as_deref() == Some(n.label.as_str()))
}

/// `Parent.label` when the node's `contains`-parent is a code symbol
/// (class/struct/impl, not the file node); otherwise just the label.
pub fn qualified_name(graph: &KnowledgeGraph, idx: NodeIndex) -> String {
    let inner = graph.inner();
    let Some(node) = inner.node_weight(idx) else {
        return String::new();
    };
    for e in inner.edges_directed(idx, Direction::Incoming) {
        if e.weight().kind != EdgeKind::Contains {
            continue;
        }
        let parent = e.source();
        if is_file_node(graph, parent) {
            continue;
        }
        if let Some(p) = inner.node_weight(parent) {
            return format!("{}.{}", p.label, node.label);
        }
    }
    node.label.clone()
}

fn degree(graph: &KnowledgeGraph, idx: NodeIndex) -> usize {
    let inner = graph.inner();
    inner.edges_directed(idx, Direction::Outgoing).count()
        + inner.edges_directed(idx, Direction::Incoming).count()
}

pub fn candidate(graph: &KnowledgeGraph, idx: NodeIndex) -> Option<Candidate> {
    let n = graph.inner().node_weight(idx)?;
    Some(Candidate {
        id: n.id.clone(),
        label: n.label.clone(),
        source_file: n.source_file.clone(),
        line: node_line(graph, idx),
        kind: format!("{:?}", n.kind).to_lowercase(),
        degree: degree(graph, idx),
    })
}

/// `/`-separated path without a leading `./`; borrows when already clean.
fn normalize_path(p: &str) -> Cow<'_, str> {
    if p.contains('\\') {
        Cow::Owned(p.replace('\\', "/").trim_start_matches("./").to_string())
    } else {
        Cow::Borrowed(p.trim_start_matches("./"))
    }
}

/// Matches a source file by exact relative path, or by a suffix on path
/// components (`b.go` matches `pkg/b.go`). The wanted path is normalized once.
struct FileMatcher {
    exact: String,
    suffix: String,
}

impl FileMatcher {
    fn new(wanted: &str) -> Option<Self> {
        let exact = normalize_path(wanted).into_owned();
        (!exact.is_empty()).then(|| Self { suffix: format!("/{exact}"), exact })
    }

    fn matches(&self, source_file: &str) -> bool {
        let s = normalize_path(source_file);
        s == self.exact || s.ends_with(&self.suffix)
    }
}

fn node_file(graph: &KnowledgeGraph, idx: NodeIndex) -> Option<&str> {
    graph.inner().node_weight(idx)?.source_file.as_deref()
}

fn finish(graph: &KnowledgeGraph, mut v: Vec<NodeIndex>) -> Resolution {
    v.sort_by_cached_key(|&i| {
        let n = graph.inner().node_weight(i);
        (
            node_file(graph, i).unwrap_or_default().to_string(),
            node_line(graph, i).unwrap_or(0),
            n.map(|n| n.label.clone()).unwrap_or_default(),
            n.map(|n| n.id.clone()).unwrap_or_default(),
        )
    });
    v.dedup();
    match v.len() {
        0 => Resolution::NotFound,
        1 => Resolution::Unique(v[0]),
        _ => Resolution::Ambiguous(v),
    }
}

/// Resolve `name` to all matching nodes. `file` optionally restricts
/// candidates to those whose `source_file` contains the substring.
pub fn resolve_nodes(
    graph: &KnowledgeGraph,
    lookup: &NodeLookup,
    name: &str,
    file: Option<&str>,
) -> Resolution {
    let name = name.trim();
    if let Some(idx) = graph.get_node_index(name) {
        return Resolution::Unique(idx);
    }

    let by_label = |key: &str| -> Vec<NodeIndex> {
        lookup.by_name.get(&key.to_lowercase()).cloned().unwrap_or_default()
    };
    let structured: Vec<NodeIndex> = if let Some((f, sym)) = name
        .split_once("::")
        .filter(|(f, s)| (f.contains('.') || f.contains('/')) && !s.is_empty())
    {
        // file::name, file::Type.method, or file::Type::method.
        match FileMatcher::new(f) {
            Some(m) => by_label(&sym.replace("::", "."))
                .into_iter()
                .filter(|&i| node_file(graph, i).is_some_and(|sf| m.matches(sf)))
                .collect(),
            None => vec![],
        }
    } else if let Some((f, line)) = name
        .rsplit_once(':')
        .and_then(|(f, l)| Some((f, l.parse::<usize>().ok()?)))
        .filter(|(f, _)| !f.is_empty() && !f.ends_with(':'))
    {
        resolve_line(graph, f, line)
    } else {
        vec![]
    };
    // A structured form that finds nothing may still be a plain label
    // (`host:8080`, `config.v2::Item`).
    let mut found = if structured.is_empty() { by_label(name) } else { structured };

    if let Some(sub) = file.filter(|s| !s.is_empty()) {
        let sub = normalize_path(sub);
        found.retain(|&i| node_file(graph, i).is_some_and(|sf| normalize_path(sf).contains(sub.as_ref())));
    }
    finish(graph, found)
}

/// For every file matching `file`, the symbols defined exactly at `line`,
/// else the nearest ones before it. Several matching files give several
/// candidates, so an ambiguous path is reported as ambiguous.
fn resolve_line(graph: &KnowledgeGraph, file: &str, line: usize) -> Vec<NodeIndex> {
    let Some(m) = FileMatcher::new(file) else {
        return vec![];
    };
    // source file -> (best line so far, nodes at that line)
    let mut best: BTreeMap<&str, (usize, Vec<NodeIndex>)> = BTreeMap::new();
    for i in graph.node_indices() {
        if is_file_node(graph, i) {
            continue;
        }
        let Some(sf) = node_file(graph, i).filter(|sf| m.matches(sf)) else {
            continue;
        };
        let Some(l) = node_line(graph, i).filter(|&l| l <= line) else {
            continue;
        };
        let slot = best.entry(sf).or_insert((l, Vec::new()));
        if l > slot.0 {
            *slot = (l, Vec::new());
        }
        if l == slot.0 {
            slot.1.push(i);
        }
    }
    best.into_values().flat_map(|(_, v)| v).collect()
}

/// Resolve to exactly one node: `Ok(None)` when not found, `Err` when ambiguous.
pub fn resolve_one(
    graph: &KnowledgeGraph,
    lookup: &NodeLookup,
    name: &str,
    file: Option<&str>,
) -> Result<Option<NodeIndex>, Ambiguous> {
    match resolve_nodes(graph, lookup, name, file) {
        Resolution::Unique(i) => Ok(Some(i)),
        Resolution::NotFound => Ok(None),
        Resolution::Ambiguous(v) => Err(Ambiguous {
            name: name.to_string(),
            candidates: v.into_iter().filter_map(|i| candidate(graph, i)).collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Confidence, Edge, Node, NodeKind};

    fn node(id: &str, label: &str, file: &str, loc: Option<&str>) -> Node {
        Node {
            id: id.into(),
            label: label.into(),
            kind: NodeKind::Code,
            source_file: Some(file.into()),
            source_location: loc.map(String::from),
            community: None,
            metadata: Default::default(),
        }
    }

    fn contains(g: &mut KnowledgeGraph, a: &str, b: &str) {
        g.add_edge(
            a,
            b,
            Edge {
                kind: EdgeKind::Contains,
                confidence: Confidence::Extracted,
                confidence_score: 1.0,
                weight: 1.0,
                source_file: None,
                source_location: None,
            },
        );
    }

    fn graph() -> KnowledgeGraph {
        let mut g = KnowledgeGraph::new();
        g.add_node(node("a_go", "pkg/a.go", "pkg/a.go", None));
        g.add_node(node("b_go", "pkg/b.go", "pkg/b.go", None));
        g.add_node(node("a_sync", "syncPod", "pkg/a.go", Some("L10")));
        g.add_node(node("b_sync", "syncPod", "pkg/b.go", Some("L20")));
        g.add_node(node("b_kubelet", "Kubelet", "pkg/b.go", Some("L5")));
        g.add_node(node("b_kubelet_run", "run", "pkg/b.go", Some("L40")));
        g.add_node(node("only_fn", "uniqueFn", "pkg/a.go", Some("L30")));
        contains(&mut g, "a_go", "a_sync");
        contains(&mut g, "a_go", "only_fn");
        contains(&mut g, "b_go", "b_sync");
        contains(&mut g, "b_go", "b_kubelet");
        contains(&mut g, "b_kubelet", "b_kubelet_run");
        g
    }

    fn idx(g: &KnowledgeGraph, id: &str) -> NodeIndex {
        g.get_node_index(id).unwrap()
    }

    #[test]
    fn unique_and_exact_id() {
        let g = graph();
        let l = NodeLookup::new(&g);
        let u = Resolution::Unique(idx(&g, "only_fn"));
        assert_eq!(resolve_nodes(&g, &l, "uniqueFn", None), u);
        assert_eq!(resolve_nodes(&g, &l, "UNIQUEFN", None), u);
        assert_eq!(
            resolve_nodes(&g, &l, "b_sync", None),
            Resolution::Unique(idx(&g, "b_sync"))
        );
        assert_eq!(resolve_nodes(&g, &l, "nope", None), Resolution::NotFound);
    }

    #[test]
    fn ambiguous_sorted_by_file_then_line() {
        let g = graph();
        let l = NodeLookup::new(&g);
        assert_eq!(
            resolve_nodes(&g, &l, "syncpod", None),
            Resolution::Ambiguous(vec![idx(&g, "a_sync"), idx(&g, "b_sync")])
        );
        let err = resolve_one(&g, &l, "syncPod", None).unwrap_err();
        assert_eq!(err.candidates.len(), 2);
        assert_eq!(err.candidates[0].line, Some(10));
        assert!(err.to_string().contains("1. syncPod"));
    }

    #[test]
    fn file_qualified() {
        let g = graph();
        let l = NodeLookup::new(&g);
        let want = Resolution::Unique(idx(&g, "b_sync"));
        assert_eq!(resolve_nodes(&g, &l, "pkg/b.go::syncPod", None), want);
        assert_eq!(resolve_nodes(&g, &l, "b.go::syncPod", None), want);
        assert_eq!(
            resolve_nodes(&g, &l, "kg/b.go::syncPod", None),
            Resolution::NotFound
        );
    }

    #[test]
    fn type_method() {
        let g = graph();
        let l = NodeLookup::new(&g);
        assert_eq!(qualified_name(&g, idx(&g, "b_kubelet_run")), "Kubelet.run");
        assert_eq!(qualified_name(&g, idx(&g, "b_sync")), "syncPod");
        let want = Resolution::Unique(idx(&g, "b_kubelet_run"));
        assert_eq!(resolve_nodes(&g, &l, "pkg/b.go::Kubelet.run", None), want);
        assert_eq!(resolve_nodes(&g, &l, "Kubelet.run", None), want);
    }

    #[test]
    fn file_line() {
        let g = graph();
        let l = NodeLookup::new(&g);
        let want = Resolution::Unique(idx(&g, "b_sync"));
        assert_eq!(resolve_nodes(&g, &l, "b.go:20", None), want);
        // Nearest symbol at or before the line.
        assert_eq!(resolve_nodes(&g, &l, "pkg/b.go:25", None), want);
        assert_eq!(
            resolve_nodes(&g, &l, "pkg/b.go:3", None),
            Resolution::NotFound
        );
    }

    #[test]
    fn file_filter() {
        let g = graph();
        let l = NodeLookup::new(&g);
        assert_eq!(
            resolve_nodes(&g, &l, "syncPod", Some("a.go")),
            Resolution::Unique(idx(&g, "a_sync"))
        );
        assert_eq!(
            resolve_nodes(&g, &l, "syncPod", Some("pkg/")),
            resolve_nodes(&g, &l, "syncPod", None)
        );
        assert_eq!(
            resolve_nodes(&g, &l, "syncPod", Some("zzz")),
            Resolution::NotFound
        );
    }

    #[test]
    fn file_line_is_resolved_per_matching_file() {
        let mut g = graph();
        g.add_node(node("x_b_go", "x/b.go", "x/b.go", None));
        g.add_node(node("x_b_fn", "otherFn", "x/b.go", Some("L12")));
        let l = NodeLookup::new(&g);
        // `b.go` matches pkg/b.go (nearest L20) and x/b.go (nearest L12).
        assert_eq!(
            resolve_nodes(&g, &l, "b.go:25", None),
            Resolution::Ambiguous(vec![idx(&g, "b_sync"), idx(&g, "x_b_fn")])
        );
        assert_eq!(
            resolve_nodes(&g, &l, "x/b.go:25", None),
            Resolution::Unique(idx(&g, "x_b_fn"))
        );
    }

    #[test]
    fn structured_forms_fall_back_to_plain_labels() {
        let mut g = graph();
        g.add_node(node("host", "host:8080", "cfg/app.yaml", Some("L1")));
        g.add_node(node("item", "config.v2::Item", "cfg/app.yaml", Some("L2")));
        g.add_node(node("rs_file", "src/lib.rs", "src/lib.rs", None));
        g.add_node(node("foo", "Foo", "src/lib.rs", Some("L3")));
        g.add_node(node("foo_bar", "bar", "src/lib.rs", Some("L4")));
        contains(&mut g, "rs_file", "foo");
        contains(&mut g, "foo", "foo_bar");
        let l = NodeLookup::new(&g);
        assert_eq!(resolve_nodes(&g, &l, "host:8080", None), Resolution::Unique(idx(&g, "host")));
        assert_eq!(
            resolve_nodes(&g, &l, "config.v2::Item", None),
            Resolution::Unique(idx(&g, "item"))
        );
        // Rust-style path after the file: `Foo::bar` means `Foo.bar`.
        assert_eq!(
            resolve_nodes(&g, &l, "src/lib.rs::Foo::bar", None),
            Resolution::Unique(idx(&g, "foo_bar"))
        );
    }
}
