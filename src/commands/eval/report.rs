//! Report printing, JSON IO and baseline gating.

use anyhow::Context;
use std::path::Path;

use super::metrics::{Metric, Report};

fn row(name: &str, m: &Metric, with_recall: bool) -> String {
    let recall = if with_recall { format!("{:.3}", m.recall) } else { "-".into() };
    let f1 = if with_recall { format!("{:.3}", m.f1) } else { "-".into() };
    let fn_ = if with_recall { m.fn_.to_string() } else { "-".into() };
    format!(
        "{:<24} {:>9.3} {:>8} {:>7} {:>8} {:>8} {:>8}",
        name, m.precision, recall, f1, m.tp, m.fp, fn_
    )
}

fn header(title: &str) -> String {
    format!(
        "\n{title}\n{:<24} {:>9} {:>8} {:>7} {:>8} {:>8} {:>8}",
        "", "precision", "recall", "f1", "TP", "FP", "FN"
    )
}

pub fn print(r: &Report) {
    println!("graphify-rs eval (reference: {})", r.reference);
    if let Some(c) = &r.coverage {
        let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { 100.0 * a as f64 / b as f64 };
        println!(
            "Node coverage: {}/{} graph symbols map to a SCIP def ({:.1}%); {}/{} SCIP callable defs map to a graph node ({:.1}%)",
            c.graph_symbols_mapped,
            c.graph_symbols,
            pct(c.graph_symbols_mapped, c.graph_symbols),
            c.scip_callable_defs_mapped,
            c.scip_callable_defs,
            pct(c.scip_callable_defs_mapped, c.scip_callable_defs),
        );
    }
    println!("{}", header("Edge kinds"));
    for (k, m) in &r.kinds {
        println!("{}", row(k, m, true));
    }
    println!("{}", header("Calls breakdown"));
    for (k, m) in &r.calls_breakdown {
        println!("{}", row(k, m, !k.starts_with("confidence:")));
    }
    for (title, list) in [
        ("Top false-positive callee names", &r.top_false_positives),
        ("Top false-negative callee names", &r.top_false_negatives),
    ] {
        println!("\n{title}");
        if list.is_empty() {
            println!("  (none)");
        }
        for n in list {
            println!("  {:>6}  {}", n.count, n.name);
        }
    }
}

pub fn write_json(r: &Report, path: &Path) -> anyhow::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(r)?)
        .with_context(|| format!("writing {}", path.display()))
}

pub fn read_json(path: &Path) -> anyhow::Result<Report> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading baseline {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing baseline {}", path.display()))
}

/// Compare precision/recall per edge kind; returns one message per regression.
pub fn compare_baseline(cur: &Report, base: &Report, max_drop: f64) -> Vec<String> {
    let mut out = Vec::new();
    for (kind, b) in &base.kinds {
        let Some(c) = cur.kinds.get(kind) else {
            out.push(format!("{kind}: missing from current report"));
            continue;
        };
        for (what, bv, cv) in [("precision", b.precision, c.precision), ("recall", b.recall, c.recall)] {
            if bv - cv > max_drop + 1e-12 {
                out.push(format!("{kind} {what}: {bv:.4} -> {cv:.4} (drop {:.4})", bv - cv));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::eval::metrics::Counts;

    fn rep(tp: usize, fp: usize, fn_: usize) -> Report {
        let mut r = Report::default();
        r.kinds.insert("calls".into(), Counts { tp, fp, fn_ }.into());
        r
    }

    #[test]
    fn gate_detects_drops() {
        let base = rep(10, 0, 0);
        assert!(compare_baseline(&rep(10, 0, 0), &base, 0.02).is_empty());
        assert!(compare_baseline(&rep(99, 1, 0), &base, 0.02).is_empty()); // 0.01 drop
        let bad = compare_baseline(&rep(8, 2, 2), &base, 0.02);
        assert_eq!(bad.len(), 2);
        assert_eq!(compare_baseline(&Report::default(), &base, 0.02).len(), 1);
    }

    #[test]
    fn json_roundtrip() {
        let r = rep(3, 1, 2);
        let s = serde_json::to_string(&r).unwrap();
        let back: Report = serde_json::from_str(&s).unwrap();
        assert_eq!(back.kinds["calls"].fn_, 2);
        assert!(s.contains("\"fn\":2"));
    }
}
