# graphify-rs

Blazing-fast knowledge graph builder — Rust port of [Graphify](https://github.com/safishamsi/graphify), inspired by Andrej Karpathy's LLM Knowledge Base workflow.

Build, query, and visualize knowledge graphs from **code, documents, papers, and images**. Single static binary, zero Python dependency.

## Features

- **Fast & memory-efficient** — handles 10,000+ files, targets < 150MB RAM
- **Single binary** — zero runtime dependencies
- **8 CLI commands** — build, add, query, report, watch, spec, lint, export
- **Honest AI** — every edge tagged EXTRACTED / INFERRED / AMBIGUOUS with confidence score
- **Incremental** — only re-processes changed files (mtime + content hash)
- **Parallel** — Rayon-powered file processing
- **Multi-format export** — JSON, HTML, Obsidian, GraphML, Neo4j, SVG
- **Local-first** — privacy-first with local LLM fallback support

## Installation

```bash
# From source
cargo install --path .

# Or build directly
cargo build --release
```

## Quick Start

```bash
# Build a knowledge graph from current directory
graphify-rs build .

# Build with custom output directory
graphify-rs build ./my-project -o ./output

# Show help
graphify-rs --help
```

## Commands

| Command | Description |
|---------|-------------|
| `build` | Build knowledge graph from a directory |
| `add` | Add URL, file, paper, or tweet to the graph |
| `query` | Ask questions about the knowledge graph |
| `report` | Generate GRAPH_REPORT.md with god nodes & insights |
| `watch` | Watch for file changes and rebuild incrementally |
| `spec` | Ingest graph into a declarative wiki structure |
| `lint` | Check graph health and find inconsistencies |
| `export` | Export graph to various formats |

### Build Command

```bash
graphify-rs build [PATH] [OPTIONS]

Options:
  -o, --output <DIR>     Output directory [default: ./graph_data]
  -j, --jobs <N>         Worker threads (auto-detect if omitted)
      --update           Incremental mode (changed files only)
      --mode <MODE>      Extraction mode: normal | deep [default: normal]
      --no-viz           Skip HTML visualization
  -v, --verbose          Verbose output
```

### Add Command

```bash
graphify-rs add <SOURCE> [OPTIONS]

Options:
  -o, --output <DIR>     Output directory [default: ./graph_data]
      --author <NAME>    Author attribution
      --contributor <NAME>  Who added this
```

### Query Command

```bash
graphify-rs query search <QUESTION> [OPTIONS]
graphify-rs query path <FROM> <TO> [OPTIONS]
graphify-rs query explain <LABEL> [OPTIONS]

Subcommands:
  search    Search the graph with a natural language query
  path      Find shortest path between two nodes
  explain   Show full details of a node and its connections

Search Options:
  -g, --graph-dir <DIR>  Graph data directory [default: ./graph_data]
      --dfs              Use DFS traversal instead of BFS
      --budget <N>       Max token budget [default: 1500]

Path/Explain Options:
  -g, --graph-dir <DIR>  Graph data directory [default: ./graph_data]
```

### Export Command

```bash
graphify-rs export [OPTIONS]

Options:
  -g, --graph-dir <DIR>  Graph data directory [default: ./graph_data]
  -f, --format <FMT>     json | html | obsidian | graphml | neo4j | svg [default: json]
  -o, --output <PATH>    Output path
      --neo4j-url <URL>  Neo4j bolt URL for direct push
```

## Worked Examples

Three worked examples demonstrate graphify-rs on different corpus types. Each includes raw input files, generated graph output, and a review evaluating graph quality.

| Corpus | Files | Type | Nodes | Edges | Communities | Output |
|--------|-------|------|-------|-------|-------------|--------|
| [Rust Web API](worked/rust-web-api/) | 6 | Code-only (Rust) | 46 | 40 | 12 | `worked/rust-web-api/output/` |
| [Multi-Language](worked/multi-lang/) | 5 | Cross-lang (Py+TS+Rs+Go+MD) | 64 | 63 | 15 | `worked/multi-lang/output/` |
| [Mixed Corpus](worked/mixed-corpus/) | 4 | Code + Docs (Rust+MD) | 55 | 46 | 21 | `worked/mixed-corpus/output/` |

```bash
# Rebuild any example
graphify-rs build worked/rust-web-api/raw -o worked/rust-web-api/output
graphify-rs report -g worked/rust-web-api/output
```

See each example's `review.md` for analysis of god nodes, communities, and surprising connections.

## Architecture

```
src/
├── main.rs              # Entry point, async command dispatch
├── lib.rs               # Public module re-exports
├── cli.rs               # Clap derive CLI definition
├── config.rs            # GlobalConfig (CLI > env > file > defaults)
├── error.rs             # GraphifyError, ParserError (thiserror)
├── commands/            # One module per subcommand
│   ├── build.rs         # File discovery + hashing + graph creation
│   ├── build_discovery.rs  # File traversal, classification, filtering
│   ├── add.rs           # URL/file/paper ingestion
│   ├── query/           # Graph querying (search, path, explain)
│   ├── report.rs        # GRAPH_REPORT.md generation
│   ├── watch.rs         # File watcher (incremental rebuild)
│   ├── spec.rs          # Wiki structure generation
│   ├── lint.rs          # Graph health checks (--fix)
│   └── export.rs        # Multi-format export (7 formats)
├── graph/               # Core graph types + KnowledgeGraph wrapper
│   ├── mod.rs           # KnowledgeGraph (petgraph StableDiGraph)
│   └── types.rs         # Node, Edge, NodeKind, EdgeKind, Confidence
├── parser/              # Tree-sitter AST parsers (19 languages)
├── llm/                 # LLM integration (Anthropic + OpenAI)
├── ingest/              # Ingestion engine (URL, arXiv, tweet, PDF, DOCX)
├── cluster/             # Louvain community detection
├── report/              # Report generation (god nodes, surprising, gaps, questions)
├── export/              # Export formats (JSON, HTML, Obsidian, GraphML, SVG, Neo4j, Canvas)
└── utils/               # Shared utilities (tokenizer, hashing)
```

### Graph Model

- **Directed graph** — `petgraph::StableGraph<Node, Edge, Directed>`
- **4 node types** — Code, Document, Paper, Image
- **18 edge types** — structural (Contains, Calls, Imports, Extends, ...) + semantic (Cites, ConceptuallyRelatedTo, ...)
- **3 confidence levels** — Extracted (1.0), Inferred (0.4-0.9), Ambiguous (0.1-0.3)
- Stable indices survive node removal
- Use `neighbors_undirected()` for clustering queries on directed graph

### Configuration

Config file: `./graphify.toml` or `~/.config/graphify-rs/config.toml`

```toml
output_dir = "./graph_data"
jobs = 4
verbose = false
log_level = "info"
```

Precedence: CLI args > environment variables > config file > defaults.

Environment variables: `GRAPHIFY_OUTPUT`, `GRAPHIFY_JOBS`.

## Development

```bash
# Check compilation
cargo check

# Run all tests (unit + E2E)
cargo test

# Run unit tests only
cargo test --lib

# Run E2E tests only
cargo test --test '*'

# Run with tracing
RUST_LOG=debug cargo run -- build .

# Build release
cargo build --release
```

## Testing

The project includes a comprehensive test suite:

### Unit Tests (5 tests)
- **File classification** — Markdown, Rust, unknown extensions
- **Sensitive file filtering** — Env files, credentials detection

### E2E Tests (483 active, 15 ignored)
22 test modules covering:
- **CLI** — Argument parsing, help output, error handling
- **Build command** — File discovery, hashing, graph node creation, incremental mode
- **Add command** — URL/file/paper ingestion
- **Query command** — Graph traversal, search, path finding, explain
- **Report generation** — God nodes, surprising connections, communities, gaps, questions
- **Export formats** — JSON, HTML, Obsidian, GraphML, Neo4j, SVG, Canvas
- **Graph operations** — Node/edge management, hyperedges, JSON round-trip
- **Confidence** — Score propagation, serde naming, export preservation
- **Semantic** — Similarity edges, surprise scoring, cross-community detection
- **Multilang** — Cross-language parsing, clustering, reports
- **LLM integration** — Anthropic/OpenAI extraction, error handling, response parsing
- **Configuration** — TOML parsing, CLI override precedence
- **Security** — Sensitive file filtering, path traversal prevention, URL validation
- **Watch mode** — Incremental file change detection
- **Lint** — Graph consistency checks
- **Parser integration** — 19-language code parsing, rationale extraction

### Test Infrastructure
- **shared helpers** — `tests/common/mod.rs` with setup/teardown utilities
- **fixtures** — Sample project + graph JSON in `tests/fixtures/`
- **Dev dependencies** — assert_cmd, predicates for CLI assertions; tempfile for temp directories

Run `cargo test -- --nocapture` to see detailed test output.

## Tech Stack

| Crate | Purpose |
|-------|---------|
| clap | CLI argument parsing (derive) |
| petgraph | Core graph data structure |
| tokio | Async runtime |
| serde + serde_json | Serialization |
| thiserror + anyhow | Error handling |
| walkdir | Recursive file traversal |
| sha2 | Content hashing (SHA256) |
| rayon | Parallel processing |
| tracing | Structured logging |
| indicatif | Progress bars |
| reqwest | HTTP client (for URL ingestion) |
| toml | Config file parsing |

## License

MIT
