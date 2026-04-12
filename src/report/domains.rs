//! Domains report section — format detected cross-community domains
//! for inclusion in GRAPH_REPORT.md.

use crate::cluster::domain_detection::DetectedDomain;
use std::io::Write;

/// Write the "Emerging Domains" section to the report.
pub fn write_domains(w: &mut impl Write, domains: &[DetectedDomain]) -> anyhow::Result<()> {
    writeln!(w, "## Emerging Domains\n")?;

    if domains.is_empty() {
        writeln!(w, "_No cross-community domains detected._\n")?;
        return Ok(());
    }

    writeln!(
        w,
        "{} domain{} detected spanning multiple communities.\n",
        domains.len(),
        if domains.len() == 1 { "" } else { "s" }
    )?;

    for (i, d) in domains.iter().enumerate() {
        writeln!(
            w,
            "### {}. {} (strength: {:.0}%)\n",
            i + 1,
            d.name,
            d.strength * 100.0
        )?;
        writeln!(
            w,
            "- **Communities:** {}",
            d.communities
                .iter()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )?;
        writeln!(w, "- **Bridge nodes:** {}", d.bridging_nodes.len())?;
        writeln!(w, "- **Cross-community edges:** {}", d.bridge_edge_count)?;
        writeln!(w)?;
    }

    Ok(())
}
