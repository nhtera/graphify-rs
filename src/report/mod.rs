//! GRAPH_REPORT.md generation — assembles god nodes, surprising connections,
//! community summaries, gaps analysis, hyperedges, corpus check, ambiguous
//! edges, token cost, and suggested questions.

pub mod ambiguous_edges;
pub mod community_summary;
pub mod corpus_check;
pub mod gaps;
pub mod god_nodes;
pub mod questions;
pub mod surprising;
pub mod token_cost;

use crate::graph::{EdgeKind, KnowledgeGraph};
use std::collections::HashSet;
use std::io::Write;
use std::path::Path;

/// Generate a full GRAPH_REPORT.md from the knowledge graph.
pub fn generate_report(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    let god_nodes = god_nodes::find_god_nodes(graph, 10);
    let surprising = surprising::find_surprising(graph, 5);
    let communities = community_summary::summarize_communities(graph);
    let gap_analysis = gaps::compute_gaps(graph, &communities);
    let hyperedges = gaps::find_hyperedges(graph);
    let ambiguous = ambiguous_edges::find_ambiguous_edges(graph);
    let suggested = questions::generate_questions(
        &god_nodes,
        &communities,
        &surprising,
        !gap_analysis.isolated_nodes.is_empty(),
    );

    // Corpus check: collect unique source files from nodes.
    let graph_dir = output.parent().unwrap_or(Path::new("."));
    let source_files: Vec<String> = {
        let mut seen = HashSet::new();
        graph
            .node_ids()
            .into_iter()
            .filter_map(|id| graph.get_node(id)?.source_file.clone())
            .filter(|f| seen.insert(f.clone()))
            .collect()
    };
    let corpus = corpus_check::check_corpus(&source_files, graph_dir);

    // Token cost (optional — only present if LLM extraction was used).
    let token_cost = token_cost::read_token_cost(graph_dir);

    let mut buf = std::io::BufWriter::new(std::fs::File::create(output)?);

    writeln!(buf, "# Knowledge Graph Report\n")?;
    write_summary(&mut buf, graph, &communities)?;
    write_corpus_check(&mut buf, &corpus)?;
    write_token_cost(&mut buf, &token_cost)?;
    write_god_nodes(&mut buf, &god_nodes)?;
    write_communities(&mut buf, &communities)?;
    write_surprising(&mut buf, &surprising)?;
    write_ambiguous(&mut buf, &ambiguous)?;
    write_gaps(&mut buf, &gap_analysis)?;
    write_hyperedges(&mut buf, &hyperedges)?;
    write_questions(&mut buf, &suggested)?;

    buf.flush()?;
    Ok(())
}

fn write_summary(
    w: &mut impl Write,
    graph: &KnowledgeGraph,
    communities: &[community_summary::CommunitySummary],
) -> anyhow::Result<()> {
    writeln!(w, "## Summary\n")?;
    writeln!(w, "- **Nodes:** {}", graph.node_count())?;
    writeln!(w, "- **Edges:** {}", graph.edge_count())?;
    writeln!(w, "- **Communities:** {}", communities.len())?;
    writeln!(w)?;
    Ok(())
}

fn write_corpus_check(
    w: &mut impl Write,
    corpus: &corpus_check::CorpusCheck,
) -> anyhow::Result<()> {
    if corpus.total_words == 0 && corpus.file_count == 0 {
        return Ok(()); // No source files readable — skip section.
    }
    writeln!(w, "## Corpus Size\n")?;
    writeln!(
        w,
        "- **Words:** {} across {} files",
        corpus.total_words, corpus.file_count
    )?;
    if let Some(warning) = &corpus.warning {
        writeln!(w, "- {warning}")?;
    }
    writeln!(w)?;
    Ok(())
}

fn write_token_cost(
    w: &mut impl Write,
    cost: &Option<token_cost::TokenCost>,
) -> anyhow::Result<()> {
    let Some(cost) = cost else {
        return Ok(()); // No LLM usage data — skip section.
    };
    writeln!(w, "## Token Cost\n")?;
    writeln!(w, "- **Input tokens:** {}", cost.input_tokens)?;
    writeln!(w, "- **Output tokens:** {}", cost.output_tokens)?;
    writeln!(w, "- **Total tokens:** {}", cost.total_tokens)?;
    writeln!(w)?;
    Ok(())
}

fn write_god_nodes(
    w: &mut impl Write,
    god_nodes: &[god_nodes::GodNode],
) -> anyhow::Result<()> {
    writeln!(w, "## God Nodes\n")?;
    if god_nodes.is_empty() {
        writeln!(w, "_No significant hub nodes detected._\n")?;
    } else {
        for gn in god_nodes {
            let comm = gn
                .community
                .map(|c| format!(" (community {c})"))
                .unwrap_or_default();
            writeln!(w, "- **{}** — {} edges, score {:.2}{}", gn.label, gn.degree, gn.score, comm)?;
        }
        writeln!(w)?;
    }
    Ok(())
}

fn write_communities(
    w: &mut impl Write,
    communities: &[community_summary::CommunitySummary],
) -> anyhow::Result<()> {
    writeln!(w, "## Communities\n")?;
    if communities.is_empty() {
        writeln!(w, "_No communities detected. Run `graphify-rs cluster` first._\n")?;
    } else {
        for cs in communities {
            writeln!(w, "### Community {} — {}\n", cs.id, cs.label)?;
            writeln!(w, "- **Size:** {} nodes", cs.size)?;
            writeln!(w, "- **Cohesion:** {:.2}", cs.cohesion)?;
            writeln!(w, "- **Top nodes:** {}", cs.top_nodes.join(", "))?;
            writeln!(w)?;
        }
    }
    Ok(())
}

fn write_surprising(
    w: &mut impl Write,
    surprising: &[surprising::SurprisingEdge],
) -> anyhow::Result<()> {
    writeln!(w, "## Surprising Connections\n")?;
    if surprising.is_empty() {
        writeln!(w, "_No surprising connections found._\n")?;
    } else {
        for se in surprising {
            writeln!(
                w,
                "- **{}** → **{}** — {:?} ({:?}, confidence {:.0}%, surprise {:.0}%)",
                se.from,
                se.to,
                se.kind,
                se.confidence,
                se.confidence_score * 100.0,
                se.surprise * 100.0
            )?;
        }
        writeln!(w)?;
    }
    Ok(())
}

fn write_ambiguous(
    w: &mut impl Write,
    ambiguous: &[ambiguous_edges::AmbiguousEdge],
) -> anyhow::Result<()> {
    writeln!(w, "## Ambiguous Edges\n")?;
    if ambiguous.is_empty() {
        writeln!(w, "_No ambiguous edges found._\n")?;
    } else {
        writeln!(
            w,
            "{} edges flagged AMBIGUOUS — review for accuracy:\n",
            ambiguous.len()
        )?;
        for ae in ambiguous {
            writeln!(
                w,
                "- **{}** → **{}** — {:?} (confidence {:.0}%)",
                ae.from,
                ae.to,
                ae.kind,
                ae.confidence_score * 100.0
            )?;
        }
        writeln!(w)?;
    }
    Ok(())
}

fn write_gaps(w: &mut impl Write, gaps: &gaps::GapAnalysis) -> anyhow::Result<()> {
    writeln!(w, "## Gaps & Issues\n")?;
    let has_gaps = !gaps.isolated_nodes.is_empty()
        || !gaps.thin_communities.is_empty()
        || gaps.ambiguity_ratio > 0.2;

    if !has_gaps {
        writeln!(w, "_No significant gaps detected._\n")?;
        return Ok(());
    }

    if !gaps.isolated_nodes.is_empty() {
        writeln!(w, "### Isolated Nodes (degree ≤ 1)\n")?;
        for node in &gaps.isolated_nodes {
            writeln!(w, "- {node}")?;
        }
        writeln!(w)?;
    }

    if !gaps.thin_communities.is_empty() {
        writeln!(w, "### Thin Communities (< 3 nodes)\n")?;
        for &c in &gaps.thin_communities {
            writeln!(w, "- Community {c}")?;
        }
        writeln!(w)?;
    }

    if gaps.ambiguity_ratio > 0.2 {
        writeln!(
            w,
            "### High Ambiguity\n\n{:.0}% of edges are marked AMBIGUOUS. \
             Consider reviewing low-confidence connections.\n",
            gaps.ambiguity_ratio * 100.0
        )?;
    }

    Ok(())
}

fn write_hyperedges(
    w: &mut impl Write,
    hyperedges: &[(String, Vec<String>, EdgeKind)],
) -> anyhow::Result<()> {
    writeln!(w, "## Hyperedges\n")?;
    if hyperedges.is_empty() {
        writeln!(w, "_No hyperedge patterns detected._\n")?;
    } else {
        for (target, sources, kind) in hyperedges {
            writeln!(w, "- **{target}** ← {} [{:?}]", sources.join(", "), kind)?;
        }
        writeln!(w)?;
    }
    Ok(())
}

fn write_questions(w: &mut impl Write, questions: &[String]) -> anyhow::Result<()> {
    writeln!(w, "## Suggested Questions\n")?;
    if questions.is_empty() {
        writeln!(w, "_Graph too small for meaningful questions._\n")?;
    } else {
        for (i, q) in questions.iter().enumerate() {
            writeln!(w, "{}. {q}", i + 1)?;
        }
        writeln!(w)?;
    }
    Ok(())
}
