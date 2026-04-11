# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What This Is

graphify-rs is a Rust CLI that builds knowledge graphs from code, documents, papers, and images. Two-pass extraction: tree-sitter AST parsing (local, 19 languages) + optional LLM semantic extraction (Anthropic/OpenAI). Outputs a directed graph with confidence-tagged edges, Louvain/Leiden community detection, and multi-format export.

## Build & Test Commands

```bash
cargo check                    # Fast compilation check (use after every file change)
cargo build --release          # Release binary
cargo test                     # All tests (unit + E2E, ~488 tests)
cargo test --lib               # Unit tests only (5 tests)
cargo test --test '*'          # E2E tests only (483 tests)
cargo test test_name           # Single test by name
cargo test -- --nocapture      # Tests with stdout visible
RUST_LOG=debug cargo run -- build .   # Run with tracing
```

Feature flags: `cargo build --features neo4j` enables live Neo4j push via bolt driver.

## Architecture

### Pipeline Flow

```
Files → discover (walkdir + .graphifyignore) → classify (code vs doc/paper/image)
  → AST parse (tree-sitter, parallel via Rayon) → LLM extract (async, Anthropic/OpenAI)
  → KnowledgeGraph (petgraph StableGraph<Node, Edge, Directed>)
  → cluster (Leiden primary, Louvain fallback) → report/export
```

### Module Map

- **`graph/`** — Core types. `KnowledgeGraph` wraps `petgraph::StableGraph<Node, Edge, Directed>` with a `HashMap<String, NodeIndex>` for O(1) lookup by node ID string. Hyperedges stored separately. 5 `NodeKind`s, 18 `EdgeKind`s, 3 `Confidence` levels.
- **`parser/`** — Tree-sitter AST extraction. `ParserRegistry` holds one parser per language (created once, reused). Each language module (e.g., `rust_lang.rs`, `python.rs`) implements extraction returning `ParseResult {nodes, edges}`. `call_graph.rs` adds cross-file call edges. `extractor.rs` is the generic extraction entrypoint.
- **`llm/`** — LLM integration behind `ExtractionClient` trait (enables mocking). `client.rs` = Anthropic, `openai.rs` = OpenAI. `prompt.rs` builds structured JSON prompts. `extraction.rs` parses LLM JSON responses into `ExtractionResult` with nodes, edges, hyperedges, and token counts. `token_tracker.rs` accumulates usage.
- **`commands/`** — One module per CLI subcommand. Each exports `XxxArgs` (clap derive) + `pub async fn run(args) -> anyhow::Result<()>`. Build is split: `build.rs` (orchestration), `build_discovery.rs` (file traversal/classification), `build_llm_extraction.rs` (LLM pass).
- **`cluster/`** — Leiden (primary) with Louvain fallback. `cluster_graph()` is the public API — runs detection, splits oversized communities (>25% of nodes), renumbers by size descending. `cohesion.rs` computes modularity score.
- **`report/`** — Report sections: `god_nodes.rs`, `surprising.rs` (cross-community edges), `gaps.rs` (isolated nodes), `questions.rs` (suggested investigations), `community_summary.rs`, `ambiguous_edges.rs`, `corpus_check.rs`, `token_cost.rs`, `graph_diff.rs`.
- **`export/`** — 7 formats: JSON, HTML (interactive viz with `html_template.rs` + `html_data.rs`), Obsidian, GraphML, Canvas, SVG, Neo4j.
- **`ingest/`** — URL, arXiv, tweet, PDF, DOCX, XLSX ingestion with SSRF protection. `cache.rs` handles content hashing (SHA256) for incremental builds.
- **`config.rs`** — `GlobalConfig` with precedence: CLI args > env vars (`GRAPHIFY_OUTPUT`, `GRAPHIFY_JOBS`) > TOML file (`./graphify.toml` or `~/.config/graphify-rs/config.toml`) > defaults.
- **`error.rs`** — `GraphifyError`, `ParserError`, `SecurityError` via thiserror. Commands use `anyhow::Result` with `.context()`.

### Key Design Decisions

- **Directed graph with undirected clustering**: Edges are directed (calls, imports, extends) but `neighbors_undirected()` is used for community detection to avoid splitting natural clusters.
- **Stable indices**: `StableGraph` so node removal doesn't invalidate existing `NodeIndex` values.
- **Confidence tagging**: Every edge carries `Confidence` (Extracted/Inferred/Ambiguous) + numeric score. AST edges are always `Extracted` (1.0). LLM edges range 0.1–0.9.
- **Parallel AST, sequential LLM**: File parsing is Rayon-parallel. LLM extraction is async-sequential (API rate limits).
- **Trait-based LLM client**: `ExtractionClient` trait in `llm/mod.rs` enables test mocking without network calls.

## Test Structure

- **`tests/common/mod.rs`** — Shared helpers: `fixtures_dir()`, `sample_project_dir()`, `create_temp_project()`, `create_temp_project_with_sensitive()`, `bin_name()`.
- **`tests/fixtures/`** — Sample projects, pre-built graph JSON, test config TOML, multi-language fixtures.
- **E2E tests** use `assert_cmd` + `predicates` for CLI assertions and `tempfile::TempDir` for isolated test directories.
- 15 tests are `#[ignore]` (likely require network/LLM API keys).

## Environment Variables

| Variable | Purpose |
|----------|---------|
| `ANTHROPIC_API_KEY` | Anthropic API (primary LLM provider) |
| `OPENAI_API_KEY` | OpenAI API (alternative provider) |
| `LLM_PROVIDER` | Override provider selection ("anthropic" or "openai") |
| `GRAPHIFY_OUTPUT` | Default output directory |
| `GRAPHIFY_JOBS` | Default worker thread count |
| `RUST_LOG` | Tracing filter (debug, trace, info) |

Without an API key, runs in AST-only mode — documents/papers/images are skipped.

## Conventions

- Rust 2024 edition
- Error handling: `thiserror` for library errors, `anyhow` for command-level errors
- Serde rename conventions: `NodeKind` uses `snake_case`, `Confidence` uses `SCREAMING_SNAKE_CASE`, `EdgeKind` uses `snake_case`
- Node IDs are snake_case strings (e.g., `"main_rs_parse_args"`)
- File classification by extension — see `build_discovery.rs` for the mapping
- `.graphifyignore` uses gitignore-style glob patterns; hardcoded skip dirs: `.git`, `node_modules`, `target`, `__pycache__`, `.venv`, `venv`, `.tox`, `dist`, `build`, `graphify-out`

<!-- graphify -->
## Knowledge Graph (graphify-rs)

This project has a knowledge graph. Query it before reading source files directly:

```bash
graphify-rs query search "<your question>"
graphify-rs query explain "<node label>"
graphify-rs bench   # see token savings
```
<!-- /graphify -->
