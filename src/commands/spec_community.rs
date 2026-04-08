//! Generate `Community_N.md` articles — key concepts, cross-community edges,
//! source files, and confidence audit trail.

use crate::graph::{Confidence, KnowledgeGraph};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

/// Max nodes listed as key concepts per community article.
const TOP_NODES_LIMIT: usize = 25;

/// Write a single community article to `dir/Community_N.md`.
pub fn write_community_article(
    dir: &Path,
    comm_id: u32,
    member_ids: &[String],
    graph: &KnowledgeGraph,
) -> anyhow::Result<()> {
    let path = dir.join(format!("Community_{comm_id}.md"));
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);

    writeln!(f, "# Community {comm_id}")?;
    writeln!(f)?;
    writeln!(f, "**Size:** {} nodes", member_ids.len())?;
    writeln!(f)?;

    let member_set: std::collections::HashSet<&str> =
        member_ids.iter().map(|s| s.as_str()).collect();

    // Collect edges once — reused for degree, cross-edges, and confidence audit.
    let all_edges = graph.edges();

    // Compute degree within community for ranking.
    let mut degree: HashMap<&str, usize> = HashMap::new();
    let mut cross_edges: Vec<(&str, &str, String)> = Vec::new();
    let mut extracted = 0usize;
    let mut inferred = 0usize;
    let mut ambiguous = 0usize;

    for &(src, tgt, edge) in &all_edges {
        let src_in = member_set.contains(src);
        let tgt_in = member_set.contains(tgt);

        // Degree counting for members.
        if src_in {
            *degree.entry(src).or_default() += 1;
        }
        if tgt_in {
            *degree.entry(tgt).or_default() += 1;
        }

        // Cross-community edges (one endpoint in, one out).
        if src_in != tgt_in {
            cross_edges.push((src, tgt, format!("{:?}", edge.kind)));
        }

        // Confidence audit for edges touching this community.
        if src_in || tgt_in {
            match edge.confidence {
                Confidence::Extracted => extracted += 1,
                Confidence::Inferred => inferred += 1,
                Confidence::Ambiguous => ambiguous += 1,
            }
        }
    }

    // Key concepts — top N by degree.
    let mut ranked: Vec<&str> = member_ids.iter().map(|s| s.as_str()).collect();
    ranked.sort_by(|a, b| {
        let da = degree.get(a).unwrap_or(&0);
        let db = degree.get(b).unwrap_or(&0);
        db.cmp(da).then(a.cmp(b))
    });
    ranked.truncate(TOP_NODES_LIMIT);

    writeln!(f, "## Key Concepts")?;
    writeln!(f)?;
    for id in &ranked {
        let label = graph.get_node(id).map(|n| n.label.as_str()).unwrap_or(id);
        let safe = super::spec::sanitize_filename(label);
        let deg = degree.get(id).unwrap_or(&0);
        writeln!(f, "- [[{safe}]] (degree {deg})")?;
    }
    writeln!(f)?;

    // Cross-community relationships.
    if !cross_edges.is_empty() {
        writeln!(f, "## Cross-Community Relationships")?;
        writeln!(f)?;
        for (src, tgt, kind) in &cross_edges {
            let src_label = graph.get_node(src).map(|n| n.label.as_str()).unwrap_or(src);
            let tgt_label = graph.get_node(tgt).map(|n| n.label.as_str()).unwrap_or(tgt);
            let src_safe = super::spec::sanitize_filename(src_label);
            let tgt_safe = super::spec::sanitize_filename(tgt_label);
            writeln!(f, "- [[{src_safe}]] → [[{tgt_safe}]] ({kind})")?;
        }
        writeln!(f)?;
    }

    // Source files.
    let mut sources: Vec<&str> = member_ids
        .iter()
        .filter_map(|id| {
            graph
                .get_node(id)
                .and_then(|n| n.source_file.as_deref())
        })
        .collect();
    sources.sort();
    sources.dedup();
    if !sources.is_empty() {
        writeln!(f, "## Source Files")?;
        writeln!(f)?;
        for src in &sources {
            writeln!(f, "- `{src}`")?;
        }
        writeln!(f)?;
    }

    // Confidence audit.
    let total = extracted + inferred + ambiguous;
    if total > 0 {
        writeln!(f, "## Confidence Audit")?;
        writeln!(f)?;
        writeln!(f, "| Level | Count | % |")?;
        writeln!(f, "|-------|-------|---|")?;
        writeln!(
            f,
            "| Extracted | {extracted} | {:.0}% |",
            extracted as f64 / total as f64 * 100.0
        )?;
        writeln!(
            f,
            "| Inferred | {inferred} | {:.0}% |",
            inferred as f64 / total as f64 * 100.0
        )?;
        writeln!(
            f,
            "| Ambiguous | {ambiguous} | {:.0}% |",
            ambiguous as f64 / total as f64 * 100.0
        )?;
        writeln!(f)?;
    }

    f.flush()?;
    Ok(())
}
