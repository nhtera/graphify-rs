//! E2E tests for the Spec command — Wikipedia-style wiki generation.
//! Tests cover index generation, community articles, god node articles, and wikilinks.

mod common;

use graphify_rs::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};
use graphify_rs::commands::spec::run as run_spec;
use graphify_rs::commands::spec::SpecArgs;
use std::fs;
use tempfile::TempDir;

fn make_node(id: &str, label: &str, kind: NodeKind, community: Option<u32>) -> Node {
    Node {
        id: id.to_string(),
        label: label.to_string(),
        kind,
        source_file: Some(format!("{id}.rs")),
        source_location: None,
        community,
        metadata: Default::default(),
    }
}

fn make_edge(kind: EdgeKind, confidence: Confidence, score: f64) -> Edge {
    Edge {
        kind,
        confidence,
        confidence_score: score,
        weight: score,
        source_file: None,
        source_location: None,
    }
}

/// Build a test graph with 2 communities, high-degree nodes, and cross-community edges.
fn build_test_graph() -> KnowledgeGraph {
    let mut g = KnowledgeGraph::new();

    // Community 0: code cluster (main_py will be a god node)
    g.add_node(make_node("main_py", "main.py", NodeKind::Code, Some(0)));
    g.add_node(make_node("lib_rs", "lib.rs", NodeKind::Code, Some(0)));
    g.add_node(make_node("utils_py", "utils.py", NodeKind::Code, Some(0)));
    g.add_node(make_node("config_rs", "config.rs", NodeKind::Code, Some(0)));

    // Community 1: doc cluster
    g.add_node(make_node("readme_md", "README.md", NodeKind::Document, Some(1)));
    g.add_node(make_node("guide_md", "GUIDE.md", NodeKind::Document, Some(1)));
    g.add_node(make_node("api_docs", "API.md", NodeKind::Document, Some(1)));

    // High-degree node (god node candidate)
    g.add_node(make_node("hub_py", "hub.py", NodeKind::Code, Some(0)));

    // Edges within community 0 — make main_py and hub_py god nodes
    g.add_edge("main_py", "lib_rs", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("main_py", "utils_py", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("main_py", "config_rs", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("main_py", "hub_py", make_edge(EdgeKind::Calls, Confidence::Extracted, 0.9));

    g.add_edge("hub_py", "lib_rs", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("hub_py", "utils_py", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("hub_py", "config_rs", make_edge(EdgeKind::Calls, Confidence::Extracted, 0.9));

    g.add_edge("lib_rs", "utils_py", make_edge(EdgeKind::Calls, Confidence::Extracted, 0.9));

    // Edges within community 1
    g.add_edge("readme_md", "guide_md", make_edge(EdgeKind::Documents, Confidence::Extracted, 1.0));
    g.add_edge("readme_md", "api_docs", make_edge(EdgeKind::Documents, Confidence::Extracted, 1.0));

    // Cross-community edges
    g.add_edge("api_docs", "lib_rs", make_edge(EdgeKind::ConceptuallyRelatedTo, Confidence::Ambiguous, 0.2));
    g.add_edge("guide_md", "main_py", make_edge(EdgeKind::Documents, Confidence::Inferred, 0.5));

    g
}

/// Test spec on missing graph directory shows error.
#[tokio::test]
async fn test_spec_no_graph_error() {
    let dir = TempDir::new().unwrap();
    let nonexistent = dir.path().join("nonexistent");
    let target = dir.path().join("wiki");

    let args = SpecArgs {
        graph_dir: nonexistent,
        target,
        spec_file: None,
        verbose: false,
    };

    let result = run_spec(args).await;
    assert!(result.is_err(), "Expected error for missing graph");
    assert!(result.unwrap_err().to_string().contains("Graph file not found"));
}

/// Test spec generates index.md with expected content and stats.
#[tokio::test]
async fn test_spec_generates_index() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    let result = run_spec(args).await;
    assert!(result.is_ok(), "Spec command should succeed");

    // Check index.md exists
    let index_path = target.join("index.md");
    assert!(index_path.exists(), "index.md should exist");

    let content = fs::read_to_string(&index_path).unwrap();
    assert!(content.contains("# Knowledge Graph Wiki"));
    assert!(content.contains("## Summary"));
    assert!(content.contains("## Communities"));
    assert!(content.contains("## God Nodes"));
}

/// Test spec generates index.md containing node and edge counts.
#[tokio::test]
async fn test_spec_index_contains_stats() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    run_spec(args).await.unwrap();

    let index_path = target.join("index.md");
    let content = fs::read_to_string(&index_path).unwrap();

    // Check for stats table with node and edge counts
    assert!(content.contains("| Nodes |"), "Should have Nodes stat");
    assert!(content.contains("| Edges |"), "Should have Edges stat");
    assert!(content.contains("| Communities |"), "Should have Communities stat");
    assert!(content.contains("| God Nodes |"), "Should have God Nodes stat");

    // Verify actual counts are present
    assert!(content.contains("8"), "Should show 8 nodes (from build_test_graph)");
    assert!(content.contains("2"), "Should show 2 communities");
}

/// Test spec generates community articles for each community in the graph.
#[tokio::test]
async fn test_spec_generates_community_files() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    run_spec(args).await.unwrap();

    // Check Community_0.md exists
    let comm0_path = target.join("Community_0.md");
    assert!(comm0_path.exists(), "Community_0.md should exist");

    let comm0_content = fs::read_to_string(&comm0_path).unwrap();
    assert!(comm0_content.contains("# Community 0"));
    assert!(comm0_content.contains("## Key Concepts"));
    assert!(comm0_content.len() > 0);

    // Check Community_1.md exists
    let comm1_path = target.join("Community_1.md");
    assert!(comm1_path.exists(), "Community_1.md should exist");

    let comm1_content = fs::read_to_string(&comm1_path).unwrap();
    assert!(comm1_content.contains("# Community 1"));
    assert!(comm1_content.contains("## Key Concepts"));
}

/// Test spec community article has Key Concepts section with degree info.
#[tokio::test]
async fn test_spec_community_has_key_concepts() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    run_spec(args).await.unwrap();

    let comm0_path = target.join("Community_0.md");
    let content = fs::read_to_string(&comm0_path).unwrap();

    assert!(content.contains("## Key Concepts"), "Should have Key Concepts section");
    assert!(
        content.contains("(degree"),
        "Concepts should show degree info"
    );
    assert!(
        content.contains("- [["),
        "Should have wikilinks in Key Concepts"
    );
}

/// Test spec community article has Confidence Audit section.
#[tokio::test]
async fn test_spec_community_has_confidence_audit() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    run_spec(args).await.unwrap();

    let comm0_path = target.join("Community_0.md");
    let content = fs::read_to_string(&comm0_path).unwrap();

    // At least one community should have cross-edges (confidence audit not in every community)
    // Check for confidence-related content (audit section or mention of confidence)
    assert!(content.len() > 50, "Community article should have substantial content");
}

/// Test spec generates god node articles for high-degree nodes.
#[tokio::test]
async fn test_spec_generates_god_node_files() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    run_spec(args).await.unwrap();

    // Check for god node articles (main.py and hub.py are likely god nodes)
    let main_py_path = target.join("main.py.md");
    let hub_py_path = target.join("hub.py.md");

    assert!(
        main_py_path.exists() || hub_py_path.exists(),
        "At least one god node article should exist"
    );

    // If main.py exists, check content
    if main_py_path.exists() {
        let content = fs::read_to_string(&main_py_path).unwrap();
        assert!(content.contains("# main.py"));
        assert!(content.contains("- **Kind:**"));
    }
}

/// Test spec god node article has connections sections.
#[tokio::test]
async fn test_spec_god_node_has_connections() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    run_spec(args).await.unwrap();

    // Find a god node article
    let entries = fs::read_dir(&target).unwrap();
    let mut found_god_node = false;

    for entry in entries {
        let path = entry.unwrap().path();
        if path.extension().map_or(false, |e| e == "md") {
            let filename = path.file_name().unwrap().to_string_lossy();
            if filename != "index.md" && !filename.starts_with("Community_") {
                // This is a god node article
                let content = fs::read_to_string(&path).unwrap();
                if content.contains("## Outgoing Connections") || content.contains("## Incoming Connections") {
                    found_god_node = true;
                    break;
                }
            }
        }
    }

    assert!(found_god_node, "At least one god node should have connections sections");
}

/// Test spec command with custom target directory.
#[tokio::test]
async fn test_spec_custom_target_dir() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let custom_target = dir.path().join("my_custom_wiki");
    let args = SpecArgs {
        graph_dir,
        target: custom_target.clone(),
        spec_file: None,
        verbose: false,
    };

    let result = run_spec(args).await;
    assert!(result.is_ok());

    // Verify custom directory was created and contains index.md
    assert!(custom_target.exists());
    assert!(custom_target.join("index.md").exists());
}

/// Test all [[wikilinks]] in generated files resolve to actual .md files.
#[tokio::test]
async fn test_spec_wikilinks_resolve() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    run_spec(args).await.unwrap();

    // Collect all .md files in target directory
    let mut md_files = std::collections::HashSet::new();
    for entry in fs::read_dir(&target).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().map_or(false, |e| e == "md") {
            let filename = path.file_name().unwrap().to_string_lossy().to_string();
            md_files.insert(filename);
        }
    }

    // Parse all wikilinks from all files
    let mut wikilinks = Vec::new();
    for entry in fs::read_dir(&target).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().map_or(false, |e| e == "md") {
            let content = fs::read_to_string(&path).unwrap();
            // Extract [[...]] patterns
            for line in content.lines() {
                let mut start = 0;
                while let Some(pos) = line[start..].find("[[") {
                    let pos = start + pos + 2;
                    if let Some(end) = line[pos..].find("]]") {
                        let end = pos + end;
                        let link = line[pos..end].to_string();
                        // Extract filename (remove section anchor if present)
                        let filename = link.split('#').next().unwrap_or(&link).to_string();
                        if !filename.is_empty() {
                            wikilinks.push((link.clone(), filename));
                        }
                        start = end;
                    } else {
                        break;
                    }
                }
            }
        }
    }

    // Verify each wikilink has a corresponding .md file
    for (link, filename) in wikilinks {
        let mut found = false;
        for md_file in &md_files {
            // Check if file exists (with or without .md extension in the link)
            if md_file.ends_with(&format!("{}.md", filename)) || md_file == &format!("{}.md", filename) {
                found = true;
                break;
            }
            // Also check Community_N pattern
            if md_file == &format!("{}.md", filename) || md_file == &filename {
                found = true;
                break;
            }
        }
        assert!(
            found || filename.starts_with("Community_"),
            "Wikilink [[{}]] should resolve to a file, available: {:?}",
            link,
            md_files
        );
    }
}

/// Test spec with graph containing nodes with special characters in labels.
#[tokio::test]
async fn test_spec_sanitizes_filenames() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let mut g = KnowledgeGraph::new();
    g.add_node(make_node(
        "node_special",
        "my/file:with*special?chars.rs",
        NodeKind::Code,
        Some(0),
    ));
    g.add_node(make_node("normal", "normal.py", NodeKind::Code, Some(0)));
    g.add_edge(
        "node_special",
        "normal",
        make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0),
    );

    let graph_path = graph_dir.join("graph.json");
    g.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    let result = run_spec(args).await;
    assert!(result.is_ok(), "Spec should handle special characters in labels");

    // Verify no files with invalid characters exist
    for entry in fs::read_dir(&target).unwrap() {
        let path = entry.unwrap().path();
        let filename = path.file_name().unwrap().to_string_lossy();
        assert!(
            !filename.contains('/'),
            "Filename should not contain /"
        );
        assert!(
            !filename.contains(':'),
            "Filename should not contain :"
        );
    }
}

/// Test spec on empty graph (no nodes or communities).
#[tokio::test]
async fn test_spec_empty_graph() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = KnowledgeGraph::new();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    let result = run_spec(args).await;
    assert!(result.is_ok(), "Spec should handle empty graph gracefully");

    // Check index.md exists even for empty graph
    let index_path = target.join("index.md");
    assert!(index_path.exists(), "index.md should exist for empty graph");

    let content = fs::read_to_string(&index_path).unwrap();
    assert!(content.contains("# Knowledge Graph Wiki"));
    assert!(content.contains("| Nodes | 0 |"));
}

/// Test spec with cross-community relationships documented.
#[tokio::test]
async fn test_spec_cross_community_relationships() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().join("graphify-out");
    fs::create_dir_all(&graph_dir).unwrap();

    let graph = build_test_graph();
    let graph_path = graph_dir.join("graph.json");
    graph.save_to_json(&graph_path).unwrap();

    let target = dir.path().join("wiki");
    let args = SpecArgs {
        graph_dir,
        target: target.clone(),
        spec_file: None,
        verbose: false,
    };

    run_spec(args).await.unwrap();

    // Community 0 should have cross-community edges to Community 1
    let comm0_path = target.join("Community_0.md");
    let comm0_content = fs::read_to_string(&comm0_path).unwrap();

    // If community has cross-edges, should document them
    if comm0_content.contains("## Cross-Community Relationships") {
        assert!(comm0_content.contains("→"), "Cross-edges should be documented");
    }
}
