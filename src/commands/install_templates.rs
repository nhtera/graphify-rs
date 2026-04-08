//! Embedded templates for platform install — SKILL.md and agent file snippets.

/// SKILL.md content installed to platform skill directories.
pub const SKILL_TEMPLATE: &str = r#"# Graphify Knowledge Graph

A knowledge graph is available for this project, built by graphify-rs.
Query it before reading raw source files — it's typically 50–100x more token-efficient.

## Available Commands

| Command | Description |
|---------|-------------|
| `graphify-rs query search "<question>"` | Search the knowledge graph |
| `graphify-rs query path "<from>" "<to>"` | Find shortest path between nodes |
| `graphify-rs query explain "<label>"` | Full node details + connections |
| `graphify-rs report -g ./graph_data` | Generate analysis report |
| `graphify-rs bench -g ./graph_data` | Benchmark token reduction |

## Usage Tips

- **Always query the graph first** before reading raw source files
- Use `query search` for broad questions, `query explain` for specifics
- Graph data default location: `./graph_data/`
- Run `graphify-rs build .` to rebuild after significant changes
- Run `graphify-rs bench` to measure token savings

## MCP Server

To use graphify-rs as an MCP server, add to your platform config:

```json
{
  "mcpServers": {
    "graphify": {
      "command": "graphify-rs",
      "args": ["serve", "-g", "./graph_data"]
    }
  }
}
```

Tools exposed: `query_graph`, `get_node`, `get_neighbors`, `get_community`,
`god_nodes`, `graph_stats`, `shortest_path`.
"#;

/// Snippet appended to CLAUDE.md or AGENTS.md in the project root.
pub const AGENT_SNIPPET: &str = r#"
<!-- graphify -->
## Knowledge Graph (graphify-rs)

This project has a knowledge graph. Query it before reading source files directly:

```bash
graphify-rs query search "<your question>"
graphify-rs query explain "<node label>"
graphify-rs bench   # see token savings
```
<!-- /graphify -->
"#;

/// Marker used to detect existing installation (idempotency).
pub const MARKER: &str = "<!-- graphify -->";
