# Graphify-rs — Design Specification (v1.0)

## Vision

Build the **best-in-class personal knowledge graph tool**:
- **Blazing-fast** — handles 10,000+ files in < 30 seconds
- **Single binary** — zero runtime dependencies
- **Privacy-first** — local processing, optional LLM integration
- **Beautiful output** — interactive graphs, rich reports, wiki integration

Inspired by Andrej Karpathy's LLM Knowledge Base workflow.

## Core Principles

1. **Declarative first** — Users describe *what* they want; the tool handles *how*
2. **Performance is non-negotiable** — Target < 150MB RAM on large repos
3. **Honest AI** — Every edge tagged with confidence: `EXTRACTED` / `INFERRED` / `AMBIGUOUS`
4. **Incremental & smart** — Only re-process changed files (content hash + mtime)
5. **Local-first** — Excellent local LLM fallback support; cloud LLM optional
6. **Immediately useful output** — Interactive graph + rich reports + wiki export

## CLI Interface

```bash
graphify-rs [COMMAND] [OPTIONS]

Commands:
  build          Build graph from directory (AST parsing + optional LLM)
  add            Add URL / file / paper / tweet to existing graph
  query          Ask questions about the graph (search, path, explain)
  report         Generate GRAPH_REPORT.md with god nodes & insights
  watch          Watch mode (incremental updates on file changes)
  spec           Ingest graph into a declarative wiki structure
  lint           Check graph health and inconsistencies (CI-ready)
  export         Export to JSON, HTML, Obsidian, GraphML, SVG, Neo4j
```

## Technical Stack

| Component | Choice | Rationale |
|-----------|--------|-----------|
| Graph engine | `petgraph` (StableDiGraph) | Stable indices survive node removal |
| AST parsing | `tree-sitter` (19 languages) | Fast, incremental, battle-tested |
| LLM clients | Anthropic + OpenAI | Semantic extraction with confidence scoring |
| Parallelism | `rayon` | Safe parallel file processing |
| CLI | `clap` (derive) | Ergonomic, well-documented |
| Async | `tokio` | Required for HTTP/LLM calls |
| Clustering | Louvain algorithm | Community detection with modularity optimization |

## Directory Structure

```
graphify-rs/
├── src/
│   ├── main.rs           # Entry point
│   ├── cli.rs            # Clap CLI definition
│   ├── config.rs         # Configuration (CLI > env > file > defaults)
│   ├── graph/            # Core graph types + KnowledgeGraph wrapper
│   ├── parser/           # Tree-sitter AST extractors (19 languages)
│   ├── llm/              # LLM clients (Anthropic, OpenAI)
│   ├── ingest/           # URL, arXiv, PDF, tweet ingestion
│   ├── cluster/          # Louvain community detection
│   ├── report/           # GRAPH_REPORT.md generation
│   ├── export/           # Multi-format export (6 formats)
│   ├── commands/         # CLI command implementations
│   └── utils/            # Security, tokenizer
├── tests/                # E2E + integration tests
├── docs/                 # Documentation
└── graph_data/           # Default output (gitignored)
    ├── graph.json
    ├── graph.html
    └── GRAPH_REPORT.md
```

## Special Focus Areas

- **Research ingestion** — Papers (arXiv), GitHub repos, tweets, diagrams, notes
- **Surprising connections** — Cross-community edge detection and novelty scoring
- **God nodes** — Central concept identification via degree + betweenness + PageRank
- **Wiki integration** — Obsidian vault export with wiki-links and community structure
- **Graph quality** — Lint command with health scoring, auto-fix, and CI integration

## Design Trade-offs

| Decision | Trade-off | Rationale |
|----------|-----------|-----------|
| **Local-first** | No real-time collaboration | Privacy + offline capability + no server dependency |
| **Single crate** | Larger binary (~18MB) | Zero runtime dependencies, simple deployment |
| **Sequential LLM** | Slower extraction | API rate limit compliance, predictable token usage |
| **Directed graph** | More complex algorithms | Preserves semantic meaning (A calls B ≠ B calls A) |
| **No streaming export** | Memory-bound on huge graphs | Simplicity; acceptable for target (10K files) |
| **tree-sitter only** | No type inference | Speed + 19-language support vs deep single-language analysis |
| **Louvain/Leiden** | May miss hierarchical structure | O(n log n) speed, good modularity, well-understood algorithm |

## Non-Goals

These are explicitly **not** in scope for graphify-rs:

- **Code execution** — graphify-rs never compiles, runs, or evaluates code
- **Real-time collaboration** — designed as a single-user CLI tool
- **IDE integration** — output is consumed via files (graph.json, HTML), not live plugins
- **Type system analysis** — tree-sitter provides syntax-level extraction, not semantic type resolution
- **Build system integration** — graphify-rs doesn't understand Cargo.toml, package.json, etc.
- **Code generation** — output is read-only knowledge graphs, not code suggestions

## Success Metrics

| Metric | Target | Current |
|--------|--------|---------|
| Binary size | < 20MB | ~18MB |
| 1000 files processing | < 60s | ~45s |
| Memory (large repos) | < 200MB | ✅ |
| Graph query latency | < 100ms | ✅ |
| Test suite | Comprehensive | 539 tests |
| Languages supported | 15+ | 19 |
| Export formats | 5+ | 6 |
