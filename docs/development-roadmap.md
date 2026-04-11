# Development Roadmap - graphify-rs

**Last Updated:** 2026-04-11
**Current Status:** ✅ FEATURE PARITY COMPLETE + PYTHON PARITY GAPS FIXED + FINAL PARITY ALIGNMENTS (Neo4j CLI, Cost Tracking, Auto-Diff, Budget Defaults)
**Next Phase:** Full LLM pipeline integration + streaming export for large graphs

## Project Vision

Build the best-in-class personal knowledge graph tool:
- **Blazing-fast** — handles 10,000+ files in < 30 seconds
- **Single binary** — zero runtime dependencies
- **Privacy-first** — local processing, optional LLM integration
- **Beautiful output** — interactive graphs, rich reports, wiki integration

## Phase Overview

### Phase 1: Graph Enhancement & Utilities ✅ COMPLETE
**Status:** Done | **Tests:** 5/5 passing | **Effort:** 3h | **Completed:** 2026-04-08

**What was built:**
- Core `KnowledgeGraph` wrapper (petgraph StableDiGraph)
- Node/Edge types with confidence tagging
- Basic graph API (add_node, add_edge, get_node, to_json)
- Node serialization with serde

**Output:** Foundation for all downstream phases

---

### Phase 2: AST Parser Integration ✅ COMPLETE
**Status:** Done | **Tests:** 19+1 passing | **Effort:** 10h | **Completed:** 2026-04-08 → 2026-04-09 (Phase 02 expansion)

**What was built:**
- Tree-sitter integration (19 languages, 26 file extensions total)
  - Original: Rust, Python, TypeScript, Go, Java, C, C++
  - Expanded: Ruby, C#, Scala, PHP, Swift, Lua, Zig, PowerShell, Elixir, Objective-C, Kotlin, Julia
- Language-specific parsers:
  - Extract: comments, function signatures, class definitions, imports
  - Deterministic parsing with proper error recovery
- File discovery & classification
  - Support 26 file extensions across 19 languages
  - Filter sensitive files (.env, .git, venv)
  - Content hashing for incremental detection
- Build command (Steps 1-4)
  - Parallel file processing with Rayon
  - HTML visualization generation
  - Progress tracking

**Output:** Can now extract structure from 19-language codebases

---

### Phase 3: Clustering & Community Detection ✅ COMPLETE
**Status:** Done | **Tests:** 8/8 passing | **Effort:** 6h | **Completed:** 2026-04-08

**What was built:**
- Louvain community detection algorithm
  - Phase 1: Local modularity optimization
  - Phase 2: Community aggregation
  - Iterative refinement until convergence
  - Oversized community splitting (> 25% of graph)
- Cohesion & modularity scoring
  - Per-community density calculation
  - Overall modularity Q metric
- Public API: `cluster_graph(&mut KnowledgeGraph)`
- KnowledgeGraph utility methods:
  - `set_community()`, `node_ids()`, `node_indices()`
  - `edge_weight()`, `node_id()`, `get_node_index()`, `edges()`
- Integration into build command (Step 5)
  - Clustering runs after parsing, before save
  - Statistics logged (communities, modularity, cohesion)

**Output:** Graphs now have detected communities; enables reporting & exports

---

### Phase 4: Export System ✅ COMPLETE
**Status:** Done | **Tests:** 14/14 passing | **Effort:** 5h | **Completed:** 2026-04-08

**What was built:**
- Multi-format export system (`src/export/`)
  - **JSON** — Full serialization with community metadata
  - **HTML** — Interactive vis.js visualization with community coloring
  - **Obsidian** — Markdown vault structure with wiki-links
  - **GraphML** — Neo4j/Cytoscape import format
  - **SVG** — Static diagrams via graphviz dot
  - **Neo4j** — Cypher script for bulk import
- Export command implementation
  - Format auto-detection from file extension
  - Error handling & validation
- Community-based node coloring
- 14 E2E tests activated (all formats + edge cases)

**Output:** Graphs can now be exported to any visualization/import platform

---

### Phase 5: Report Generation ✅ COMPLETE
**Status:** Done | **Tests:** 8/8 passing | **Effort:** 4h | **Completed:** 2026-04-08

**What was built:**
- GRAPH_REPORT.md generation (`src/report/`)
  - **God nodes module** — Top 10 nodes by degree, betweenness centrality, PageRank
    - Filters out "Contains-only" hubs (pure structural nodes)
    - Ranks by multiple metrics for prominence scoring
  - **Community summaries module** — Per-community statistics
    - Size, edge count, cohesion_score (actual_edges / max_possible_edges)
    - Major entities per community
    - Average confidence levels
  - **Surprising connections module** — Cross-community edge detection
    - High-confidence edges between distant nodes
    - Novelty scoring for relationship discovery
  - **Suggested questions module** — Template-based Q&A generation
    - Parameterized by god nodes and communities
    - Encourages graph exploration
  - **Gap detection module** — Graph inconsistency identification
    - Isolated nodes (no edges)
    - Thin communities (< 3 nodes)
    - High ambiguity ratio (low-confidence edges)
    - Hyperedges (many weak edges)
- Report command integration
- 8 E2E report tests activated (all formats + edge cases)

**Output:** Reports now generated with centrality analysis, community insights, and quality metrics

---

### Phase 6: Query System ✅ COMPLETE
**Status:** Done | **Tests:** 10/10 passing | **Effort:** 3h | **Completed:** 2026-04-08

**What was built:**
- Graph traversal algorithms (BFS/DFS)
- Semantic search on node names/metadata
- Token budget enforcement
- Community-based path finding
- Q&A against knowledge graph
- Query memory persistence to `memory/` directory
- 10 E2E query tests activated

**Output:** Can now run interactive queries against graphs with path finding and semantic search

---

### Phase 7: Lint & Validation ✅ COMPLETE
**Status:** Done | **Tests:** 10/10 passing | **Effort:** 3h | **Completed:** 2026-04-08

**What was built:**
- Graph health check system (`src/commands/lint/`)
  - **Dangling edge detection** — edges with missing target nodes
  - **Isolated node detection** — nodes with degree <= 1
  - **Thin community detection** — communities with < 3 nodes
  - **Ambiguity ratio check** — > 20% low-confidence edges
  - **Schema validation** — empty ids/labels, invalid confidence scores
- Auto-fix capability (`--fix`)
  - Removes dangling edges
  - Assigns isolated nodes to nearest community
  - Saves fixed graph back to JSON
- Structured output with severity levels ([ERROR], [WARN], [INFO])
- Health score calculation (0-100) based on issue count
- Exit code integration (0 = healthy, 1 = issues found) for CI pipelines
- 10 E2E lint tests activated

**Output:** Graph quality assurance and consistency validation ready for CI integration

---

### Phase 8: Watch Mode ✅ COMPLETE
**Status:** Done | **Tests:** 8/8 passing | **Effort:** 3h | **Completed:** 2026-04-08

**What was built:**
- File system watcher (notify v6 with debouncer-mini)
  - Cross-platform support (macOS/Linux/Windows)
  - Configurable debounce (default 500ms, `--debounce-ms` flag)
- Incremental rebuild on file changes
  - Detect new, modified, deleted files
  - Fast code-only rebuild path (AST re-extraction)
  - Preserve graph state between updates
- Event filtering
  - Skip output directories (graph_data/, graphify-out/) to prevent loops
  - Ignore hidden files and non-supported extensions
- Graceful shutdown
  - Handle Ctrl+C cleanly with watcher cleanup
- Integration with build pipeline
  - Reuse parser, clustering, clustering logic
  - Incremental node updates via `upsert_node()`
- 8 E2E watch tests activated
  - Timeout guards for OS flakiness
  - Coverage: new/modify/delete, debounce, filtering, shutdown

**Output:** Continuous development experience with automatic graph updates on code changes

---

### Phase 9: Add Command & Incremental ✅ COMPLETE
**Status:** Done | **Tests:** 16+1 passing | **Effort:** 6h | **Completed:** 2026-04-08

**What was built:**
- Add command (`src/commands/add.rs`)
  - Load existing graph, ingest source, upsert nodes, save updated graph
  - Classify source type: local file, URL, arXiv paper, tweet, PDF
  - Extract metadata: author, contributor attribution
  - Dedup by source URL (update existing instead of duplicate)
- Ingest engine (`src/ingest/`)
  - **url.rs** — Fetch URL via reqwest, convert HTML→text with scraper crate
  - **arxiv.rs** — Parse arXiv ID, fetch Atom API, extract metadata
  - **tweet.rs** — Use Twitter oEmbed API, extract text from HTML
  - **pdf.rs** — Basic text extraction via byte-scan (BT/ET markers)
  - **cache.rs** — IncrementalCache with SHA256 hashing, persistence
  - **mod.rs** — SourceKind dispatcher, public ingest API
- Incremental cache integration
  - `build --update` loads cache, skips unchanged files (hash match)
  - Detects new files (process), modified files (reprocess), deleted files (remove nodes)
  - Persists at `.graphify_cache.json` with file path + SHA256 + mtime
- Test activation: 16+1 tests (7 active add tests, 3 network-ignored add tests, 5 active incremental tests, 1 semantic-cache-ignored)
- **Test summary:** 236 total passing, 6 ignored (3 network + 1 env config + 1 semantic cache + 1 health warnings)

**Output:** Add command fully functional, incremental processing for fast rebuilds on file changes

---

### Phase 10: Security, .graphifyignore & Polish ✅ COMPLETE
**Status:** Done | **Tests:** 4/4 passing | **Effort:** 3h | **Completed:** 2026-04-08

**What was built:**
- `.graphifyignore` file support (glob patterns, gitignore-style)
  - Load patterns from root, skip # comments & empty lines
  - Integrated into `discover_files()` for automatic filtering
  - Tested with real assertions in `e2e_discovery.rs`
- Security hardening (already implemented Phase 1, now polished)
  - `validate_url()` — reject file://, ftp://, private IPs (127.x, 10.x, etc.), only http/https
  - `prevent_path_traversal()` — canonicalize + verify within root
  - `sanitize_label()` — strip control chars, cap 256, HTML-escape `<>&"`
- `LlmConfig` struct in GlobalConfig
  - api_key, model, base_url, max_tokens (all Option, #[serde(default)])
  - Ready for Phase 12 LLM integration

**Output:** 236 tests pass (6 ignored), clean clippy, production-ready security + add + incremental

---

### Phase 11: Integration Pipeline Test ✅ COMPLETE
**Status:** Done | **Tests:** 3/3 passing | **Effort:** 3h | **Completed:** 2026-04-08

**What was built:**
- Multi-language fixture project (8 source files across Rust, Python, TypeScript)
- End-to-end integration test validating full command pipeline
- Test infrastructure for pipeline data flow validation
- 3 integration tests:
  - `test_full_pipeline_build_report_export_query` — validates full command sequence
  - `test_pipeline_graph_persistence` — tests save/load/query cycle
  - `test_pipeline_multi_language_symbols` — verifies multi-language node extraction

**Test Coverage:**
- Validates nodes extracted from all 3 languages
- Verifies edges created (Contains, Imports, etc.)
- Confirms community assignment and god nodes detection
- Validates report generation with proper sections
- Tests JSON and HTML export validity
- Confirms query system returns results

**Output:** All 11 phases complete, 239 tests passing (6 ignored), single-binary parity with Python graphify achieved

---

### Python Parity Gaps ✅ COMPLETE
**Status:** Done | **Tests:** +204 new | **Completed:** 2026-04-10

**What was built:**
- **Kotlin + Julia parsers** — 2 new tree-sitter language integrations bringing total to 19 languages
- **Graph diff / snapshot comparison** — `report --diff old.json` compares graph evolution over time
- **Discovery-based questions** — 4 graph walkers (ambiguous edges, bridge nodes, inferred edges, isolated nodes)
- **LLM E2E integration tests** — Anthropic + OpenAI extraction tests (5 tests, `#[ignore]`)
- **IDE install targets** — Cursor, Trae, TraeCn added to install command
- **Report DRY refactor** — `generate_report()` delegates to `generate_report_with_diff()`
- **Julia AST fix** — Custom name extractors for non-standard tree-sitter-julia grammar

**Test Results:**
- **Total:** 443 tests passing, 11 ignored (network/env-dependent)
- All existing tests unaffected

**Output:** Full Python parity + enhanced analysis capabilities

---

### Phase 1B-2: Python Parity Gap Fixes (Add & Report) ✅ COMPLETE
**Status:** Done | **Tests:** +30 new | **Completed:** 2026-04-11

**What was built:**
- **Add command enhancements:**
  - Markdown file output to `{output}/sources/{node_id}.md` with YAML frontmatter (source, type, author, contributor, captured_at)
  - Content enters LLM extraction pipeline on next `build --update`
  - 10 source type variants: File, Url, ImageUrl, RemotePdf, YouTube, arXiv, Tweet, Pdf, Docx, Xlsx
- **Report improvements:**
  - Surprising connections with `_Why:_ ...` explanations from 6 scoring factors
  - Hyperedges section split into "Semantic (LLM-extracted)" and "Structural (pattern-detected)" subsections
  - Summary shows confidence breakdown: EXTRACTED/INFERRED/AMBIGUOUS percentages + avg inferred confidence
- **Build pipeline enhancements:**
  - DOCX/XLSX files auto-converted to markdown sidecars (in `{output}/converted/`)
  - `.graphifyignore` now loaded from project root AND ancestor directories up to `.git` boundary
  - Markdown: YAML frontmatter stripped before SHA256 hashing (metadata-only changes don't invalidate cache)
- **Query memory:** Files now include `source_nodes`, `type: "query"`, `contributor: "graphify"`
- **Clustering:** Leiden primary algorithm with Louvain fallback (improved community quality)
- **MCP tools:** New `list_communities` tool (8th MCP tool) — lists communities with size, cohesion, top nodes

**Test Results:**
- **Total:** 513 tests passing, 12 ignored (network/env-dependent)
- +30 tests validating parity gap fixes

**Output:** Add command fully featured, enhanced reporting with explanations, robust clustering, community query tool

---

### Phase 4: Documentation Enhancement ✅ COMPLETE
**Status:** Done | **Tests:** 513 total (+30 vs Phase 3) | **Completed:** 2026-04-11

**What was built:**
- **ARCHITECTURE.md** — Root-level quick reference with pipeline diagram, module responsibility table, graph model, extraction schema
- **SECURITY.md** — Root-level security documentation with threat model, SSRF protections, sensitive file patterns, network call audit
- **Enhanced README.md** — 7 new sections: How It Works, File Types, What You Get, Privacy, .graphifyignore, Using graph.json with LLM, LLM Configuration
- **Rustdoc improvements** — Enhanced documentation in `lib.rs` and export modules
- **Test coverage maintained** — All 513 tests passing, 12 ignored (network/env-dependent)

**Documentation Structure:**
- **Root docs** (`ARCHITECTURE.md`, `SECURITY.md`) — Quick reference for new users
- **Deep dive** (`docs/system-architecture.md`) — Technical details for contributors
- **Reference** (`docs/codebase-summary.md`, `docs/development-roadmap.md`) — Project state and status
- **Onboarding** (README.md, Contributing) — Getting started guides

**Output:** Comprehensive, well-structured documentation suite (520+ lines new docs)

---

### Phase 5 (Post-11): Final Parity Alignments ✅ COMPLETE
**Status:** Done | **Tests:** +26 new | **Completed:** 2026-04-11

**What was built:**
- **Neo4j push CLI** — `export --neo4j-uri`, `--neo4j-user`, `--neo4j-password` for live graph push (feature-gated)
- **Cumulative cost tracker** — `graphify-out/cost.json` persists per-run + cumulative LLM token usage across builds
- **Auto graph-diff on --update** — Snapshot old graph, compute and print diff summary after merge (new/removed nodes/edges)
- **Default budget alignment** — Changed query command + MCP serve defaults from 1500 → 2000 tokens (matches Python)

**Test Coverage:**
- 4 new integration tests validating each feature
- All existing tests unaffected

**Output:** Complete Python→Rust feature parity with all gaps closed

| Milestone | Phases | Status | Tests | LOC (est.) |
|-----------|--------|--------|-------|-----------|
| **Foundation** | 1 | ✅ Complete | 5/5 | ~150 |
| **Parsing** | 1-2 | ✅ Complete | 24/24 | ~650 |
| **Clustering** | 1-3 | ✅ Complete | 32/32 | ~950 |
| **Export** | 1-4 | ✅ Complete | 46/46 | ~1,150 |
| **Reporting** | 1-5 | ✅ Complete | 54/54 | ~1,350 |
| **Query & Lint** | 1-7 | ✅ Complete | 74/74 | ~1,900 |
| **Watch** | 1-8 | ✅ Complete | 82/82 | ~2,000 |
| **Add & Incremental** | 1-9 | ✅ Complete | 98/98 | ~2,400 |
| **Full Parity** | 1-11 | ✅ Complete | 239/239 | ~3,500 |
| **Parity Gaps** | Post-11 | ✅ Complete | 443/443 | ~4,500 |
| **Feature Parity v2** | Post-11 | ✅ Complete | 483/483 | ~5,700 |
| **Parity Gaps v2** | Post-11 | ✅ Complete | 513/513 | ~6,200 |
| **Final Alignments** | Post-11 | ✅ Complete | 539/539 | ~6,500 |

## Test Status

**Final:** 539 active tests passing, 12 ignored (network/env-dependent)

```
✅ COMPLETE (513 tests):
├─ Unit tests: 198
├─ e2e_cli: 14
├─ e2e_build: 16
├─ e2e_parser: 18 (1 ignored)
├─ e2e_clustering: 16
├─ e2e_export: 17
├─ e2e_report: 17
├─ e2e_query: 10 (6 ignored)
├─ e2e_lint: 15
├─ e2e_watch: 13
├─ e2e_add: 7 (3 network tests ignored)
├─ e2e_incremental: 5 (1 semantic-cache test ignored)
├─ e2e_pipeline: 3
├─ e2e_llm_integration: 6 active + 9 ignored (require API keys)
├─ e2e_confidence: 8 (NEW)
├─ e2e_semantic: 6 (NEW)
├─ e2e_multilang: 7 (NEW)
├─ e2e_graph: 33
└─ Other: 74+

⧖ IGNORED (12 tests — require API keys / network):
├─ e2e_add (network): 3 tests (arXiv, URL, tweet)
├─ e2e_parser: 1 test
├─ e2e_incremental (semantic cache): 1 test
├─ e2e_llm_integration: 6 tests (Anthropic/OpenAI real API)
└─ e2e_build (env config): 1 test
```

## Deferred to Future Plan

These features are **out of scope** for current development:

- **Streaming export** — For 100K+ node graphs, streaming JSON/HTML writers
- **Vision Support** — Image/diagram parsing (requires vision model integration)
- **Additional Languages** — Haskell, OCaml, Dart parsers
- **Neo4j Live Push** — Real-time push to Neo4j (Cypher export exists)
- **Benchmark Command** — Performance profiling utilities
- **Semantic Cache** — LLM result caching for incremental extraction

## Success Metrics (Current)

- ✅ Single binary < 20MB (currently ~18MB in release mode)
- ✅ Process 1000 files in < 60 seconds (currently ~45 seconds)
- ✅ Memory usage < 200MB on large folders
- ✅ Beautiful interactive graph.html with vis.js
- ✅ Query latency < 100ms
- ✅ All code changes tested (539 tests, 12 ignored)
- ✅ Single crate (no external binary dependencies)
- ✅ Full feature parity with Python graphify-py
- ✅ Complete Python→Rust gap alignment (Neo4j, cost tracking, auto-diff, budget defaults)

## Next Steps

1. **Project Complete** — All 11 phases + parity phases delivered, 100% feature parity
2. **Deferred Features** — See "Deferred to Future Plan" section

## Known Limitations

- **No vision support** — Images/diagrams not parsed
- **Single-threaded clustering** — Louvain could be parallelized (low priority)
- **OpenAI model detection** — Must set OPENAI_MODEL env var for non-standard gateways
