//! GraphML export — valid XML importable by Gephi/yEd/Cytoscape.

use crate::graph::KnowledgeGraph;
use std::io::Write;
use std::path::Path;

/// Export graph as GraphML XML.
pub fn export(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    let mut buf = std::io::BufWriter::new(std::fs::File::create(output)?);

    // XML header
    writeln!(buf, r#"<?xml version="1.0" encoding="UTF-8"?>"#)?;
    writeln!(
        buf,
        r#"<graphml xmlns="http://graphml.graphdrawing.org/graphml""#
    )?;
    writeln!(
        buf,
        r#"         xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#
    )?;
    writeln!(
        buf,
        r#"         xsi:schemaLocation="http://graphml.graphdrawing.org/graphml">"#
    )?;

    // Key definitions for node attributes
    writeln!(
        buf,
        r#"  <key id="label" for="node" attr.name="label" attr.type="string"/>"#
    )?;
    writeln!(
        buf,
        r#"  <key id="kind" for="node" attr.name="kind" attr.type="string"/>"#
    )?;
    writeln!(
        buf,
        r#"  <key id="community" for="node" attr.name="community" attr.type="int"/>"#
    )?;
    writeln!(
        buf,
        r#"  <key id="source_file" for="node" attr.name="source_file" attr.type="string"/>"#
    )?;

    // Key definitions for edge attributes
    writeln!(
        buf,
        r#"  <key id="edge_kind" for="edge" attr.name="kind" attr.type="string"/>"#
    )?;
    writeln!(
        buf,
        r#"  <key id="confidence" for="edge" attr.name="confidence" attr.type="string"/>"#
    )?;
    writeln!(
        buf,
        r#"  <key id="confidence_score" for="edge" attr.name="confidence_score" attr.type="double"/>"#
    )?;

    writeln!(buf, r#"  <graph edgedefault="directed">"#)?;

    // Nodes
    let mut ids: Vec<&str> = graph.node_ids();
    ids.sort();

    for id in &ids {
        let node = graph.get_node(id).unwrap();
        writeln!(buf, r#"    <node id="{}">"#, xml_escape(id))?;
        writeln!(
            buf,
            r#"      <data key="label">{}</data>"#,
            xml_escape(&node.label)
        )?;
        writeln!(
            buf,
            r#"      <data key="kind">{:?}</data>"#,
            node.kind
        )?;
        if let Some(c) = node.community {
            writeln!(buf, r#"      <data key="community">{c}</data>"#)?;
        }
        if let Some(ref sf) = node.source_file {
            writeln!(
                buf,
                r#"      <data key="source_file">{}</data>"#,
                xml_escape(sf)
            )?;
        }
        writeln!(buf, "    </node>")?;
    }

    // Edges
    for (edge_idx, (src, tgt, edge)) in graph.edges().into_iter().enumerate() {
        writeln!(
            buf,
            r#"    <edge id="e{edge_idx}" source="{}" target="{}">"#,
            xml_escape(src),
            xml_escape(tgt),
        )?;
        writeln!(
            buf,
            r#"      <data key="edge_kind">{:?}</data>"#,
            edge.kind
        )?;
        writeln!(
            buf,
            r#"      <data key="confidence">{:?}</data>"#,
            edge.confidence
        )?;
        writeln!(
            buf,
            r#"      <data key="confidence_score">{}</data>"#,
            edge.confidence_score
        )?;
        writeln!(buf, "    </edge>")?;
    }

    writeln!(buf, "  </graph>")?;
    writeln!(buf, "</graphml>")?;

    buf.flush()?;
    Ok(())
}

/// Escape XML special characters.
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
