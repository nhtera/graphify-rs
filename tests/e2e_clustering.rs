//! E2E tests for community detection / clustering.
//! Tests Leiden (primary) and Louvain (fallback) algorithms,
//! cohesion scoring, oversized splitting, determinism.

mod common;

use graphify_rs::cluster::{cluster_graph, cohesion};
use graphify_rs::cluster::leiden::leiden;
use graphify_rs::cluster::louvain::louvain;
use graphify_rs::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};

fn make_node(id: &str) -> Node {
    Node {
        id: id.to_string(),
        label: id.to_string(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: Default::default(),
    }
}

fn make_edge() -> Edge {
    Edge {
        kind: EdgeKind::Contains,
        confidence: Confidence::Extracted,
        confidence_score: 1.0,
        weight: 1.0,
        source_file: None,
        source_location: None,
    }
}

fn make_weak_edge() -> Edge {
    Edge {
        kind: EdgeKind::References,
        confidence: Confidence::Ambiguous,
        confidence_score: 0.2,
        weight: 0.2,
        source_file: None,
        source_location: None,
    }
}

/// Build a graph with two well-separated clusters connected by a weak bridge.
fn build_two_cluster_graph() -> KnowledgeGraph {
    let mut graph = KnowledgeGraph::new();

    // Cluster A: a1, a2, a3 (fully connected)
    for id in &["a1", "a2", "a3"] {
        graph.add_node(make_node(id));
    }
    graph.add_edge("a1", "a2", make_edge());
    graph.add_edge("a2", "a3", make_edge());
    graph.add_edge("a1", "a3", make_edge());

    // Cluster B: b1, b2, b3 (fully connected)
    for id in &["b1", "b2", "b3"] {
        graph.add_node(make_node(id));
    }
    graph.add_edge("b1", "b2", make_edge());
    graph.add_edge("b2", "b3", make_edge());
    graph.add_edge("b1", "b3", make_edge());

    // Weak bridge between clusters
    graph.add_edge("a3", "b1", make_weak_edge());

    graph
}

#[test]
fn test_cluster_louvain_basic() {
    // Louvain assigns communities to a connected graph with clear structure
    let graph = build_two_cluster_graph();
    let communities = louvain(&graph);

    // All 6 nodes should be assigned
    assert_eq!(communities.len(), 6);

    // Two clusters should be detected (a-group and b-group in different communities)
    let a_comm = communities["a1"];
    let b_comm = communities["b1"];

    // Nodes within the same cluster should share a community
    assert_eq!(communities["a1"], communities["a2"]);
    assert_eq!(communities["a2"], communities["a3"]);
    assert_eq!(communities["b1"], communities["b2"]);
    assert_eq!(communities["b2"], communities["b3"]);

    // The two clusters should be in different communities
    assert_ne!(a_comm, b_comm);
}

#[test]
fn test_cluster_louvain_fallback() {
    // Louvain works as our primary algorithm (no Leiden fallback needed)
    // Deterministic with sorted node order
    let mut graph = KnowledgeGraph::new();
    for id in &["x", "y", "z"] {
        graph.add_node(make_node(id));
    }
    graph.add_edge("x", "y", make_edge());
    graph.add_edge("y", "z", make_edge());
    graph.add_edge("x", "z", make_edge());

    let result = louvain(&graph);
    assert_eq!(result.len(), 3);

    // All in same community (single complete triangle)
    assert_eq!(result["x"], result["y"]);
    assert_eq!(result["y"], result["z"]);
}

#[test]
fn test_cluster_assigns_community_ids() {
    // Every node gets community: Some(u32) after clustering
    // Communities indexed by size descending (largest = 0)
    let mut graph = build_two_cluster_graph();

    let (count, _q) = cluster_graph(&mut graph);

    // Should detect 2 communities
    assert_eq!(count, 2);

    // Every node should have a community assigned
    for id in &["a1", "a2", "a3", "b1", "b2", "b3"] {
        let node = graph.get_node(id).unwrap();
        assert!(
            node.community.is_some(),
            "Node {id} should have a community assigned"
        );
    }

    // Largest community should be 0
    let a1_comm = graph.get_node("a1").unwrap().community.unwrap();
    let b1_comm = graph.get_node("b1").unwrap().community.unwrap();
    // Both clusters have same size (3), so one is 0 and one is 1
    assert!(a1_comm <= 1 && b1_comm <= 1);
    assert_ne!(a1_comm, b1_comm);
}

#[test]
fn test_cluster_cohesion_scores() {
    // cohesion_score: actual_edges / max_possible_edges
    // Range: 0.0 (no edges) to 1.0 (complete subgraph)
    let graph = build_two_cluster_graph();

    // Complete subgraph → 1.0
    let score_a = cohesion::cohesion_score(&graph, &["a1", "a2", "a3"]);
    assert!(
        (score_a - 1.0).abs() < f64::EPSILON,
        "Complete subgraph should have cohesion 1.0, got {score_a}"
    );

    // No edges between these nodes → 0.0
    let score_none = cohesion::cohesion_score(&graph, &["a1", "b2"]);
    assert!(
        (score_none - 0.0).abs() < f64::EPSILON,
        "Nodes with no shared edges should have cohesion 0.0, got {score_none}"
    );

    // Partial: a1-b1 have only the weak bridge via a3→b1
    let score_partial = cohesion::cohesion_score(&graph, &["a1", "a2", "a3", "b1"]);
    // 4 nodes, max edges = 6, actual = 3 (a1-a2, a2-a3, a1-a3) + 1 (a3-b1) = 4
    assert!(
        score_partial > 0.5 && score_partial < 1.0,
        "Partial subgraph should have cohesion between 0.5 and 1.0, got {score_partial}"
    );
}

#[test]
fn test_cluster_oversized_splitting() {
    // Communities > max(10, 25% of total nodes) get split
    // Build a large graph: 20 nodes in one clique, 5 in another
    let mut graph = KnowledgeGraph::new();

    // Create 20 nodes in cluster A
    let a_ids: Vec<String> = (0..20).map(|i| format!("a{i}")).collect();
    for id in &a_ids {
        graph.add_node(make_node(id));
    }
    // Connect first 10 to each other, second 10 to each other
    for i in 0..10 {
        for j in (i + 1)..10 {
            graph.add_edge(&a_ids[i], &a_ids[j], make_edge());
        }
    }
    for i in 10..20 {
        for j in (i + 1)..20 {
            graph.add_edge(&a_ids[i], &a_ids[j], make_edge());
        }
    }
    // Weak bridge between the two halves
    graph.add_edge(&a_ids[0], &a_ids[10], make_weak_edge());

    // Cluster B: 5 nodes fully connected
    let b_ids: Vec<String> = (0..5).map(|i| format!("b{i}")).collect();
    for id in &b_ids {
        graph.add_node(make_node(id));
    }
    for i in 0..5 {
        for j in (i + 1)..5 {
            graph.add_edge(&b_ids[i], &b_ids[j], make_edge());
        }
    }

    let (count, _q) = cluster_graph(&mut graph);

    // Should detect at least 3 communities (A_left, A_right, B)
    // Oversized splitting should break the 20-node cluster into sub-communities
    assert!(
        count >= 3,
        "Expected at least 3 communities after oversized splitting, got {count}"
    );
}

#[test]
fn test_cluster_single_node() {
    // Single isolated node → its own community
    let mut graph = KnowledgeGraph::new();
    graph.add_node(make_node("lonely"));

    let (count, _q) = cluster_graph(&mut graph);
    assert_eq!(count, 1);

    let node = graph.get_node("lonely").unwrap();
    assert_eq!(node.community, Some(0));
}

#[test]
fn test_cluster_disconnected_components() {
    // Disconnected components → separate communities
    let mut graph = KnowledgeGraph::new();

    // Component 1: a-b
    graph.add_node(make_node("a"));
    graph.add_node(make_node("b"));
    graph.add_edge("a", "b", make_edge());

    // Component 2: c-d
    graph.add_node(make_node("c"));
    graph.add_node(make_node("d"));
    graph.add_edge("c", "d", make_edge());

    // Component 3: isolated e
    graph.add_node(make_node("e"));

    let (count, _q) = cluster_graph(&mut graph);

    // At least 3 communities (2 pairs + 1 isolated)
    assert!(
        count >= 3,
        "Expected at least 3 communities for disconnected graph, got {count}"
    );

    // Same component → same community
    let a_comm = graph.get_node("a").unwrap().community.unwrap();
    let b_comm = graph.get_node("b").unwrap().community.unwrap();
    assert_eq!(a_comm, b_comm, "a and b should share community");

    let c_comm = graph.get_node("c").unwrap().community.unwrap();
    let d_comm = graph.get_node("d").unwrap().community.unwrap();
    assert_eq!(c_comm, d_comm, "c and d should share community");

    // Different components → different communities
    assert_ne!(a_comm, c_comm, "a and c should be in different communities");
}

#[test]
fn test_cluster_deterministic() {
    // Same graph → same community assignment across runs
    let build_graph = || {
        let mut g = build_two_cluster_graph();
        cluster_graph(&mut g);
        g
    };

    let g1 = build_graph();
    let g2 = build_graph();

    for id in &["a1", "a2", "a3", "b1", "b2", "b3"] {
        let c1 = g1.get_node(id).unwrap().community;
        let c2 = g2.get_node(id).unwrap().community;
        assert_eq!(c1, c2, "Node {id} should have same community across runs");
    }
}

// ── Leiden-specific tests ──

#[test]
fn test_leiden_basic_two_clusters() {
    // Leiden should detect two distinct communities connected by weak bridge
    let graph = build_two_cluster_graph();
    let communities = leiden(&graph);

    assert_eq!(communities.len(), 6);

    // Nodes within same cluster share community
    assert_eq!(communities["a1"], communities["a2"]);
    assert_eq!(communities["a2"], communities["a3"]);
    assert_eq!(communities["b1"], communities["b2"]);
    assert_eq!(communities["b2"], communities["b3"]);

    // Two clusters in different communities
    assert_ne!(communities["a1"], communities["b1"]);
}

#[test]
fn test_leiden_deterministic() {
    // Leiden must be deterministic (sorted node order)
    let graph = build_two_cluster_graph();
    let r1 = leiden(&graph);
    let r2 = leiden(&graph);
    assert_eq!(r1, r2);
}

#[test]
fn test_leiden_single_clique() {
    // All nodes in one fully-connected clique → one community
    let mut graph = KnowledgeGraph::new();
    for id in &["x", "y", "z"] {
        graph.add_node(make_node(id));
    }
    graph.add_edge("x", "y", make_edge());
    graph.add_edge("y", "z", make_edge());
    graph.add_edge("x", "z", make_edge());

    let result = leiden(&graph);
    assert_eq!(result.len(), 3);
    assert_eq!(result["x"], result["y"]);
    assert_eq!(result["y"], result["z"]);
}

#[test]
fn test_leiden_empty_graph() {
    let graph = KnowledgeGraph::new();
    let result = leiden(&graph);
    assert!(result.is_empty());
}

#[test]
fn test_leiden_disconnected() {
    // Disconnected nodes → separate communities
    let mut graph = KnowledgeGraph::new();
    graph.add_node(make_node("a"));
    graph.add_node(make_node("b"));
    let result = leiden(&graph);
    assert_eq!(result.len(), 2);
    assert_ne!(result["a"], result["b"]);
}

#[test]
fn test_leiden_used_as_primary_in_cluster_graph() {
    // cluster_graph() should use Leiden when it produces >= Louvain modularity
    let mut graph = build_two_cluster_graph();
    let (count, q) = cluster_graph(&mut graph);

    assert!(count >= 2, "Expected at least 2 communities, got {count}");
    assert!(q > 0.0, "Modularity should be positive for separated clusters, got {q}");

    // Verify all nodes have community assigned
    for id in &["a1", "a2", "a3", "b1", "b2", "b3"] {
        assert!(
            graph.get_node(id).unwrap().community.is_some(),
            "Node {id} should have community"
        );
    }
}

// ── Merge tiny communities tests ──

#[test]
fn test_cluster_merge_tiny_communities() {
    // A leaf pair (size 2) connected to a clique (size 5) should merge into
    // the clique's community, since MIN_MERGE_SIZE = 3.
    let mut graph = KnowledgeGraph::new();

    // Clique A: 5 nodes fully connected
    for i in 0..5 {
        graph.add_node(make_node(&format!("a{i}")));
    }
    for i in 0..5 {
        for j in (i + 1)..5 {
            graph.add_edge(&format!("a{i}"), &format!("a{j}"), make_edge());
        }
    }

    // Clique B: 5 nodes fully connected
    for i in 0..5 {
        graph.add_node(make_node(&format!("b{i}")));
    }
    for i in 0..5 {
        for j in (i + 1)..5 {
            graph.add_edge(&format!("b{i}"), &format!("b{j}"), make_edge());
        }
    }

    // Leaf pair: d0-d1, connected to clique A via d0→a0
    graph.add_node(make_node("d0"));
    graph.add_node(make_node("d1"));
    graph.add_edge("d0", "d1", make_edge());
    graph.add_edge("d0", "a0", make_edge());

    let (count, _q) = cluster_graph(&mut graph);

    // Leaf pair should merge into clique A's community → expect 2 communities (A+pair, B)
    assert_eq!(
        count, 2,
        "Expected 2 communities (leaf pair merged into clique A), got {count}"
    );

    // d0 and d1 should be in same community as a0
    let a0_comm = graph.get_node("a0").unwrap().community.unwrap();
    let d0_comm = graph.get_node("d0").unwrap().community.unwrap();
    let d1_comm = graph.get_node("d1").unwrap().community.unwrap();
    assert_eq!(d0_comm, a0_comm, "d0 should merge into clique A's community");
    assert_eq!(d1_comm, a0_comm, "d1 should merge into clique A's community");
}

#[test]
fn test_cluster_merge_preserves_isolated() {
    // A fully isolated pair (no external edges) should NOT be merged — stays separate.
    let mut graph = KnowledgeGraph::new();

    // Clique: 5 nodes fully connected
    for i in 0..5 {
        graph.add_node(make_node(&format!("c{i}")));
    }
    for i in 0..5 {
        for j in (i + 1)..5 {
            graph.add_edge(&format!("c{i}"), &format!("c{j}"), make_edge());
        }
    }

    // Isolated pair: no external edges
    graph.add_node(make_node("iso0"));
    graph.add_node(make_node("iso1"));
    graph.add_edge("iso0", "iso1", make_edge());

    let (count, _q) = cluster_graph(&mut graph);

    // Isolated pair has no external edges → stays as its own community
    assert!(
        count >= 2,
        "Expected at least 2 communities (clique + isolated pair), got {count}"
    );

    let iso0_comm = graph.get_node("iso0").unwrap().community.unwrap();
    let iso1_comm = graph.get_node("iso1").unwrap().community.unwrap();
    assert_eq!(iso0_comm, iso1_comm, "Isolated pair should share community");

    let c0_comm = graph.get_node("c0").unwrap().community.unwrap();
    assert_ne!(
        iso0_comm, c0_comm,
        "Isolated pair should NOT merge into the clique"
    );
}

#[test]
fn test_cluster_merge_deterministic() {
    // Merging must be deterministic — same graph → same result across runs.
    let build = || {
        let mut graph = KnowledgeGraph::new();

        // Clique: 5 nodes
        for i in 0..5 {
            graph.add_node(make_node(&format!("n{i}")));
        }
        for i in 0..5 {
            for j in (i + 1)..5 {
                graph.add_edge(&format!("n{i}"), &format!("n{j}"), make_edge());
            }
        }

        // Two leaf pairs attached to the clique
        graph.add_node(make_node("p0"));
        graph.add_node(make_node("p1"));
        graph.add_edge("p0", "p1", make_edge());
        graph.add_edge("p0", "n0", make_edge());

        graph.add_node(make_node("q0"));
        graph.add_node(make_node("q1"));
        graph.add_edge("q0", "q1", make_edge());
        graph.add_edge("q0", "n3", make_edge());

        cluster_graph(&mut graph);
        graph
    };

    let g1 = build();
    let g2 = build();

    for id in &["n0", "n1", "n2", "n3", "n4", "p0", "p1", "q0", "q1"] {
        let c1 = g1.get_node(id).unwrap().community;
        let c2 = g2.get_node(id).unwrap().community;
        assert_eq!(c1, c2, "Node {id} should have same community across runs");
    }
}
