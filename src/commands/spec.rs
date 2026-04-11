//! Spec command — generate a Wikipedia-style wiki from the knowledge graph.
//!
//! Produces an Obsidian-compatible vault with:
//! - `index.md` — summary stats, community table, god node list
//! - `Community_N.md` — per-community articles with key concepts, cross-edges, confidence audit
//! - `<NodeLabel>.md` — per god-node articles with connections grouped by relation type

use std::collections::HashMap;
use std::path::PathBuf;

use tracing::info;

use crate::graph::KnowledgeGraph;
use crate::report::god_nodes::find_god_nodes;

use super::spec_community::write_community_article;
use super::spec_god_node::write_god_node_article;
use super::spec_index::write_index;

/// Max god nodes to generate articles for.
const GOD_NODE_LIMIT: usize = 10;

/// Arguments for the `spec` subcommand.
#[derive(clap::Args, Debug)]
pub struct SpecArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Target wiki directory
    #[arg(short, long, default_value = "./graphify-out/wiki")]
    pub target: PathBuf,

    /// Path to SPEC file defining wiki structure
    #[arg(long)]
    pub spec_file: Option<PathBuf>,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

/// Run the spec command — load graph, compute communities/god nodes, write wiki files.
pub async fn run(args: SpecArgs) -> anyhow::Result<()> {
    let graph_path = args.graph_dir.join("graph.json");
    anyhow::ensure!(
        graph_path.exists(),
        "Graph file not found: {}",
        graph_path.display()
    );

    info!("Loading graph from {}", graph_path.display());
    let graph = KnowledgeGraph::load_from_json(&graph_path)?;
    info!(
        "Loaded {} nodes, {} edges",
        graph.node_count(),
        graph.edge_count()
    );

    // Create output directory.
    std::fs::create_dir_all(&args.target)?;

    // Group nodes by community.
    let communities = group_by_community(&graph);
    info!("Found {} communities", communities.len());

    // Detect god nodes (top N by degree, filtering structural-only hubs).
    let god_nodes = find_god_nodes(&graph, GOD_NODE_LIMIT);
    let god_node_ids: Vec<String> = god_nodes.iter().map(|g| g.id.clone()).collect();
    info!("Detected {} god nodes", god_node_ids.len());

    // Generate index.md.
    write_index(&args.target, &graph, &communities, &god_node_ids)?;
    info!("Wrote index.md");

    // Generate community articles.
    let mut sorted_comms: Vec<u32> = communities.keys().copied().collect();
    sorted_comms.sort();
    for comm_id in &sorted_comms {
        let members = &communities[comm_id];
        write_community_article(&args.target, *comm_id, members, &graph)?;
    }
    info!("Wrote {} community articles", sorted_comms.len());

    // Generate god node articles.
    for id in &god_node_ids {
        write_god_node_article(&args.target, id, &graph)?;
    }
    info!("Wrote {} god node articles", god_node_ids.len());

    let total_files = 1 + sorted_comms.len() + god_node_ids.len();
    println!(
        "✓ Wiki generated: {} files in {}",
        total_files,
        args.target.display()
    );

    Ok(())
}

/// Group all nodes by their community ID. Unclustered nodes are excluded.
fn group_by_community(graph: &KnowledgeGraph) -> HashMap<u32, Vec<String>> {
    let mut communities: HashMap<u32, Vec<String>> = HashMap::new();
    for id in graph.node_ids() {
        if let Some(node) = graph.get_node(id) {
            if let Some(comm) = node.community {
                communities.entry(comm).or_default().push(id.to_string());
            }
        }
    }
    communities
}

/// Sanitize a string for use as a filename — replace problematic characters.
pub fn sanitize_filename(s: &str) -> String {
    s.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
}
