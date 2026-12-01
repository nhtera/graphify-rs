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

/// Returns (is_callable, is_type, bare_name) for a global SCIP symbol.
pub fn describe(symbol: &str) -> Option<(bool, bool, String)> {
    if symbol.is_empty() || symbol.starts_with("local ") {
        return None;
    }
    let desc = symbol.splitn(5, ' ').nth(4)?;
    let (body, callable, is_type) = if let Some(b) = desc.strip_suffix(").") {
        (b.rsplit_once('(')?.0, true, false)
    } else if let Some(b) = desc.strip_suffix('#') {
        (b, false, true)
    } else {
        return None;
    };
    let name = if let Some(b) = body.strip_suffix('`') {
        b.rsplit_once('`').map(|(_, n)| n).unwrap_or(b)
    } else {
        body.rsplit(['/', '#', '.', ':', '!']).next().unwrap_or(body)
    };
    if name.is_empty() {
        return None;
    }
    Some((callable, is_type, name.to_string()))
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

pub fn derive(docs: &[Document]) -> Truth {
    let mut t = Truth { docs: docs.iter().map(|d| d.path.replace('\\', "/")).collect(), ..Default::default() };
    let mut by_symbol: HashMap<String, usize> = HashMap::new();
    let mut doc_defs: Vec<Vec<usize>> = vec![Vec::new(); docs.len()];
    for (di, d) in docs.iter().enumerate() {
        for o in d.occurrences.iter().filter(|o| o.is_definition()) {
            let Some((callable, is_type, name)) = describe(&o.symbol) else { continue };
            if !callable && !is_type {
                continue;
            }
            let idx = t.defs.len();
            t.defs.push(Def {
                doc: di,
                symbol: o.symbol.clone(),
                name,
                callable,
                line: o.range.first().copied().unwrap_or(0),
                enclosing: enclosing_tuple(&o.enclosing),
            });
            by_symbol.entry(o.symbol.clone()).or_insert(idx);
            doc_defs[di].push(idx);
        }
    }

    for (di, d) in docs.iter().enumerate() {
        for o in d.occurrences.iter().filter(|o| !o.is_definition()) {
            let Some(&callee) = by_symbol.get(&o.symbol) else { continue };
            let def_doc = t.defs[callee].doc;
            if def_doc != di {
                t.imports.insert((t.docs[di].clone(), t.docs[def_doc].clone()));
            }
            if !t.defs[callee].callable || o.roles & ROLE_IMPORT != 0 {
                continue;
            }
            let pos = o.start();
            let callables = doc_defs[di].iter().copied().filter(|&i| t.defs[i].callable);
            // Innermost def whose enclosing range contains the reference.
            let mut best: Option<(usize, (i32, i32))> = None;
            let mut preceding: Option<usize> = None;
            for i in callables {
                let def = &t.defs[i];
                match def.enclosing {
                    Some(e) if contains(e, pos) => {
                        let span = (e.2 - e.0, e.3 - e.1);
                        if best.is_none_or(|(_, s)| span < s) {
                            best = Some((i, span));
                        }
                    }
                    Some(_) => {}
                    None => {
                        if (def.line, 0) <= pos
                            && preceding.is_none_or(|p| t.defs[p].line <= def.line)
                        {
                            preceding = Some(i);
                        }
                    }
                }
            }
            if let Some(caller) = best.map(|(i, _)| i).or(preceding)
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

/// Map each SCIP def to a graph symbol key (when the graph has a matching node).
fn map_defs(t: &Truth, view: &GraphView) -> Vec<Option<String>> {
    let mut by_name: HashMap<(&str, &str), Vec<(u32, &str)>> = HashMap::new();
    let mut by_line: HashMap<(&str, u32), &str> = HashMap::new();
    for s in &view.symbols {
        if let Some(l) = s.line {
            by_name.entry((&s.file, &s.name)).or_default().push((l, &s.key));
            by_line.entry((&s.file, l)).or_insert(&s.key);
        }
    }
    t.defs
        .iter()
        .map(|d| {
            let file = t.docs[d.doc].as_str();
            let line = (d.line + 1) as u32;
            let near = by_name.get(&(file, d.name.as_str())).and_then(|v| {
                v.iter()
                    .filter(|(l, _)| l.abs_diff(line) <= 3)
                    .min_by_key(|(l, _)| l.abs_diff(line))
                    .map(|(_, k)| k.to_string())
            });
            near.or_else(|| by_line.get(&(file, line)).map(|k| k.to_string()))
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
    let mut r = Reference::default();
    r.scope_files = t.docs.iter().cloned().collect();
    r.has_extends = false;
    for &(a, b) in &t.calls {
        r.calls.insert((key(a), key(b)));
    }
    r.imports = t.imports.iter().cloned().collect();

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
    let in_index: Vec<_> = view.symbols.iter().filter(|s| t.docs.contains(&s.file)).collect();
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
        assert_eq!(describe(A), Some((true, false, "Alpha".into())));
        assert_eq!(describe(T), Some((false, true, "Thing".into())));
        assert_eq!(describe(M), Some((true, false, "Run".into())));
        assert_eq!(
            describe("scip-ts npm p 1 src/`a b.ts`/`do it`(+1)."),
            Some((true, false, "do it".into()))
        );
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
}
