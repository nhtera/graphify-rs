//! SVG export — generates DOT format and shells out to `graphviz dot`.

use crate::graph::KnowledgeGraph;
use std::io::Write;
use std::path::Path;
use std::process::Command;

/// Export graph as SVG via graphviz `dot`.
/// Falls back with a clear error if `dot` is not installed.
pub fn export(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    let dot = generate_dot(graph);

    // Try to run `dot -Tsvg`
    let result = Command::new("dot")
        .args(["-Tsvg"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();

    let mut child = match result {
        Ok(child) => child,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            anyhow::bail!(
                "Graphviz 'dot' not found. Install: brew install graphviz (macOS) \
                 or apt install graphviz (Linux)"
            );
        }
        Err(e) => return Err(e.into()),
    };

    // Write DOT to stdin
    if let Some(ref mut stdin) = child.stdin {
        stdin.write_all(dot.as_bytes())?;
    }
    // Must drop stdin before waiting
    drop(child.stdin.take());

    let output_result = child.wait_with_output()?;

    if !output_result.status.success() {
        let stderr = String::from_utf8_lossy(&output_result.stderr);
        anyhow::bail!("graphviz dot failed: {stderr}");
    }

    std::fs::write(output, &output_result.stdout)?;
    Ok(())
}

/// Generate DOT format string from the graph.
fn generate_dot(graph: &KnowledgeGraph) -> String {
    let mut dot = String::from("digraph G {\n");
    dot.push_str("  rankdir=LR;\n");
    dot.push_str("  node [shape=ellipse, style=filled, fillcolor=\"#e8e8e8\"];\n\n");

    let mut ids: Vec<&str> = graph.node_ids();
    ids.sort();

    for id in &ids {
        let node = graph.get_node(id).unwrap();
        let label = escape_dot(&node.label);
        let id_esc = escape_dot(id);
        dot.push_str(&format!("  \"{id_esc}\" [label=\"{label}\"];\n"));
    }

    dot.push('\n');

    for (src, tgt, edge) in graph.edges() {
        let label = format!("{:?}", edge.kind);
        let src_esc = escape_dot(src);
        let tgt_esc = escape_dot(tgt);
        dot.push_str(&format!(
            "  \"{src_esc}\" -> \"{tgt_esc}\" [label=\"{label}\"];\n"
        ));
    }

    dot.push_str("}\n");
    dot
}

/// Escape special characters for DOT labels.
fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}
