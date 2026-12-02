//! Derive ground-truth definitions, calls and imports from decoded SCIP
//! documents, and map them onto graph symbol keys.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::graph_view::GraphView;
use super::metrics::{Coverage, Reference};
use super::scip::{Document, ROLE_IMPORT};

#[derive(Debug, Clone)]
pub struct Def {
    pub doc: usize,
    pub symbol: String,
    pub name: String,
    pub callable: bool,
    /// 0-based start line of the name.
    pub line: i32,
    /// Enclosing range as (start_line, start_char, end_line, end_char).
    pub enclosing: Option<(i32, i32, i32, i32)>,
}

#[derive(Debug, Default)]
pub struct Truth {
    pub docs: Vec<String>,
    pub defs: Vec<Def>,
    /// Caller def index -> callee def index (deduplicated, no self edges).
    pub calls: BTreeSet<(usize, usize)>,
    /// (referencing file, defining file), different files.
    pub imports: BTreeSet<(String, String)>,
}

/// What a global SCIP symbol defines, as far as eval cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymKind {
    Callable,
    Type,
}

fn is_global(symbol: &str) -> bool {
    !symbol.is_empty() && !symbol.starts_with("local ")
}

/// The descriptor part of a global SCIP symbol (after scheme and package).
fn descriptor(symbol: &str) -> Option<&str> {
    if !is_global(symbol) {
        return None;
    }
    symbol.splitn(5, ' ').nth(4)
}

/// Returns the kind and bare name of a callable or type SCIP symbol.
pub fn describe(symbol: &str) -> Option<(SymKind, String)> {
    let desc = descriptor(symbol)?;
    let (body, kind) = match desc.strip_suffix(").") {
        Some(b) => (b.rsplit_once('(')?.0, SymKind::Callable),
        None => (desc.strip_suffix('#')?, SymKind::Type),
    };
    Some((kind, last_name(body)?.to_string()))
}

/// Last descriptor name of a symbol body (`pkg/Thing#Run` -> `Run`), with
/// backtick-escaped names unescaped.
fn last_name(body: &str) -> Option<&str> {
    let name = match body.strip_suffix('`') {
        Some(b) => b.rsplit_once('`').map_or(b, |(_, n)| n),
        None => body.rsplit(['/', '#', '.', ':', '!']).next().unwrap_or(body),
    };
    (!name.is_empty()).then_some(name)
}

/// Name of the enclosing type of a method symbol (`pkg/Thing#Run().` ->
/// `Thing`); `None` for free functions and types.
fn parent_type(symbol: &str) -> Option<String> {
    let desc = descriptor(symbol)?;
    let body = desc.strip_suffix(").")?.rsplit_once('(')?.0;
    let rest = if let Some(b) = body.strip_suffix('`') {
        b.rsplit_once('`')?.0
    } else {
        body.trim_end_matches(|c: char| !matches!(c, '/' | '#' | '.' | ':' | '!'))
    };
    last_name(rest.strip_suffix('#')?).map(str::to_string)
}

fn contains(e: (i32, i32, i32, i32), pos: (i32, i32)) -> bool {
    (pos >= (e.0, e.1)) && (pos <= (e.2, e.3))
}

fn enclosing_tuple(v: &[i32]) -> Option<(i32, i32, i32, i32)> {
    match v.len() {
        3 => Some((v[0], v[1], v[0], v[2])),
        4 => Some((v[0], v[1], v[2], v[3])),
        _ => None,
    }
}

/// For each position (sorted ascending), the innermost callable def whose
/// enclosing range contains it, else the closest preceding callable def
/// without an enclosing range. One sweep: O((defs + positions) log defs).
fn enclosing_callers(defs: &[Def], callables: &[usize], positions: &[(i32, i32)]) -> Vec<Option<usize>> {
    let mut ranged: Vec<(usize, (i32, i32, i32, i32))> =
        callables.iter().filter_map(|&i| defs[i].enclosing.map(|e| (i, e))).collect();
    // By start; on equal starts the wider range first so the narrower one
    // ends up on top of the stack.
    ranged.sort_by(|a, b| (a.1.0, a.1.1).cmp(&(b.1.0, b.1.1)).then((b.1.2, b.1.3).cmp(&(a.1.2, a.1.3))));
    let mut lined: Vec<usize> =
        callables.iter().copied().filter(|&i| defs[i].enclosing.is_none()).collect();
    lined.sort_by_key(|&i| defs[i].line);

    let (mut next_ranged, mut next_lined) = (0, 0);
    let mut stack: Vec<(usize, (i32, i32, i32, i32))> = Vec::new();
    let mut preceding: Option<usize> = None;
    positions
        .iter()
        .map(|&pos| {
            while next_ranged < ranged.len() && (ranged[next_ranged].1.0, ranged[next_ranged].1.1) <= pos {
                stack.push(ranged[next_ranged]);
                next_ranged += 1;
            }
            while next_lined < lined.len() && defs[lined[next_lined]].line <= pos.0 {
                preceding = Some(lined[next_lined]);
                next_lined += 1;
            }
            while stack.last().is_some_and(|&(_, e)| !contains(e, pos)) {
                stack.pop();
            }
            stack.last().map(|&(i, _)| i).or(preceding)
        })
        .collect()
}

pub fn derive(docs: &[Document]) -> Truth {
    let mut t = Truth { docs: docs.iter().map(|d| d.path.replace('\\', "/")).collect(), ..Default::default() };
    let mut by_symbol: HashMap<String, usize> = HashMap::new();
    // Defining document of every global symbol (functions, types, constants,
    // variables, fields), used for file-level imports.
    let mut def_doc: HashMap<&str, usize> = HashMap::new();
    let mut doc_callables: Vec<Vec<usize>> = vec![Vec::new(); docs.len()];
    for (di, d) in docs.iter().enumerate() {
        for o in d.occurrences.iter().filter(|o| o.is_definition()) {
            if is_global(&o.symbol) {
                def_doc.entry(o.symbol.as_str()).or_insert(di);
            }
            let Some((kind, name)) = describe(&o.symbol) else { continue };
            let idx = t.defs.len();
            t.defs.push(Def {
                doc: di,
                symbol: o.symbol.clone(),
                name,
                callable: kind == SymKind::Callable,
                line: o.range.first().copied().unwrap_or(0),
                enclosing: enclosing_tuple(&o.enclosing),
            });
            by_symbol.entry(o.symbol.clone()).or_insert(idx);
            if kind == SymKind::Callable {
                doc_callables[di].push(idx);
            }
        }
    }

    for (di, d) in docs.iter().enumerate() {
        // Imports: prefer occurrences the indexer marks as imports; fall back
        // to every cross-file reference when the document has none.
        let cross_file = |o: &&super::scip::Occurrence| {
            !o.is_definition() && def_doc.get(o.symbol.as_str()).is_some_and(|&dd| dd != di)
        };
        let has_import_roles = d.occurrences.iter().filter(cross_file).any(|o| o.roles & ROLE_IMPORT != 0);
        for o in d.occurrences.iter().filter(cross_file) {
            if !has_import_roles || o.roles & ROLE_IMPORT != 0 {
                let dd = def_doc[o.symbol.as_str()];
                t.imports.insert((t.docs[di].clone(), t.docs[dd].clone()));
            }
        }

        // Calls: references to known callables, attributed to the enclosing
        // callable def. Positions are swept in order.
        let mut refs: Vec<((i32, i32), usize)> = d
            .occurrences
            .iter()
            .filter(|o| !o.is_definition() && o.roles & ROLE_IMPORT == 0)
            .filter_map(|o| {
                let &callee = by_symbol.get(&o.symbol)?;
                t.defs[callee].callable.then(|| (o.start(), callee))
            })
            .collect();
        refs.sort_unstable();
        let positions: Vec<(i32, i32)> = refs.iter().map(|r| r.0).collect();
        let callers = enclosing_callers(&t.defs, &doc_callables[di], &positions);
        for (&(_, callee), caller) in refs.iter().zip(callers) {
            if let Some(caller) = caller
                && caller != callee
                && t.defs[caller].symbol != t.defs[callee].symbol
            {
                t.calls.insert((caller, callee));
            }
        }
    }
    t
}

/// splitmix64 PRNG.
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_89EB);
        z ^ (z >> 31)
    }
}

/// Deterministically pick `n` indices from `items` (partial Fisher-Yates).
pub fn sample_indices(mut items: Vec<usize>, n: usize, seed: u64) -> Vec<usize> {
    let mut rng = Rng(seed);
    let n = n.min(items.len());
    for i in 0..n {
        let j = i + (rng.next() % (items.len() - i) as u64) as usize;
        items.swap(i, j);
    }
    items.truncate(n);
    items
}

/// Parent type part of a graph symbol key (`a.go::Thing.Run` -> `Thing`).
fn key_parent(key: &str) -> Option<&str> {
    let rest = super::graph_view::split_key(key).1;
    let parent = rest.rsplit_once('.')?.0;
    Some(parent.rsplit('.').next().unwrap_or(parent))
}

/// Map each SCIP def to a graph symbol key (when the graph has a matching node).
///
/// A def maps to the graph symbol with the same file and bare name whose line
/// is within 3 lines, preferring one with the same parent type, then the
/// closest line. Otherwise it maps to a symbol on the same line whose name
/// matches ignoring case. A def with no such symbol stays unmapped.
fn map_defs(t: &Truth, view: &GraphView) -> Vec<Option<String>> {
    let mut by_name: HashMap<(&str, &str), Vec<(u32, &str)>> = HashMap::new();
    let mut by_line: HashMap<(&str, u32), Vec<(&str, &str)>> = HashMap::new();
    for s in &view.symbols {
        if let Some(l) = s.line {
            by_name.entry((&s.file, &s.name)).or_default().push((l, &s.key));
            by_line.entry((&s.file, l)).or_default().push((&s.name, &s.key));
        }
    }
    t.defs
        .iter()
        .map(|d| {
            let file = t.docs[d.doc].as_str();
            let line = (d.line + 1) as u32;
            let parent = parent_type(&d.symbol);
            let near = by_name.get(&(file, d.name.as_str())).and_then(|v| {
                v.iter()
                    .filter(|(l, _)| l.abs_diff(line) <= 3)
                    .min_by_key(|(l, k)| (parent.is_some() && key_parent(k) != parent.as_deref(), l.abs_diff(line)))
                    .map(|(_, k)| k.to_string())
            });
            near.or_else(|| {
                by_line
                    .get(&(file, line))?
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(&d.name))
                    .map(|(_, k)| k.to_string())
            })
        })
        .collect()
}

pub fn to_reference(t: &Truth, view: &GraphView, sample: Option<usize>, seed: u64) -> Reference {
    let mapped = map_defs(t, view);
    let key = |i: usize| -> String {
        mapped[i]
            .clone()
            .unwrap_or_else(|| format!("{}::{}", t.docs[t.defs[i].doc], t.defs[i].name))
    };
    let mut r = Reference {
        scope_files: t.docs.iter().cloned().collect(),
        has_extends: false,
        imports: t.imports.iter().cloned().collect(),
        ..Default::default()
    };
    for &(a, b) in &t.calls {
        r.calls.insert((key(a), key(b)));
    }

    let callable: Vec<usize> = (0..t.defs.len()).filter(|&i| t.defs[i].callable).collect();
    if let Some(n) = sample {
        let mut sorted = callable.clone();
        sorted.sort_by(|&a, &b| {
            (&t.docs[t.defs[a].doc], t.defs[a].line, &t.defs[a].symbol)
                .cmp(&(&t.docs[t.defs[b].doc], t.defs[b].line, &t.defs[b].symbol))
        });
        r.caller_filter =
            Some(sample_indices(sorted, n, seed).into_iter().map(key).collect());
    }

    let mapped_keys: HashSet<&String> = mapped.iter().flatten().collect();
    let in_index: Vec<_> = view.symbols.iter().filter(|s| r.scope_files.contains(&s.file)).collect();
    r.coverage = Some(Coverage {
        graph_symbols: in_index.len(),
        graph_symbols_mapped: in_index.iter().filter(|s| mapped_keys.contains(&s.key)).count(),
        scip_callable_defs: callable.len(),
        scip_callable_defs_mapped: callable.iter().filter(|&&i| mapped[i].is_some()).count(),
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::eval::graph_view::Symbol;
    use crate::commands::eval::scip::{enc, parse_index};

    const A: &str = "scip-go gomod ex v1 ex/Alpha().";
    const B: &str = "scip-go gomod ex v1 ex/Beta().";
    const T: &str = "scip-go gomod ex v1 ex/Thing#";
    const M: &str = "scip-go gomod ex v1 ex/Thing#Run().";

    #[test]
    fn describe_symbols() {
        assert_eq!(describe(A), Some((SymKind::Callable, "Alpha".into())));
        assert_eq!(describe(T), Some((SymKind::Type, "Thing".into())));
        assert_eq!(describe(M), Some((SymKind::Callable, "Run".into())));
        assert_eq!(
            describe("scip-ts npm p 1 src/`a b.ts`/`do it`(+1)."),
            Some((SymKind::Callable, "do it".into()))
        );
        assert_eq!(parent_type(M).as_deref(), Some("Thing"));
        assert_eq!(parent_type(A), None);
        assert_eq!(parent_type(T), None);
        assert_eq!(describe("local 3"), None);
        assert_eq!(describe("scip-go gomod ex v1 ex/Field."), None);
    }

    fn sample_docs() -> Vec<Document> {
        // a.go: Alpha (lines 1-4) calls Beta (defined in b.go) and itself.
        // b.go: Beta (line 0-2) calls nothing; Thing.Run calls Alpha without
        // enclosing ranges (closest-preceding fallback).
        let a = enc::doc(
            "a.go",
            &[
                enc::occ(&[1, 5, 10], A, 1, &[1, 0, 4, 1]),
                enc::occ(&[2, 1, 5], B, 0, &[]),
                enc::occ(&[3, 1, 6], A, 0, &[]),
                enc::occ(&[3, 8, 9], "local 1", 0, &[]),
            ],
        );
        let b = enc::doc(
            "b.go",
            &[
                enc::occ(&[0, 5, 9], B, 1, &[0, 0, 2, 1]),
                enc::occ(&[4, 5, 8], M, 1, &[]),
                enc::occ(&[5, 1, 6], A, 0, &[]),
            ],
        );
        parse_index(&enc::index(&[a, b])).unwrap()
    }

    #[test]
    fn derives_calls_and_imports() {
        let t = derive(&sample_docs());
        let name = |i: usize| t.defs[i].name.as_str();
        let calls: BTreeSet<_> = t.calls.iter().map(|&(a, b)| (name(a), name(b))).collect();
        assert_eq!(calls, BTreeSet::from([("Alpha", "Beta"), ("Run", "Alpha")]));
        assert_eq!(
            t.imports,
            BTreeSet::from([
                ("a.go".to_string(), "b.go".to_string()),
                ("b.go".to_string(), "a.go".to_string()),
            ])
        );
    }

    fn view() -> GraphView {
        let sym = |file: &str, name: &str, key: &str, line| Symbol {
            key: key.into(),
            file: file.into(),
            name: name.into(),
            line: Some(line),
        };
        GraphView {
            symbols: vec![
                sym("a.go", "Alpha", "a.go::Alpha", 3), // scip line 1 -> 2 (within 3)
                sym("b.go", "Beta", "b.go::Beta", 1),
                sym("b.go", "Extra", "b.go::Extra", 20),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn maps_to_graph_keys_with_coverage() {
        let t = derive(&sample_docs());
        let r = to_reference(&t, &view(), None, 7);
        assert!(r.calls.contains(&("a.go::Alpha".into(), "b.go::Beta".into())));
        // Run is unmapped -> falls back to file::name key
        assert!(r.calls.contains(&("b.go::Run".into(), "a.go::Alpha".into())));
        let c = r.coverage.unwrap();
        assert_eq!((c.graph_symbols, c.graph_symbols_mapped), (3, 2));
        assert_eq!((c.scip_callable_defs, c.scip_callable_defs_mapped), (3, 2));
    }

    #[test]
    fn sampling_is_deterministic_and_filters_callers() {
        let a = sample_indices((0..50).collect(), 10, 7);
        assert_eq!(a, sample_indices((0..50).collect(), 10, 7));
        assert_ne!(a, sample_indices((0..50).collect(), 10, 8));
        assert_eq!(a.len(), 10);
        let t = derive(&sample_docs());
        let r = to_reference(&t, &view(), Some(2), 1);
        assert_eq!(r.caller_filter.as_ref().unwrap().len(), 2);
    }

    #[test]
    fn innermost_enclosing_def_wins_and_siblings_close() {
        const OUTER: &str = "scip-go gomod ex v1 ex/Outer().";
        const INNER: &str = "scip-go gomod ex v1 ex/Inner().";
        const NEXT: &str = "scip-go gomod ex v1 ex/Next().";
        // Outer spans 0-10 and holds Inner (2-4). Next (12-14) follows.
        let a = enc::doc(
            "a.go",
            &[
                enc::occ(&[0, 5, 10], OUTER, 1, &[0, 0, 10, 1]),
                enc::occ(&[2, 5, 10], INNER, 1, &[2, 0, 4, 1]),
                enc::occ(&[3, 1, 5], B, 0, &[]),  // in Inner
                enc::occ(&[6, 1, 5], A, 0, &[]),  // in Outer, after Inner closed
                enc::occ(&[12, 5, 9], NEXT, 1, &[12, 0, 14, 1]),
                enc::occ(&[13, 1, 5], INNER, 0, &[]), // in Next
            ],
        );
        let b = enc::doc(
            "b.go",
            &[enc::occ(&[0, 5, 9], B, 1, &[0, 0, 2, 1]), enc::occ(&[5, 5, 9], A, 1, &[5, 0, 6, 1])],
        );
        let t = derive(&parse_index(&enc::index(&[a, b])).unwrap());
        let name = |i: usize| t.defs[i].name.as_str();
        let calls: BTreeSet<_> = t.calls.iter().map(|&(a, b)| (name(a), name(b))).collect();
        assert_eq!(
            calls,
            BTreeSet::from([("Inner", "Beta"), ("Outer", "Alpha"), ("Next", "Inner")])
        );
    }

    #[test]
    fn imports_prefer_import_roles_and_include_constants() {
        const C: &str = "scip-go gomod ex v1 ex/Limit.";
        // b.go defines a constant and Beta; c.go defines Alpha.
        let b = enc::doc(
            "b.go",
            &[enc::occ(&[0, 6, 11], C, 1, &[]), enc::occ(&[1, 5, 9], B, 1, &[1, 0, 2, 1])],
        );
        let c = enc::doc("c.go", &[enc::occ(&[0, 5, 10], A, 1, &[0, 0, 1, 1])]);
        // a.go only references the constant: still an import of b.go.
        let a = enc::doc("a.go", &[enc::occ(&[3, 1, 6], C, 0, &[])]);
        // d.go imports Beta explicitly and also uses Alpha without an import
        // (same package): only the marked import counts.
        let d = enc::doc(
            "d.go",
            &[enc::occ(&[0, 8, 12], B, ROLE_IMPORT, &[]), enc::occ(&[4, 1, 6], A, 0, &[])],
        );
        let t = derive(&parse_index(&enc::index(&[a, b, c, d])).unwrap());
        assert_eq!(
            t.imports,
            BTreeSet::from([
                ("a.go".to_string(), "b.go".to_string()),
                ("d.go".to_string(), "b.go".to_string()),
            ])
        );
    }

    #[test]
    fn line_fallback_requires_matching_name_and_parent_is_preferred() {
        const R2: &str = "scip-go gomod ex v1 ex/Other#Run().";
        let a = enc::doc(
            "a.go",
            &[
                enc::occ(&[1, 5, 10], A, 1, &[1, 0, 2, 1]),
                enc::occ(&[4, 5, 8], M, 1, &[]),
                enc::occ(&[5, 5, 8], R2, 1, &[]),
            ],
        );
        let t = derive(&parse_index(&enc::index(&[a])).unwrap());
        let sym = |name: &str, key: &str, line| Symbol {
            key: key.into(),
            file: "a.go".into(),
            name: name.into(),
            line: Some(line),
        };
        let view = GraphView {
            symbols: vec![
                // Same line as Alpha but a different symbol: must not map.
                sym("unrelated", "a.go::unrelated", 2),
                // Two Run methods; the parent decides, not the closest line.
                sym("Run", "a.go::Other.Run", 5),
                sym("Run", "a.go::Thing.Run", 6),
            ],
            ..Default::default()
        };
        let mapped = map_defs(&t, &view);
        let by_name = |n: &str, sym: &str| {
            let i = t.defs.iter().position(|d| d.name == n && d.symbol == sym).unwrap();
            mapped[i].clone()
        };
        assert_eq!(by_name("Alpha", A), None);
        assert_eq!(by_name("Run", M).as_deref(), Some("a.go::Thing.Run"));
        assert_eq!(by_name("Run", R2).as_deref(), Some("a.go::Other.Run"));
    }
}
