# Codebase Summary - graphify-rs

## Project Overview
Graphify-rs is a blazing-fast knowledge graph builder written in Rust. It processes code, documents, papers, and images to extract relationships and build interactive knowledge graphs. Single static binary, zero runtime dependencies.

**Current Status:** ~75% feature parity (phases 1-9 complete + Phase 1B starting) | 2,900+ LOC | 236 active E2E tests

## Module Breakdown

### Core Modules

#### `src/lib.rs`
Public API re-exports for the library. Exposes main types and functions.

#### `src/main.rs`
Entry point. Handles async command dispatch and error handling.

#### `src/cli.rs`
Clap derive CLI definition. Defines all 8 commands and their arguments:
- `build`, `add`, `query`, `report`, `watch`, `spec`, `lint`, `export`
- Install subcommand: supports `cursor`, `trae`, `trae-cn` platforms

#### `src/config.rs`
GlobalConfig struct with CLI > env > file > defaults precedence.
- `GRAPHIFY_OUTPUT`, `GRAPHIFY_JOBS` environment variables
- `LlmConfig` struct: api_key, model, base_url, max_tokens (Phase 1B)
  - Load from `graphify.toml` [llm] section
  - All fields Option + serde(default) for graceful degradation
  - API key via env (ANTHROPIC_API_KEY) or llm.api_key in config
- Config file support: `./graphify.toml` or `~/.config/graphify-rs/config.toml`

#### `src/error.rs`
Error types using `thiserror` and `anyhow`.
- `GraphifyError` — application errors
- `ParserError` — parser-specific errors

### Graph Module (`src/graph/`)

#### `src/graph/mod.rs`
**KnowledgeGraph** — petgraph StableDiGraph wrapper.

Implemented methods (Phase 1-8):
- `new()` — create empty graph
- `add_node()`, `add_edge()` — basic operations
- `get_node()`, `node_weight()` — node access
- `set_community()` — assign community ID (Phase 3)
- `node_ids()`, `node_indices()` — node enumeration (Phase 3)
- `edge_weight()`, `edges()` — edge access (Phase 3)
- `node_id()`, `get_node_index()` — lookup utilities (Phase 3)
- `upsert_node()` — efficient node update/insert for watch mode (Phase 8)
- `to_json()` — serialization

Planned methods (future phases):
- `neighbors()`, `in_edges()`, `out_edges()` — traversal
- `remove_node()`, `remove_edge()` — modification

#### `src/graph/types.rs`
**Node** — attributes: id, name, kind, metadata, **community** (Phase 3)
**Edge** — source, target, kind, confidence, metadata

**NodeKind:** Code, Document, Paper, Image
**EdgeKind:** Structural (Contains, Calls, Imports, Extends, Implements, Inherits, Overrides, TypeAnnotation, FunctionSignature) + Semantic (Cites, ConceptuallyRelatedTo, HasExample, HasProperty)
**Confidence:** Extracted (1.0), Inferred (0.4-0.9), Ambiguous (0.1-0.3)

### Commands Module (`src/commands/`)

#### `src/commands/build.rs` **[COMPLETE - Phase 2+3]**
Build knowledge graph from directory.
- File discovery, classification, filtering
- Parallel file processing (Rayon)
- Content hashing (incremental detection)
- **Parser integration** (Phase 2)
- **LLM extraction** (Phase 1B): After parser, before clustering
- **Clustering pipeline** (Phase 3): After LLM, before save
- HTML visualization generation
- Progress bar output

#### `src/commands/add.rs` **[COMPLETE - Phase 9]**
Add URL, file, paper, or tweet to existing graph.
- Loads existing graph, classifies source, ingests via dispatcher
- Supports: local files, URLs, arXiv papers, tweets, PDFs
- Upserts nodes with author/contributor metadata
- Dedup by source URL (updates existing instead of duplicate)

#### `src/commands/query.rs` **[COMPLETE - Phase 6]**
Graph traversal and semantic search with BFS/DFS.

#### `src/commands/query/mod.rs`
Query command orchestration, CLI arguments, community pattern parsing.

#### `src/commands/query/query_search.rs`
Keyword-based node search with scoring (full label match = 1.0, partial keyword = 0.5).

#### `src/commands/query/query_traversal.rs`
BFS/DFS traversal with token budget enforcement, community lookup by ID.

#### `src/commands/query/query_format.rs`
Compact NODE/EDGE output formatting for LLM context injection. Query memory save to `memory/` directory.

#### `src/commands/report.rs` **[COMPLETE - Phase 5]**
Generate GRAPH_REPORT.md with:
- God nodes (highest degree, betweenness)
- Community summaries
- Surprising connections

#### `src/commands/watch.rs` **[COMPLETE - Phase 8]**
Watch mode for incremental updates.

#### `src/commands/watch/mod.rs`
Watch command orchestration, watcher setup with configurable debounce, async event loop coordination.

#### `src/commands/watch/watch_events.rs`
Event filtering and classification. Filters output directories, hidden files, non-supported extensions. Classifies events as new/modify/delete.

#### `src/commands/watch/watch_handler.rs`
Change handler for incremental rebuild. Updates graph with new/modified files, removes deleted nodes, manages incremental cache strategy.

#### `src/commands/spec.rs` **[PLANNED - Future]**
Ingest graph into declarative wiki structure.

#### `src/commands/lint.rs` **[COMPLETE - Phase 7]**
Graph health checks and validation framework.

#### `src/commands/lint/mod.rs`
Lint command orchestration with CLI arguments and main execution.

#### `src/commands/lint/lint_checks.rs`
5 core checks: dangling edges, schema validation, isolated nodes, thin communities, ambiguity ratio.

#### `src/commands/lint/lint_fixes.rs`
Auto-fix implementation: remove dangling edges, assign isolated nodes to nearest community.

#### `src/commands/lint/lint_report.rs`
Structured [ERROR]/[WARN]/[INFO] output formatting with health score (0-100) calculation and exit code handling.

#### `src/commands/export.rs` **[COMPLETE - Phase 4]**
Multi-format export command with format validation and graph loading.
- Supports: JSON, HTML, GraphML, Obsidian, SVG, Neo4j
- Automatic format detection from extension
- Error handling for invalid formats

### Build Discovery Module (`src/commands/build_discovery.rs`) **[COMPLETE - Phase 2]**
File traversal, classification, and filtering.
- Supports: Markdown, Rust, Python, TypeScript, Go, Java, C, C++, Ruby, C#, Scala, PHP, Swift, Lua, Zig, PowerShell, Elixir, Objective-C, Kotlin, Julia, JSON, YAML, TOML, plaintext (24 file extensions total)
- Filters: `.env`, credentials, node_modules, `.git`, venv, __pycache__
- Hashing strategy for incremental detection

### Ingest Module (`src/ingest/`) **[COMPLETE - Phase 9]**

#### `src/ingest/mod.rs` **[COMPLETE - Phase 9]**
Public API for source ingestion. Routes to language-specific handlers.
- `SourceKind` enum: LocalFile, Url, Arxiv, Tweet, Pdf
- `classify_source(source)` → pattern matching on URL/path
- `ingest_source(source, graph, config)` → dispatcher to handlers

#### `src/ingest/url.rs` **[COMPLETE - Phase 9]**
URL fetching + HTML-to-text conversion.
- `fetch_url(url)` → reqwest with 10s timeout
- HTML stripping via scraper crate, handles redirects/404

#### `src/ingest/arxiv.rs` **[COMPLETE - Phase 9]**
arXiv API integration for paper metadata.
- `fetch_arxiv(url)` → parses arXiv ID, fetches Atom API
- Returns: title, summary, authors

#### `src/ingest/tweet.rs` **[COMPLETE - Phase 9]**
Twitter oEmbed API integration.
- `fetch_tweet(url)` → oEmbed API, extracts text from HTML

#### `src/ingest/pdf.rs` **[COMPLETE - Phase 9]**
Basic PDF text extraction.
- `extract_pdf_text(path)` → byte-scan for text between BT/ET markers
- Fallback: returns filename if extraction fails

#### `src/ingest/cache.rs` **[COMPLETE - Phase 9]**
Incremental cache for fast rebuilds.
- `IncrementalCache` struct: version, HashMap<path, CacheEntry>
- `load()`, `save()` → JSON persistence at `.graphify_cache.json`
- `is_unchanged()` → SHA256 + mtime check
- `removed_files()` → detects deleted files for cleanup

### Parser Module (`src/parser/`) **[COMPLETE - Phase 2]**

#### `src/parser/mod.rs` **[COMPLETE - Phase 2]**
Public API for parsing. Routes to language-specific parsers.
- `Parser::new()` — thread-safe parser per language
- `parse_file()` — entry point
- Returns: comments, function signatures, class definitions, variable declarations
- Supports 17 languages (23 file extensions total)

#### Language-Specific Parsers (Tree-sitter based)
- **Rust** (`src/parser/rust.rs`) **[COMPLETE]**
- **Python** (`src/parser/python.rs`) **[COMPLETE]**
- **TypeScript/JavaScript** (`src/parser/typescript.rs`) **[COMPLETE]**
- **Go** (`src/parser/go.rs`) **[COMPLETE]**
- **Java** (`src/parser/java.rs`) **[COMPLETE]**
- **C** (`src/parser/c.rs`) **[COMPLETE]**
- **C++** (`src/parser/cpp.rs`) **[COMPLETE]**
- **Ruby** (`src/parser/ruby.rs`) **[NEW - Phase 2]**
- **C#** (`src/parser/csharp.rs`) **[NEW - Phase 2]**
- **Scala** (`src/parser/scala.rs`) **[NEW - Phase 2]**
- **PHP** (`src/parser/php.rs`) **[NEW - Phase 2]**
- **Swift** (`src/parser/swift.rs`) **[NEW - Phase 2]**
- **Lua** (`src/parser/lua.rs`) **[NEW - Phase 2]**
- **Zig** (`src/parser/zig.rs`) **[NEW - Phase 2]**
- **PowerShell** (`src/parser/powershell.rs`) **[NEW - Phase 2]**
- **Elixir** (`src/parser/elixir.rs`) **[NEW - Phase 2]**
- **Objective-C** (`src/parser/objc.rs`) **[NEW - Phase 2]**
- **Kotlin** (`src/parser/kotlin.rs`) **[NEW - Phase 2]**
- **Julia** (`src/parser/julia.rs`) **[NEW - Phase 2]**

### Cluster Module (`src/cluster/`) **[COMPLETE - Phase 3]**

#### `src/cluster/mod.rs` **[COMPLETE - Phase 3]**
Public API for clustering.
- `cluster_graph(&mut KnowledgeGraph)` — main entry point
- Handles graph validation, undirected adjacency construction
- Coordinates Louvain algorithm + oversized community splitting

#### `src/cluster/louvain.rs` **[COMPLETE - Phase 3]**
Louvain community detection algorithm.
- Phase 1: Local node moves to maximize modularity gain
- Phase 2: Community aggregation into super-nodes
- Repeats until convergence (modularity gain < 0.001)
- Oversized community splitting (> 25% of graph)
- Deterministic with fixed iteration order
- Returns: `Vec<(NodeIndex, u32)>` community assignments

#### `src/cluster/cohesion.rs` **[COMPLETE - Phase 3]**
Scoring functions for community quality.
- `modularity()` — overall graph modularity Q score
- `cohesion_score()` — per-community density (actual_edges / max_possible_edges)

### LLM Module (`src/llm/`) **[IN PROGRESS - Phase 1B]**

#### `src/llm/mod.rs` **[IN PROGRESS - Phase 1B]**
Public API for LLM-based semantic extraction.
- `LlmClient` trait for pluggable LLM backends
- `ExtractionMode` enum (Normal, Deep)
- `ExtractionResult` struct (nodes, edges)
- Thread-safe async API with reqwest

#### `src/llm/client.rs` **[IN PROGRESS - Phase 1B]**
**AnthropicClient** — Claude API implementation.
- Async HTTP calls via reqwest with 30s timeout
- Retry logic: 429/5xx with exponential backoff (3 retries)
- Token budget tracking (thread-safe accumulator)
- API key from env (ANTHROPIC_API_KEY) or config

#### `src/llm/prompt.rs` **[IN PROGRESS - Phase 1B]**
System + user prompt templates.
- Normal mode: Conservative semantic extraction
- Deep mode: Aggressive inference + concept linking
- JSON response format spec
- Includes preamble for domain awareness

#### `src/llm/extraction.rs` **[IN PROGRESS - Phase 1B]**
JSON response parsing and validation.
- Parse Claude's JSON response
- Extract nodes (id, name, kind)
- Extract edges (source, target, kind)
- Handle malformed responses gracefully

#### `src/llm/token_tracker.rs` **[IN PROGRESS - Phase 1B]**
Thread-safe token accumulator.
- Track input + output tokens per API call
- Atomic counter updates
- Budget enforcement (halt if exceeded)
- Per-file + aggregate statistics

### Report Module (`src/report/`) **[COMPLETE - Phase 5]**

#### `src/report/mod.rs`
**Report assembler** — Main entry point for report generation.
- `generate_report()` — Dispatcher that coordinates all report components
- `--diff` flag for graph snapshot comparison
- Constructs GRAPH_REPORT.md with sections for god nodes, community summaries, gaps, questions, and diffs

#### `src/report/god_nodes.rs`
**Top N nodes analysis** — Identifies influential nodes by multiple centrality metrics.
- Filters out "Contains-only" hubs (pure structural nodes with no semantic edges)
- Ranks by degree centrality (in+out edges)
- Betweenness centrality calculation for bridge nodes
- PageRank scoring for prominence
- Returns top 10 nodes with explanations

#### `src/report/surprising.rs`
**Cross-community edge detection** — Finds unexpected relationships.
- High-confidence edges between distant/sparse communities
- Detects novel patterns that violate local clustering
- Returns ranked list of surprising connections

#### `src/report/community_summary.rs`
**Per-community statistics** — Aggregates metrics for each community.
- Community size, edge count, internal cohesion
- `cohesion_score()` calculation (actual_edges / max_possible_edges)
- Major entities per community (god nodes filtered by community)
- Average confidence level per community

#### `src/report/questions.rs`
**Discovery-driven question generation** — Generates Q&A starters via graph exploration.
- Walks graph directly to find AMBIGUOUS edges, bridge nodes, INFERRED edges, isolated nodes
- Combined with template-based questions for parameterized exploration
- Encourages discovery of relationships and anomalies

#### `src/report/gaps.rs`
**Graph inconsistency detection** — Identifies quality issues.
- Isolated nodes (no edges)
- Thin communities (< 3 nodes)
- High ambiguity ratio (low-confidence edges)
- Hyperedges (nodes with many weak edges)
- Returns severity levels and remediation hints

#### `src/report/graph_diff.rs`
**Graph snapshot comparison** — Compares two graph versions.
- Loads old graph snapshot (--diff OLD_GRAPH.json)
- Detects new/removed nodes and edges
- Calculates community drift metrics
- Reports structural changes for drift analysis

### Export Module (`src/export/`) **[COMPLETE - Phase 4]**

#### `src/export/mod.rs`
Public API for exporting graphs in multiple formats.
- `ExportFormat` enum (JSON, HTML, GraphML, Obsidian, SVG, Neo4j)
- Format dispatcher with error handling

#### `src/export/json.rs`
Full graph serialization with community metadata.
- Nodes with all attributes (id, name, kind, community ID, metadata)
- Edges with confidence scores and source/target references
- Direct serde serialization

#### `src/export/html.rs`
Interactive vis.js force-directed graph visualization.
- Community-based node coloring
- Physics simulation for layout
- Node/edge filtering and interactivity
- Embedded JavaScript + CSS (single file)

#### `src/export/graphml.rs`
GraphML XML format for Neo4j/Cytoscape import.
- Graph structure with typed nodes/edges
- Community ID attributes
- Edge confidence in metadata
- Valid GraphML schema

#### `src/export/obsidian.rs`
Markdown vault structure for personal knowledge management.
- One markdown file per node
- Wiki-link format (`[[node-name]]`) for relationships
- Frontmatter metadata (community, kind, confidence)
- Directory structure by node type

#### `src/export/svg.rs`
Static SVG diagram via graphviz dot format.
- Neato/fdp force-directed layout
- Community-based node coloring
- Edge labels with confidence scores
- Export to scalable vector format

#### `src/export/neo4j.rs`
Neo4j Cypher script generation.
- CREATE commands for nodes with community labels
- MERGE edges with confidence properties
- Bulk import-ready script format
- Comment with import instructions

### Commands Module (`src/commands/build_llm_extraction.rs`) **[IN PROGRESS - Phase 1B]**
LLM extraction step in build pipeline.
- Orchestrates file filtering (non-code files)
- Coordinates prompt generation + API calls
- Manages retries and error handling
- Integrates with token tracker
- Upserts semantic nodes/edges into graph

### LLM Module (`src/llm/`) **[PLANNED - Future]**
LLM integration (Claude, OpenAI, llama.cpp, Candle).

### Ingest Module (`src/ingest/`) **[PLANNED - Phase 9]**
Incremental ingestion engine for the `add` command.

### Utils (`src/utils/`) **[PARTIAL]**
Shared utilities.

## Test Structure

### E2E Tests (`tests/e2e_*.rs`)
- `e2e_cli.rs` — 5 tests (CLI argument parsing)
- `e2e_build.rs` — 13 tests (file discovery, hashing, graph creation, modes)
- `e2e_parser.rs` — 19 tests (multi-language parsing)
- `e2e_clustering.rs` — **8 tests ACTIVE** (Phase 3 complete)
- `e2e_export.rs` — **14 tests ACTIVE** (Phase 4 complete)
- `e2e_report.rs` — **8 tests ACTIVE** (Phase 5 complete)
- `e2e_query.rs` — **10 tests ACTIVE** (Phase 6 complete)
- `e2e_lint.rs` — **10 tests ACTIVE** (Phase 7 complete)
- `e2e_watch.rs` — **8 tests ACTIVE** (Phase 8 complete)
- `e2e_llm_integration.rs` — **E2E tests ACTIVE** (Anthropic + OpenAI, run with --ignored)
- `e2e_add.rs` — 16 tests (pending, Phase 9)
- `e2e_incremental.rs` — 1 test (pending, Phase 9)
- `e2e_security.rs` — 3 tests (pending, Phase 10)
- `e2e_discovery.rs` — 1 test (pending, Phase 10)
- `e2e_pipeline.rs` — 1 test (pending, Phase 11)

### Test Helpers (`tests/common/mod.rs`)
Shared fixtures and utilities.

## Key Dependencies
- **petgraph** — Graph data structure
- **tree-sitter** — AST parsing (17 languages, 23 file extensions)
- **tokio** — Async runtime
- **clap** — CLI argument parsing
- **serde/serde_json** — Serialization
- **rayon** — Parallel processing
- **walkdir** — File traversal
- **sha2** — Content hashing
- **tracing** — Structured logging
- **indicatif** — Progress bars

## Recent Changes (Phase 1B - In Progress)
- ⏳ LLM module with 5 submodules (mod, client, prompt, extraction, token_tracker)
- ⏳ AnthropicClient implementation via reqwest
- ⏳ System/user prompt templates (normal + deep modes)
- ⏳ Exponential backoff retry logic (429+5xx, 3 retries)
- ⏳ Input truncation at 100K chars, SVG skip
- ⏳ Thread-safe token budget tracking
- ⏳ Integration into build pipeline (build_llm_extraction.rs)
- ⏳ Config support: llm.api_key, llm.model, llm.base_url, llm.max_tokens
- ⏳ Graceful degradation when API key missing

## Previous Phase (Phase 8)
- ✅ Watch module with 3 submodules (mod, watch_events, watch_handler)
- ✅ File system watcher with cross-platform support and configurable debounce
- ✅ Incremental rebuild on file changes (new/modify/delete)
- ✅ Fast code-only rebuild path (AST re-extraction without LLM)
- ✅ Event filtering (output directories, hidden files, non-supported extensions)
- ✅ Graceful Ctrl+C shutdown with cleanup
- ✅ `upsert_node()` method for efficient watch updates
- ✅ 8 E2E watch tests activated (all edge cases covered)

## Next Phase (Phase 2 of LLM / Phase 1B+)
- Semantic extraction on document corpus
- LLM edge confidence scoring
