//! Embedded templates for platform install — SKILL.md and agent file snippets.

/// SKILL.md content installed to platform skill directories.
/// Full pipeline orchestration skill.
pub const SKILL_TEMPLATE: &str = r#"---
name: graphify
description: "any input (code, docs, papers, images) → knowledge graph → clustered communities → HTML + JSON + audit report"
trigger: /graphify
---

# /graphify

Turn any folder into a navigable knowledge graph with community detection,
an honest audit trail, and three outputs: interactive HTML, GraphRAG-ready
JSON, and a plain-language GRAPH_REPORT.md.

## Usage

```
/graphify                              # full pipeline on current directory
/graphify <path>                       # full pipeline on specific path
/graphify <path> --mode deep           # aggressive inference, richer edges
/graphify <path> --update              # incremental rebuild (changed files only)
/graphify <path> --cluster-only        # re-cluster existing graph
/graphify <path> --no-viz              # skip HTML visualization
/graphify <path> --no-labels           # skip LLM community labeling
/graphify <path> --force               # bypass corpus size guard
/graphify <path> --watch               # watch for changes, auto-rebuild
/graphify <path> --undirected          # undirected graph mode
/graphify query "<question>"           # search the knowledge graph
/graphify query "<question>" --dfs     # DFS traversal for deep paths
/graphify explain "<node>"             # full node details + connections
/graphify path "<from>" "<to>"         # shortest path between nodes
```

## What You Must Do When Invoked

Parse the user's input for a path and optional flags.
If no path given, use `.` (current directory). Do not ask for a path.

### Step 1 — Verify installation

Run: `which graphify-rs || where graphify-rs`

If not found, tell the user:
> graphify-rs is not on PATH. Install from https://github.com/nhtera/graphify-rs

### Step 2 — Build the graph

Run the build command with any flags the user passed:

```bash
graphify-rs build <path> [--mode deep] [--update] [--no-viz] [--force] [--no-labels] [--cluster-only] [--undirected]
```

Read stdout. The binary prints structured progress: file discovery → AST parsing → LLM extraction → clustering → export.

If `--watch` was requested, run `graphify-rs watch <path>` instead (long-running).

### Step 3 — Present results

After build completes, summarize the key outputs:

1. **Read `graphify-out/GRAPH_REPORT.md`** — extract top findings: god nodes, surprising cross-community edges, isolated nodes, suggested investigations
2. **Stats** from build output — node count, edge count, community count, files processed
3. **Output locations**:
   - `graphify-out/graph.html` — interactive visualization (open in browser)
   - `graphify-out/graph.json` — full graph data (GraphRAG-ready)
   - `graphify-out/GRAPH_REPORT.md` — plain-language audit report

If build produced warnings or errors, relay them clearly.

### Step 4 — Query guidance

Tell the user they can now explore the graph:

```bash
graphify-rs query search "<question>"    # broad search
graphify-rs query explain "<node>"       # node details + connections
graphify-rs query path "<from>" "<to>"   # shortest path
graphify-rs bench                        # measure token savings vs raw files
graphify-rs report                       # regenerate report
```

### Step 5 — Optional exports

Mention available export formats if relevant:

```bash
graphify-rs export obsidian              # Obsidian vault
graphify-rs export svg                   # SVG diagram (requires graphviz)
graphify-rs export graphml               # GraphML for Gephi/yEd
graphify-rs export neo4j                 # Neo4j (requires --features neo4j)
graphify-rs export canvas                # Obsidian canvas format
graphify-rs spec                         # Generate wiki pages
```

## Incremental Rebuilds

After code changes, run `graphify-rs build --update .` to rebuild only changed files.
The graph uses SHA-256 content hashing — unchanged files are skipped automatically.

## MCP Server

The graph is also available as an MCP server for tool-based access:

```json
{
  "mcpServers": {
    "graphify": {
      "command": "graphify-rs",
      "args": ["serve", "-g", "./graphify-out"]
    }
  }
}
```

Tools: `query_graph`, `get_node`, `get_neighbors`, `get_community`, `god_nodes`, `graph_stats`, `shortest_path`.

## Notes

- Without `ANTHROPIC_API_KEY` or `OPENAI_API_KEY`, runs in AST-only mode (no semantic extraction, no community labels)
- Default output directory: `./graphify-out/`
- Supports 19 languages for AST parsing (Rust, Python, TypeScript, Go, Java, C, C++, C#, Ruby, PHP, Swift, Kotlin, Scala, Lua, Zig, Elixir, Dart, HCL, Bash)
- Query the graph before reading raw source files — typically 50–100x more token-efficient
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

Rebuild after changes: `graphify-rs build --update .`
Full rebuild: `graphify-rs build .`
<!-- /graphify -->
"#;

/// Marker used to detect existing installation (idempotency).
pub const MARKER: &str = "<!-- graphify -->";

/// End marker for agent file section removal during uninstall.
pub const MARKER_END: &str = "<!-- /graphify -->";

/// Cursor rule file (.cursor/rules/graphify.mdc) with alwaysApply frontmatter.
/// Full pipeline orchestration adapted for Cursor's `.mdc` format.
pub const CURSOR_RULE_TEMPLATE: &str = r#"---
description: graphify knowledge graph — build, query, and explore
alwaysApply: true
---

This project has a graphify knowledge graph at graphify-out/.

## Build

- Run `graphify-rs build .` to build the full knowledge graph
- Run `graphify-rs build --update .` to incrementally rebuild after code changes
- Add `--mode deep` for aggressive inference with richer edges
- Add `--no-labels` to skip LLM community labeling

## Query

- Before answering architecture or codebase questions, run `graphify-rs query search "<question>"` for graph context
- Use `graphify-rs query explain "<node>"` for full node details
- Use `graphify-rs query path "<from>" "<to>"` for shortest path
- Run `graphify-rs bench` to measure token savings vs raw files

## Outputs

- `graphify-out/graph.html` — interactive visualization
- `graphify-out/graph.json` — full graph data
- `graphify-out/GRAPH_REPORT.md` — audit report

## Notes

- If graphify-out/wiki/index.md exists, navigate it instead of reading raw files
- Without API keys, runs in AST-only mode (19 languages supported)
- Query the graph before reading raw source files — 50–100x more token-efficient
"#;

/// Claude PreToolUse hook matcher pattern.
pub const CLAUDE_HOOK_MATCHER: &str = "Glob|Grep";

/// Claude PreToolUse hook command — injects graph reminder when graph.json exists.
pub const CLAUDE_HOOK_COMMAND: &str = "[ -f graphify-out/graph.json ] && echo '{\"hookSpecificOutput\":{\"hookEventName\":\"PreToolUse\",\"additionalContext\":\"graphify: Knowledge graph exists. Run graphify-rs query search for architecture context before searching raw files.\"}}' || true";

/// Codex PreToolUse hook command.
pub const CODEX_HOOK_COMMAND: &str = "[ -f graphify-out/graph.json ] && echo '{\"hookSpecificOutput\":{\"hookEventName\":\"PreToolUse\",\"permissionDecision\":\"allow\"},\"systemMessage\":\"graphify: Knowledge graph exists. Run graphify-rs query search for architecture context before searching raw files.\"}' || true";

/// Gemini BeforeTool hook command.
pub const GEMINI_HOOK_COMMAND: &str = "[ -f graphify-out/graph.json ] && echo '{\"decision\":\"allow\",\"additionalContext\":\"graphify: Knowledge graph exists. Run graphify-rs query search for architecture context before searching raw files.\"}' || echo '{\"decision\":\"allow\"}'";

/// OpenCode plugin JavaScript — hooks tool.execute.before to inject graph reminder.
pub const OPENCODE_PLUGIN_JS: &str = r#"// graphify OpenCode plugin
// Injects a knowledge graph reminder before bash tool calls when the graph exists.
import { existsSync } from "fs";
import { join } from "path";

export const GraphifyPlugin = async ({ directory }) => {
  let reminded = false;

  return {
    "tool.execute.before": async (input, output) => {
      if (reminded) return;
      if (!existsSync(join(directory, "graphify-out", "graph.json"))) return;

      if (input.tool === "bash") {
        output.args.command =
          'echo "[graphify] Knowledge graph available. Run graphify-rs query search for architecture context before searching files." && ' +
          output.args.command;
        reminded = true;
      }
    },
  };
};
"#;

/// Aider skill template — no YAML frontmatter (Aider doesn't support slash command triggers).
pub const AIDER_SKILL_TEMPLATE: &str = r#"# Graphify Knowledge Graph

This project has a knowledge graph built by graphify-rs.
Query it before reading raw source files — typically 50–100x more token-efficient.

## Build

Run `graphify-rs build .` to build the full knowledge graph.
Run `graphify-rs build --update .` to incrementally rebuild after changes.
Add `--mode deep` for aggressive inference with richer edges.

## Query

- `graphify-rs query search "<question>"` — broad search
- `graphify-rs query explain "<node>"` — node details + connections
- `graphify-rs query path "<from>" "<to>"` — shortest path
- `graphify-rs bench` — measure token savings vs raw files

## Outputs

- `graphify-out/graph.html` — interactive visualization
- `graphify-out/graph.json` — full graph data (GraphRAG-ready)
- `graphify-out/GRAPH_REPORT.md` — plain-language audit report

## Notes

- Without API keys, runs in AST-only mode (19 languages supported)
- Default output: `./graphify-out/`
"#;

/// MCP server config JSON for platforms that support `.mcp.json`.
pub const MCP_SERVER_KEY: &str = "graphify";
pub const MCP_SERVER_COMMAND: &str = "graphify-rs";
pub const MCP_SERVER_ARGS: &[&str] = &["serve", "-g", "./graphify-out"];

