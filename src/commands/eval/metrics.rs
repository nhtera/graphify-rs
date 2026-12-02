//! Reference model and precision/recall computation.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

use super::graph_view::{GraphView, bare_name, split_key};

/// Ground-truth edges in graph symbol-key space.
#[derive(Debug, Default)]
pub struct Reference {
    pub calls: HashSet<(String, String)>,
    pub imports: HashSet<(String, String)>,
    pub extends: HashSet<(String, String)>,
    /// Whether the reference provides extends/implements ground truth.
    pub has_extends: bool,
    /// Only edges whose endpoint files are all in this set are evaluated.
    pub scope_files: HashSet<String>,
    /// If set, only call edges whose caller key is in this set are evaluated.
    pub caller_filter: Option<HashSet<String>>,
    pub coverage: Option<Coverage>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Coverage {
    pub graph_symbols: usize,
    pub graph_symbols_mapped: usize,
    pub scip_callable_defs: usize,
    pub scip_callable_defs_mapped: usize,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Counts {
    pub tp: usize,
    pub fp: usize,
    pub fn_: usize,
}

impl Counts {
    pub fn precision(&self) -> f64 {
        ratio(self.tp, self.tp + self.fp)
    }
    pub fn recall(&self) -> f64 {
        ratio(self.tp, self.tp + self.fn_)
    }
    pub fn f1(&self) -> f64 {
        let (p, r) = (self.precision(), self.recall());
        if p + r == 0.0 { 0.0 } else { 2.0 * p * r / (p + r) }
    }
}

/// Empty denominators count as 1.0 (vacuously perfect).
fn ratio(n: usize, d: usize) -> f64 {
    if d == 0 { 1.0 } else { n as f64 / d as f64 }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Metric {
    pub tp: usize,
    pub fp: usize,
    #[serde(rename = "fn")]
    pub fn_: usize,
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
}

impl From<Counts> for Metric {
    fn from(c: Counts) -> Self {
        Metric {
            tp: c.tp,
            fp: c.fp,
            fn_: c.fn_,
            precision: c.precision(),
            recall: c.recall(),
            f1: c.f1(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NameCount {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Report {
    pub reference: String,
    /// Per edge kind: `calls`, `imports_from`, `extends`.
    pub kinds: BTreeMap<String, Metric>,
    /// Call breakdowns by `confidence:*`, `scope:*`, `lang:*`.
    /// Confidence groups have no recall (reference edges carry no confidence).
    pub calls_breakdown: BTreeMap<String, Metric>,
    pub top_false_positives: Vec<NameCount>,
    pub top_false_negatives: Vec<NameCount>,
    pub coverage: Option<Coverage>,
}

fn lang_of(key: &str) -> String {
    let file = split_key(key).0;
    let name = file.rsplit('/').next().unwrap_or(file);
    name.rsplit_once('.').map(|(_, e)| e).unwrap_or("none").to_lowercase()
}

fn top_names(counts: HashMap<String, usize>) -> Vec<NameCount> {
    let mut v: Vec<NameCount> = counts
        .into_iter()
        .map(|(name, count)| NameCount { name, count })
        .collect();
    v.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
    v.truncate(20);
    v
}

fn eval_set(
    pred: &HashSet<(String, String)>,
    truth: &HashSet<(String, String)>,
) -> Counts {
    let tp = pred.intersection(truth).count();
    Counts { tp, fp: pred.len() - tp, fn_: truth.len() - tp }
}

fn in_scope(scope: &HashSet<String>, a: &str, b: &str) -> bool {
    scope.contains(split_key(a).0) && scope.contains(split_key(b).0)
}

pub fn evaluate(view: &GraphView, r: &Reference, source: &str) -> Report {
    let mut rep = Report { reference: source.to_string(), coverage: r.coverage.clone(), ..Default::default() };

    // Calls
    let filter_ok = |from: &str| r.caller_filter.as_ref().is_none_or(|f| f.contains(from));
    let mut conf_of: HashMap<(String, String), &'static str> = HashMap::new();
    let pred: HashSet<(String, String)> = view
        .calls
        .iter()
        .filter(|c| in_scope(&r.scope_files, &c.from, &c.to) && filter_ok(&c.from))
        .map(|c| {
            conf_of.insert((c.from.clone(), c.to.clone()), c.confidence.as_str());
            (c.from.clone(), c.to.clone())
        })
        .collect();
    let truth: HashSet<(String, String)> =
        r.calls.iter().filter(|(f, _)| filter_ok(f)).cloned().collect();
    rep.kinds.insert("calls".into(), eval_set(&pred, &truth).into());

    let mut groups: BTreeMap<String, Counts> = BTreeMap::new();
    let mut fp_names: HashMap<String, usize> = HashMap::new();
    let mut fn_names: HashMap<String, usize> = HashMap::new();
    let classify = |e: &(String, String)| -> [String; 2] {
        let scope = if split_key(&e.0).0 == split_key(&e.1).0 { "same_file" } else { "cross_file" };
        [format!("scope:{scope}"), format!("lang:{}", lang_of(&e.0))]
    };
    for e in pred.union(&truth) {
        let (is_p, is_t) = (pred.contains(e), truth.contains(e));
        for g in classify(e) {
            let c = groups.entry(g).or_default();
            match (is_p, is_t) {
                (true, true) => c.tp += 1,
                (true, false) => c.fp += 1,
                _ => c.fn_ += 1,
            }
        }
        if is_p && !is_t {
            *fp_names.entry(bare_name(&e.1).to_string()).or_default() += 1;
            let conf = conf_of.get(e).copied().unwrap_or("UNKNOWN");
            groups.entry(format!("confidence:{conf}")).or_default().fp += 1;
        } else if is_p {
            let conf = conf_of.get(e).copied().unwrap_or("UNKNOWN");
            groups.entry(format!("confidence:{conf}")).or_default().tp += 1;
        } else {
            *fn_names.entry(bare_name(&e.1).to_string()).or_default() += 1;
        }
    }
    rep.calls_breakdown = groups.into_iter().map(|(k, v)| (k, v.into())).collect();
    rep.top_false_positives = top_names(fp_names);
    rep.top_false_negatives = top_names(fn_names);

    // Imports
    let pred: HashSet<_> = view
        .imports
        .iter()
        .filter(|(a, b)| r.scope_files.contains(a) && r.scope_files.contains(b))
        .cloned()
        .collect();
    rep.kinds.insert("imports_from".into(), eval_set(&pred, &r.imports).into());

    // Extends / implements
    if r.has_extends {
        let pred: HashSet<_> = view
            .extends
            .iter()
            .filter(|(a, b)| in_scope(&r.scope_files, a, b))
            .cloned()
            .collect();
        rep.kinds.insert("extends".into(), eval_set(&pred, &r.extends).into());
    }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::eval::graph_view::GraphCall;
    use crate::graph::Confidence;

    #[test]
    fn lang_uses_the_file_name_only() {
        assert_eq!(lang_of("src/a.py::f"), "py");
        assert_eq!(lang_of("pkg.v2/Makefile::all"), "none");
        assert_eq!(lang_of("pkg.v2/x.GO::f"), "go");
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    #[test]
    fn prf_math() {
        let c = Counts { tp: 3, fp: 1, fn_: 2 };
        assert!((c.precision() - 0.75).abs() < 1e-9);
        assert!((c.recall() - 0.6).abs() < 1e-9);
        assert!((c.f1() - 2.0 * 0.75 * 0.6 / 1.35).abs() < 1e-9);
        assert_eq!(Counts::default().precision(), 1.0);
    }

    #[test]
    fn evaluate_calls_and_scope() {
        let view = GraphView {
            calls: vec![
                GraphCall { from: "a.py::f".into(), to: "a.py::g".into(), confidence: Confidence::Extracted },
                GraphCall { from: "a.py::f".into(), to: "b.py::h".into(), confidence: Confidence::Inferred },
                // out of scope (c.py not in reference files)
                GraphCall { from: "a.py::f".into(), to: "c.py::z".into(), confidence: Confidence::Inferred },
            ],
            ..Default::default()
        };
        let mut r = Reference {
            scope_files: ["a.py", "b.py"].iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        r.calls.insert(pair("a.py::f", "a.py::g"));
        r.calls.insert(pair("a.py::g", "b.py::k"));
        let rep = evaluate(&view, &r, "expected");
        let m = &rep.kinds["calls"];
        assert_eq!((m.tp, m.fp, m.fn_), (1, 1, 1));
        assert_eq!(rep.calls_breakdown["confidence:EXTRACTED"].tp, 1);
        assert_eq!(rep.calls_breakdown["confidence:INFERRED"].fp, 1);
        assert_eq!(rep.calls_breakdown["scope:same_file"].tp, 1);
        assert_eq!(rep.top_false_positives[0].name, "h");
        assert_eq!(rep.top_false_negatives[0].name, "k");
        assert!(!rep.kinds.contains_key("extends"));
    }

    #[test]
    fn caller_filter_applies_to_both_sides() {
        let view = GraphView {
            calls: vec![GraphCall { from: "a.py::f".into(), to: "a.py::g".into(), confidence: Confidence::Extracted }],
            ..Default::default()
        };
        let mut r = Reference::default();
        r.scope_files.insert("a.py".into());
        r.calls.insert(pair("a.py::x", "a.py::y"));
        r.caller_filter = Some(["a.py::x".to_string()].into_iter().collect());
        let m = evaluate(&view, &r, "scip").kinds["calls"].clone();
        assert_eq!((m.tp, m.fp, m.fn_), (0, 0, 1));
    }
}
