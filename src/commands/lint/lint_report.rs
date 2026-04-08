//! Lint report output — structured [ERROR]/[WARN]/[INFO] lines + health score.

use crate::graph::KnowledgeGraph;
use std::collections::HashSet;

use super::{LintIssue, Severity};

/// Print the lint report to stdout.
pub fn print_report(graph: &KnowledgeGraph, issues: &[LintIssue]) {
    println!("Graph Health Check");
    println!("==================");

    for issue in issues {
        let tag = match issue.severity {
            Severity::Error => "[ERROR]",
            Severity::Warn => "[WARN] ",
        };
        println!("{tag} {}", issue.message);
    }

    // Summary stats.
    let communities: HashSet<u32> = graph
        .inner()
        .node_weights()
        .filter_map(|n| n.community)
        .collect();

    println!(
        "[INFO]  Graph: {} nodes, {} edges, {} communities",
        graph.node_count(),
        graph.edge_count(),
        communities.len()
    );

    let score = health_score(issues);
    println!("\nHealth Score: {score}/100");
}

/// Calculate health score: 100 minus penalties per issue severity.
fn health_score(issues: &[LintIssue]) -> u32 {
    let mut score = 100u32;
    for issue in issues {
        match issue.severity {
            Severity::Error => score = score.saturating_sub(20),
            Severity::Warn => score = score.saturating_sub(5),
        }
    }
    score
}
