# Codebase Summary - graphify-rs

**Last Updated:** 2026-04-11 | **Status:** ✅ Feature Complete | **Tests:** 539 passing

## Quick Reference

| Property | Value |
|----------|-------|
| **Test Suite** | 539 passing, 12 ignored (network/env-dependent) |
| **Languages** | 19 via tree-sitter (26 file extensions) + video/audio (10 extensions, feature-gated) |
| **Binary Size** | ~18MB (release) |
| **Performance** | ~45s for 1000 files |
| **Commands** | 8 (`build`, `add`, `query`, `report`, `watch`, `spec`, `lint`, `export`) |
| **Export Formats** | 6 (JSON, HTML, GraphML, Obsidian, SVG, Neo4j) |
| **LLM Providers** | Anthropic (Claude), OpenAI (GPT) |

## Overview

**graphify-rs** is a blazing-fast knowledge graph builder written in Rust. It processes code, documents, papers, and images to extract relationships and build interactive knowledge graphs.

**Core Strengths:**
- Single static binary, zero Python dependencies
- Personal knowledge graphs inspired by Andrej Karpathy's LLM Knowledge Base workflow
- Multi-language code analysis (19 languages via tree-sitter)
- Semantic extraction with confidence scoring
- Beautiful interactive visualizations and rich reports
- Incremental processing for fast rebuilds

## Architecture Overview

For a **quick overview**, see [`ARCHITECTURE.md`](../ARCHITECTURE.md) and [`SECURITY.md`](../SECURITY.md) at the project root.

For **deep technical details**, see [system-architecture.md](./system-architecture.md) with detailed technical architecture, pipeline diagrams, data structures, and algorithm internals.

## Module Dependency Graph

```mermaid
graph TD
    main[main.rs] --> cli[cli.rs]
    main --> commands
    cli --> commands

    commands --> graph[graph/]
    commands --> parser[parser/]
    commands --> cluster[cluster/]
    commands --> export[export/]
    commands --> report[report/]
    commands --> ingest[ingest/]
    commands --> llm[llm/]
    commands --> config[config.rs]

    parser --> graph
    llm --> graph
    cluster --> graph
    export --> graph
    report --> graph
    ingest --> graph

    cluster --> |cohesion| cluster
    report --> cluster

    commands --> utils[utils/]
    ingest --> utils
    export --> utils

    config --> |GlobalConfig| commands
    config --> |LlmConfig| llm

    style graph fill:#f9f,stroke:#333
    style commands fill:#bbf,stroke:#333
```

### Inter-Module Data Flow

| From | To | Data Structure | Purpose |
|------|-----|----------------|---------|
| `commands/build` | `parser/` | `Vec<(PathBuf, FileKind)>` | Files to parse |
| `parser/` | `graph/` | `ParseResult {nodes, edges}` | Extracted entities |
| `commands/build` | `llm/` | File content (String) | Semantic extraction |
| `llm/` | `graph/` | `ExtractionResult {nodes, edges, hyperedges}` | LLM-extracted entities |
| `graph/` | `cluster/` | `&mut KnowledgeGraph` | Graph for community detection |
| `cluster/` | `graph/` | `CommunityMap` | Community assignments |
| `graph/` | `export/` | `&KnowledgeGraph` | Read-only graph for export |
| `graph/` | `report/` | `&KnowledgeGraph` | Read-only graph for analysis |


## Module Organization

### Status Legend
- ✅ **COMPLETE** — All tests passing, production-ready
- ⚠️ **IN PROGRESS** — Core functionality done, refinements ongoing
- 🔄 **PARTIAL** — Some tests passing, feature incomplete
- 📋 **PLANNED** — Not yet implemented

### Core Modules

#### `src/main.rs` ✅
Entry point for CLI. Handles async command dispatch and error handling.

#### `src/lib.rs` ✅
Public API re-exports for the library. Exposes main types and functions for programmatic use.

#### `src/cli.rs` ✅
Clap derive CLI definition with all 8 commands:
- `build`, `add`, `query`, `report`, `watch`, `spec`, `lint`, `export`

#### `src/config.rs` ✅
GlobalConfig struct with CLI > environment > file > defaults precedence.
- Supports `./graphify.toml` and `~/.config/graphify-rs/config.toml`
- LLM configuration (api_key, model, base_url, max_tokens)
- Environment variables: `GRAPHIFY_OUTPUT`, `GRAPHIFY_JOBS`

#### `src/error.rs` ✅
Error types using `thiserror` and `anyhow`:
- `GraphifyError` — application-level errors
- `ParserError` — parser-specific errors

### Graph Module (`src/graph/`) ✅

#### `src/graph/mod.rs` ✅
**KnowledgeGraph** — petgraph StableDiGraph wrapper providing graph operations.

Main methods:
- `new()`, `add_node()`, `add_edge()` — graph construction
- `get_node()`, `node_weight()`, `edge_weight()` — property access
- `set_community()`, `node_indices()` — community management
- `upsert_node()` — efficient update/insert for watch mode
- `to_json()` — JSON serialization

#### `src/graph/types.rs` ✅
Core type definitions:
- **Node** — id, name, kind (Code/Document/Paper/Image), metadata, community ID
- **Edge** — source, target, kind, confidence score, metadata
- **EdgeKind** — Structural (Contains, Calls, Imports, etc.) + Semantic (Cites, Related, etc.)
- **Confidence** — Extracted (1.0), Inferred (0.4-0.9), Ambiguous (0.1-0.3)

### Commands Module (`src/commands/`) ✅

#### Build (`src/commands/build.rs`) ✅
Build knowledge graph from directory:
- File discovery & filtering (sensitive files, .graphifyignore patterns)
- Parallel file processing with Rayon
- Content hashing for incremental detection
- AST parsing via tree-sitter
- LLM semantic extraction (optional)
- Louvain clustering algorithm
- HTML visualization + graph.json output
- Progress tracking with indicatif

#### Add (`src/commands/add.rs`) ✅
Add external sources to existing graph:
- Source classification (local file, URL, arXiv paper, tweet, PDF)
- Incremental cache system with SHA256 hashing
- Author/contributor attribution
- Automatic deduplication by source URL
- Upsert semantics (updates existing, creates new)

#### Query (`src/commands/query.rs`) ✅
Graph traversal and semantic search:
- Subcommands: `search`, `path`, `explain`
- BFS/DFS traversal with token budget enforcement
- Keyword-based node search with confidence scoring
- Community pattern matching
- Query memory persistence to `memory/` directory
- Compact output formatting for LLM context injection

#### Report (`src/commands/report.rs`) ✅
Generate GRAPH_REPORT.md with insights:
- God nodes detection (degree centrality, betweenness, PageRank)
- Community summaries (size, cohesion, major entities)
- Surprising connections (cross-community high-confidence edges)
- Suggested questions for graph exploration
- Gap detection (isolated nodes, thin communities, high ambiguity)
- Optional graph diff/snapshot comparison

#### Watch (`src/commands/watch.rs`) ✅
Incremental file system watcher:
- Cross-platform support (macOS/Linux/Windows)
- Configurable debounce (default 500ms)
- Event filtering (skip output directories, hidden files)
- Incremental rebuild on file changes
- Graceful Ctrl+C shutdown

#### Lint (`src/commands/lint.rs`) ✅
Graph health checks and validation:
- Dangling edge detection
- Isolated node detection
- Thin community detection (< 3 nodes)
- Ambiguity ratio checks (> 20% low-confidence edges)
- Schema validation (empty ids, invalid confidence)
- Auto-fix mode (`--fix`)
- Health score calculation (0-100)
- CI integration ready (exit code 0 = healthy)

#### Export (`src/commands/export.rs`) ✅
Multi-format graph export:
- **JSON** — Full graph with metadata
- **HTML** — Interactive vis.js visualization with physics simulation
- **GraphML** — Neo4j/Cytoscape import format
- **Obsidian** — Full vault with YAML frontmatter, Dataview queries, bridge nodes, inter-community edges, `.obsidian/graph.json` color groups
- **SVG** — Static diagram via graphviz
- **Neo4j** — Cypher script for bulk import

#### Spec (`src/commands/spec.rs`) ✅
Declarative wiki structure: generates community articles, god node articles, and index.md.

### File Discovery (`src/commands/build_discovery.rs`) ✅

File traversal, classification, and filtering:
- Supports 26 file extensions across 19 languages (+ 10 video/audio extensions when `--features video` enabled)
- Smart filtering (node_modules, .git, venv, __pycache__, .env, credentials)
- Content hashing strategy for incremental detection
- Respects `.graphifyignore` with glob patterns

### Parser Module (`src/parser/`) ✅

Tree-sitter AST extraction for 19 languages:

**Supported Languages:**
- Rust, Python, TypeScript/JavaScript, Go, Java, C, C++, Ruby, C#, Scala, PHP, Swift, Lua, Zig, PowerShell, Elixir, Objective-C, Kotlin, Julia

**Extraction per language:**
- Comments with context
- Function signatures & class definitions
- Variable declarations & imports
- Method calls & references
- Type annotations

Main API:
- `Parser::new()` — thread-safe per-language parsers
- `parse_file()` — entry point returns structured entities

### Cluster Module (`src/cluster/`) ✅

Community detection via Louvain algorithm:

#### `src/cluster/louvain.rs` ✅
Louvain community detection:
- Phase 1: Local node moves to maximize modularity gain
- Phase 2: Community aggregation into super-nodes
- Repeats until convergence (gain < 0.001)
- Oversized community splitting (> 25% of graph)
- Deterministic with fixed iteration order

#### `src/cluster/cohesion.rs` ✅
Community quality scoring:
- `modularity()` — overall graph Q score
- `cohesion_score()` — per-community density

### Ingest Module (`src/ingest/`) ✅

Source ingestion engine for `add` command:

- **url.rs** — Fetch URL via reqwest, convert HTML→text with scraper
- **arxiv.rs** — Parse arXiv ID, fetch Atom API, extract metadata
- **tweet.rs** — Twitter oEmbed API, extract text from HTML
- **pdf.rs** — Basic text extraction via byte-scan
- **docx.rs**, **xlsx.rs** — Document extraction (zip + quick-xml + calamine)
- **cache.rs** — IncrementalCache with SHA256 hashing, persistence
- **mod.rs** — SourceKind dispatcher, public ingest API

### Transcribe Module (`src/transcribe.rs` - feature-gated) 🎬

Video/audio transcription for optional `--features video` support:

- **mod.rs** — Public API: `transcribe_all()`, `build_whisper_prompt()`
- **Features:**
  - Detects video/audio files (10 extensions: `.mp4`, `.mov`, `.webm`, `.mkv`, `.avi`, `.m4v`, `.mp3`, `.wav`, `.m4a`, `.ogg`, `.flac`)
  - Transcribes via Whisper CLI (requires `whisper` on PATH)
  - Downloads remote videos via yt-dlp (optional, requires `yt-dlp` on PATH)
  - Content caching with SHA256 hashing
  - Domain-aware prompts built from god nodes
  - Graceful error handling (skips unavailable tools)
- **Configuration** via environment variables:
  - `GRAPHIFY_WHISPER_MODEL` — Model size (default: `base`)
  - `GRAPHIFY_WHISPER_PROMPT` — Custom transcription prompt
  - `GRAPHIFY_WHISPER_LANG` — Language code (default: `en`)
- **Integration:** Video files transcribed to temp documents, fed into LLM extraction pipeline
- **Tests:** 5 unit tests (prompt building, URL detection, file classification)

### LLM Module (`src/llm/`) ⚠️

Semantic extraction via Claude/OpenAI:

- **mod.rs** — LlmClient trait, ExtractionMode, ExtractionResult
- **client.rs** — AnthropicClient implementation, OpenAI support
- **prompt.rs** — System + user prompt templates (normal + deep modes)
- **extraction.rs** — JSON response parsing, validation
- **token_tracker.rs** — Thread-safe token budget tracking
- **openai.rs** — OpenAI API implementation (alternative to Anthropic)
- **labeling.rs** — Community label generation via LLM

Features:
- Async HTTP calls with 30s timeout
- Retry logic: 429/5xx with exponential backoff (3 retries)
- Input truncation at 100K chars for performance
- Token budget tracking per file + aggregate
- Graceful degradation when API key missing
- Community labeling for improved reporting + visualization

### Report Module (`src/report/`) ✅

GRAPH_REPORT.md generation:

- **mod.rs** — Report assembler, main entry point
- **god_nodes.rs** — Top N nodes by centrality metrics
- **community_summary.rs** — Per-community statistics
- **surprising.rs** — Cross-community edge detection
- **questions.rs** — Discovery-driven Q&A generation
- **gaps.rs** — Graph inconsistency detection
- **graph_diff.rs** — Snapshot comparison for drift analysis

### Export Module (`src/export/`) ✅

Multi-format graph export implementations:

- **mod.rs** — ExportFormat enum, format dispatcher
- **json.rs** — Full serialization with metadata
- **html.rs** — Interactive vis.js visualization
- **graphml.rs** — Neo4j/Cytoscape XML format
- **obsidian.rs** — Markdown vault structure
- **svg.rs** — Static diagram via graphviz
- **neo4j.rs** — Cypher script generation

### Utils (`src/utils/`) ✅

- **security.rs** — URL validation, path traversal prevention, label sanitization
- **tokenizer.rs** — Token counting for LLM budget management

## Test Structure

### E2E Test Coverage (539 tests)

| Module | Tests | Status |
|--------|-------|--------|
| Unit tests | 198 | ✅ |
| `e2e_build.rs` | 16 | ✅ |
| `e2e_parser.rs` | 18 | ✅ (1 ignored) |
| `e2e_clustering.rs` | 16 | ✅ |
| `e2e_export.rs` | 17 | ✅ |
| `e2e_report.rs` | 17 | ✅ |
| `e2e_graph.rs` | 33 | ✅ |
| `e2e_query.rs` | 10 | ✅ |
| `e2e_lint.rs` | 15 | ✅ |
| `e2e_watch.rs` | 13 | ✅ |
| `e2e_add.rs` | 7 | ✅ (3 network-ignored) |
| `e2e_incremental.rs` | 5 | ✅ (1 ignored) |
| `e2e_pipeline.rs` | 3 | ✅ |
| `e2e_cli.rs` | 14 | ✅ |
| `e2e_confidence.rs` | 8 | ✅ (NEW) |
| `e2e_semantic.rs` | 6 | ✅ (NEW) |
| `e2e_multilang.rs` | 7 | ✅ (NEW) |
| `e2e_llm_integration.rs` | 6 | ✅ (9 ignored, require API keys) |
| **TOTAL** | **539** | ✅ **PASSING** |

### Test Helpers
- `tests/common/mod.rs` — Shared fixtures and utilities
- `tests/fixtures/` — Sample projects and test data

## Key Dependencies

| Crate | Purpose |
|-------|---------|
| `petgraph` | Core graph data structure |
| `tree-sitter` + language bindings | AST parsing (19 languages) |
| `tokio` | Async runtime |
| `clap` | CLI argument parsing (derive) |
| `serde` / `serde_json` | Serialization |
| `rayon` | Parallel processing |
| `walkdir` | File traversal |
| `sha2` | Content hashing |
| `tracing` | Structured logging |
| `indicatif` | Progress bars |
| `reqwest` | HTTP client (URLs, LLM APIs) |
| `async-trait` | Trait support for async |
| `scraper` | HTML parsing (URL ingestion) |
| `neo4rs` | Neo4j driver (optional feature) |
| `regex`, `glob` | Pattern matching |
| `notify-debouncer-mini` | File system watching |
| `pdf-extract`, `calamine`, `quick-xml` | Document extraction |

## Development Workflow

### Running Tests
```bash
# All tests
cargo test

# Unit tests only
cargo test --lib

# E2E tests only
cargo test --test '*'

# With output
cargo test -- --nocapture
```

### Building
```bash
# Check compilation
cargo check

# Build release
cargo build --release

# Run with debug logging
RUST_LOG=debug cargo run -- build .
```

### Code Quality
```bash
# Format
cargo fmt

# Lint
cargo clippy --release
```

## Next Steps for Contributors

1. **Start here:** Read [contributing.md](./contributing.md) for setup and workflow
2. **Design philosophy:** Check [SPEC (v1.0).md](./SPEC%20(v1.0).md) for project vision
3. **Architecture:** Review [system-architecture.md](./system-architecture.md) for technical deep-dives

## Additional Resources

- **Roadmap:** [development-roadmap.md](./development-roadmap.md) — Phase progress and timeline
- **Changelog:** [project-changelog.md](./project-changelog.md) — Release history
