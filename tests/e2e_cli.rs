//! E2E tests for CLI parsing, help flags, and error cases.

mod common;

use assert_cmd::Command;
use predicates::prelude::*;

fn cmd() -> Command {
    Command::cargo_bin(common::bin_name()).expect("binary exists")
}

#[test]
fn test_cli_help_flag() {
    cmd()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("graphify-rs"))
        .stdout(predicate::str::contains("Usage"));
}

#[test]
fn test_cli_version_flag() {
    cmd()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("0.1.0"));
}

#[test]
fn test_cli_no_args_shows_error() {
    // No subcommand should produce an error with usage hint
    cmd()
        .assert()
        .failure()
        .stderr(predicate::str::contains("Usage"));
}

#[test]
fn test_cli_unknown_command() {
    cmd()
        .arg("nonexistent")
        .assert()
        .failure()
        .stderr(predicate::str::contains("error"));
}

#[test]
fn test_cli_build_help() {
    cmd()
        .args(["build", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Build knowledge graph"));
}

#[test]
fn test_cli_add_help() {
    cmd()
        .args(["add", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Add"));
}

#[test]
fn test_cli_query_help() {
    cmd()
        .args(["query", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Query"));
}

#[test]
fn test_cli_report_help() {
    cmd()
        .args(["report", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("GRAPH_REPORT"));
}

#[test]
fn test_cli_export_help() {
    cmd()
        .args(["export", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Export"));
}

#[test]
fn test_cli_lint_help() {
    cmd()
        .args(["lint", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("health"));
}

#[test]
fn test_cli_watch_help() {
    cmd()
        .args(["watch", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Watch"));
}

#[test]
fn test_cli_spec_help() {
    cmd()
        .args(["spec", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("wiki"));
}

#[test]
fn test_cli_query_missing_question() {
    // `query` requires a positional QUESTION argument
    cmd().arg("query").assert().failure();
}

#[test]
fn test_cli_build_accepts_path() {
    cmd()
        .args(["build", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("PATH"));
}
