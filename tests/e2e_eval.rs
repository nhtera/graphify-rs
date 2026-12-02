//! E2E tests for `graphify-rs eval` using the multi-language fixture and a
//! hand-written expected-edges file (no SCIP indexers needed).

mod common;

use assert_cmd::Command;
use predicates::prelude::*;
use std::path::PathBuf;
use tempfile::TempDir;

fn cmd() -> Command {
    Command::cargo_bin(common::bin_name()).expect("binary exists")
}

fn fixture() -> PathBuf {
    common::fixtures_dir().join("eval_project")
}

/// Build the fixture into a temp dir; returns (guard, output dir).
fn build_fixture() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let out = dir.path().join("out");
    cmd()
        .args([
            "build",
            fixture().to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
            "--no-viz",
            "--force",
        ])
        .assert()
        .success();
    (dir, out)
}

fn eval_cmd(out: &std::path::Path) -> Command {
    let mut c = cmd();
    c.args([
        "eval",
        "--graph-dir",
        out.to_str().unwrap(),
        "--expected",
        fixture().join("expected_edges.json").to_str().unwrap(),
    ]);
    c
}

#[test]
fn test_eval_expected_reports_sections() {
    let (_dir, out) = build_fixture();
    eval_cmd(&out)
        .assert()
        .success()
        .stdout(predicate::str::contains("Edge kinds"))
        .stdout(predicate::str::contains("calls"))
        .stdout(predicate::str::contains("imports_from"))
        .stdout(predicate::str::contains("confidence:EXTRACTED"))
        .stdout(predicate::str::contains("scope:same_file"))
        .stdout(predicate::str::contains("scope:cross_file"))
        .stdout(predicate::str::contains("lang:py"))
        .stdout(predicate::str::contains("Top false-negative callee names"));
}

#[test]
fn test_eval_json_and_baseline_gate() {
    let (dir, out) = build_fixture();
    let report = dir.path().join("report.json");
    eval_cmd(&out)
        .args(["--json", report.to_str().unwrap()])
        .assert()
        .success();

    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    assert!(v["kinds"]["calls"]["precision"].is_number());
    assert!(v["kinds"]["imports_from"]["recall"].is_number());
    assert!(v["calls_breakdown"].is_object());

    // Same run as its own baseline passes.
    eval_cmd(&out)
        .args(["--baseline", report.to_str().unwrap(), "--max-drop", "0.02"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Baseline gate: OK"));

    // A baseline that demands more than is achievable fails.
    let mut degraded = v.clone();
    for kind in ["calls", "imports_from"] {
        degraded["kinds"][kind]["precision"] = serde_json::json!(2.0);
        degraded["kinds"][kind]["recall"] = serde_json::json!(2.0);
    }
    let bad = dir.path().join("bad_baseline.json");
    std::fs::write(&bad, degraded.to_string()).unwrap();
    eval_cmd(&out)
        .args(["--baseline", bad.to_str().unwrap(), "--max-drop", "0.02"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("REGRESSION"));
}

/// CI regression gate: the fixture must not drop more than 2 points of
/// precision or recall against the committed baseline. Regenerate the
/// baseline (`eval --json tests/fixtures/eval_project/baseline.json`) when a
/// change intentionally moves the numbers.
#[test]
fn test_eval_committed_baseline_gate() {
    let (_dir, out) = build_fixture();
    eval_cmd(&out)
        .args([
            "--baseline",
            fixture().join("baseline.json").to_str().unwrap(),
            "--max-drop",
            "0.02",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Baseline gate: OK"));
}

#[test]
fn test_eval_requires_reference() {
    cmd().args(["eval"]).assert().failure();
}

#[test]
fn test_eval_missing_graph_fails() {
    let dir = TempDir::new().unwrap();
    eval_cmd(dir.path()).assert().failure();
}

/// `--json X --baseline X` must gate against the old contents of X, not the
/// freshly written report (finding: report overwrote the baseline first).
#[test]
fn test_eval_same_json_and_baseline_gates_against_old_file() {
    let (dir, out) = build_fixture();
    let report = dir.path().join("report.json");
    eval_cmd(&out)
        .args(["--json", report.to_str().unwrap()])
        .assert()
        .success();
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    v["kinds"]["calls"]["precision"] = serde_json::json!(2.0);
    let degraded = v.to_string();
    std::fs::write(&report, &degraded).unwrap();

    eval_cmd(&out)
        .args([
            "--json",
            report.to_str().unwrap(),
            "--baseline",
            report.to_str().unwrap(),
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("REGRESSION"));
    // A failed gate must not replace the baseline.
    assert_eq!(std::fs::read_to_string(&report).unwrap(), degraded);
}

#[test]
fn test_eval_baseline_reference_mismatch_fails() {
    let (dir, out) = build_fixture();
    let report = dir.path().join("report.json");
    eval_cmd(&out)
        .args(["--json", report.to_str().unwrap()])
        .assert()
        .success();
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    v["reference"] = serde_json::json!("scip");
    std::fs::write(&report, v.to_string()).unwrap();
    eval_cmd(&out)
        .args(["--baseline", report.to_str().unwrap()])
        .assert()
        .failure()
        .stderr(predicate::str::contains("reference"));
}

#[test]
fn test_eval_rejects_invalid_max_drop_and_sample() {
    let (_dir, out) = build_fixture();
    for bad in ["nan", "-0.1", "1.5", "inf"] {
        eval_cmd(&out).args(["--max-drop", bad]).assert().failure();
    }
    // --sample needs --scip.
    eval_cmd(&out).args(["--sample", "10"]).assert().failure();
    cmd()
        .args(["eval", "--scip", "missing.scip", "--sample", "0"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("sample"));
}
