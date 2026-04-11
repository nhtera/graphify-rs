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
| `graphify-rs report -g ./graphify-out` | Generate analysis report |
| `graphify-rs bench -g ./graphify-out` | Benchmark token reduction |

## Usage Tips

- **Always query the graph first** before reading raw source files
- Use `query search` for broad questions, `query explain` for specifics
- Graph data default location: `./graphify-out/`
- Run `graphify-rs build .` to rebuild after significant changes
- Run `graphify-rs bench` to measure token savings

## MCP Server

To use graphify-rs as an MCP server, add to your platform config:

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

/// End marker for agent file section removal during uninstall.
pub const MARKER_END: &str = "<!-- /graphify -->";

/// Cursor rule file (.cursor/rules/graphify.mdc) with alwaysApply frontmatter.
pub const CURSOR_RULE_TEMPLATE: &str = r#"---
description: graphify knowledge graph context
alwaysApply: true
---

This project has a graphify knowledge graph at graphify-out/.

- Before answering architecture or codebase questions, run `graphify-rs query search "<question>"` for graph context
- If graphify-out/wiki/index.md exists, navigate it instead of reading raw files
- After modifying code files, run `graphify-rs build --update .` to keep the graph current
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
