# System Architecture - graphify-rs

**Quick Reference:** For a concise pipeline overview, see [`ARCHITECTURE.md`](../ARCHITECTURE.md) and [`SECURITY.md`](../SECURITY.md) at the project root.

This document provides deep technical details: module APIs, algorithm internals, and execution context.

## High-Level Pipeline

```
INPUT                          PROCESSING                              OUTPUT
─────────────────────────────────────────────────────────────────────────────

Directory                      1. Discovery
    │                          ├─ File traversal (walkdir)
    │                          ├─ Classification (extension)
    │                          ├─ Filtering (sensitive, ignored)
    │                          └─ .graphifyignore from project root + ancestors
    ↓
File List ────────────────────→ 2. Hashing & Incremental Detection
                               ├─ SHA256 content hash (metadata-stripped for .md)
                               ├─ mtime comparison
                               └─ Skip unchanged files
    ↓
Changed Files ────────────────→ 3. Parsing (Parallel)
                               ├─ Tree-sitter AST extraction
                               ├─ Comments, signatures, definitions
                               ├─ Support: 19 languages (Rust, Python, TS/JS, Go, Java, C, C++, Ruby, C#, Scala, PHP, Swift, Lua, Zig, PowerShell, Elixir, Objective-C, Kotlin, Julia)
                               ├─ DOCX/XLSX auto-converted to markdown (in `{output}/converted/`)
                               └─ URL types: File, Url, ImageUrl, RemotePdf, YouTube (feature-gated)
    ↓
Extracted Entities ───────────→ 4. Graph Construction
(Code artifacts,                ├─ Add nodes (Code, Document, Paper, Image)
 relations)                     ├─ Add edges (Structural + Semantic)
                               ├─ Tag confidence (Extracted/Inferred/Ambiguous)
                               ├─ Support hyperedges (3+ node groupings)
                               └─ Track source_nodes, confidence breakdown
    ↓
Knowledge Graph ──────────────→ 4B. LLM EXTRACTION (Phase 1B) ⏳
(with parser edges)            ├─ Run on non-code files (.md, .txt, .rst)
                               ├─ Two modes: normal (conservative), deep (aggressive)
                               ├─ Extract semantic relationships via Claude/OpenAI
                               ├─ Handle retries (429+5xx), truncation (100K chars)
                               ├─ E2E integration tests (Anthropic + OpenAI)
                               └─ Tag confidence (Inferred, 0.4-0.9)
    ↓
Enhanced Graph ───────────────→ 5. CLUSTERING (Phase 3) ✅
(nodes + edges)                ├─ Leiden primary + Louvain fallback
                               ├─ Community ID assignment
                               ├─ Oversized community splitting (>25% nodes)
                               └─ Modularity Q score calculation
    ├──→ WATCH MODE (Phase 8) ✅
    │   ├─ File system watcher (notify v6)
    │   ├─ Event filtering & debounce
    │   ├─ Incremental rebuild on changes
    │   └─ Graceful Ctrl+C shutdown
    │
    ↓
Clustered Graph ───────────────→ 6. Export (Phase 4) ✅
                               ├─ JSON (full graph with metadata)
                               ├─ HTML (interactive vis.js visualization)
                               ├─ Obsidian (full vault: YAML frontmatter, Dataview, graph.json)
                               ├─ GraphML (Neo4j import)
                               ├─ SVG (static diagram via graphviz)
                               └─ Neo4j (Cypher script)
    ↓
Exported Data ─────────────────→ 7. Report Generation (Phase 5) ✅
                               ├─ God nodes (degree/betweenness/PageRank)
                               ├─ Community summaries (cohesion, major entities)
                               ├─ Confidence breakdown (EXTRACTED/INFERRED/AMBIGUOUS %)
                               ├─ Surprising connections with explanations (6 scoring factors)
                               ├─ Hyperedges (split: Semantic LLM vs Structural pattern-detected)
                               ├─ Suggested questions (4 discovery walkers + templates)
                               ├─ Graph diff / snapshot comparison (--diff flag)
                               └─ Gap detection (isolated, thin communities, ambiguity)
    ↓
graph_data/
├─ graph.json
├─ graph.html
├─ graph.graphml
├─ graph.obsidian/
├─ graph.svg
├─ graph.cypher
├─ GRAPH_REPORT.md
└─ cache/
```

## Phase Dependencies

```
                        Phase 1: Graph Utils ✅
                        ├─ Node/Edge types
                        ├─ KnowledgeGraph wrapper
                        └─ Basic API
                             │
                             ├──────────────────────┬──────────────┬──────────────┬─────────────────┐
                             │                      │              │              │                 │
                         Phase 2 ✅             Phase 6 ✅       Phase 7 ✅    Phase 10 ✅    Phase 8 ✅    Phase 1B ⏳
                        AST Parsing             Query            Lint         Security       Watch        LLM Extract
                             │
                             ↓
                        Phase 3 ✅
                      Clustering & Communities
                          (Louvain)
                             │
                             ├──────────────────┐
                             │                  │
                         Phase 4 ✅         Phase 5 ✅
                       Export System        Report Gen
                    (JSON/HTML/            (God nodes,
                     GraphML/              Communities,
                    Obsidian/SVG)          Gaps)
                       ↓
                   Phase 9 ✅
                   Add Command &
                   Incremental
```

**Legend:** ✅ Complete | ⏳ In Progress (LLM pipeline integration deferred)

## Core Data Structures

### KnowledgeGraph
- **Type:** `petgraph::StableGraph<Node, Edge, Directed>`
- **Nodes:** Code, Document, Paper, Image (+ community ID from Phase 3)
- **Edges:** 18 edge types (Structural + Semantic)
- **Operations:**
  - Add/remove nodes and edges
  - Node/edge property access
  - Community assignment (Phase 3)
  - Serialization to JSON

### Node
```rust
pub struct Node {
    pub id: String,              // Unique identifier
    pub label: String,           // Display name
    pub kind: NodeKind,          // Code | Document | Paper | Image
    pub source_file: Option<String>,
    pub source_location: Option<String>,
    pub community: Option<u32>,  // Community ID from clustering
    pub metadata: HashMap<String, String>,
}
```

### Edge
```rust
pub struct Edge {
    pub kind: EdgeKind,              // Structural or Semantic
    pub confidence: Confidence,      // Extracted | Inferred | Ambiguous
    pub confidence_score: f64,       // 0.0-1.0
    pub weight: f64,                 // Edge weight
    pub source_file: Option<String>,
    pub source_location: Option<String>,
}
```

### Confidence Levels
- **Extracted (1.0)** — Direct match from parser/regex
- **Inferred (0.4-0.9)** — LLM-extracted (semantic), high confidence
- **Ambiguous (0.1-0.3)** — Low-confidence inferences, contextual

## Build Command Pipeline (Phase 2-3)

```
User Input: graphify-rs build [PATH] [OPTIONS]
    │
    ├─ Validate path
    ├─ Load config (GlobalConfig)
    │
    └─→ Step 1: FILE DISCOVERY
        ├─ Recursive traversal (walkdir)
        ├─ Load .graphifyignore from project root + ancestors (up to .git boundary)
        ├─ Classification by extension
        ├─ Filter sensitive files (.env, .git, venv, etc.)
        └─ Output: Vec<(path, kind)>
             │
             └─→ Step 2: INCREMENTAL DETECTION
                ├─ Hash new/modified files (SHA256, markdown frontmatter stripped)
                ├─ Skip unchanged (mtime + hash match)
                └─ Output: Vec<path> to process
                     │
                     └─→ Step 3: PARALLEL PARSING
                        ├─ Spawn worker threads (Rayon)
                        ├─ Tree-sitter parse each file
                        ├─ Extract: comments, functions, classes, imports
                        ├─ DOCX/XLSX auto-converted to markdown sidecars
                        ├─ Classify sources (10 variants: File, Url, ImageUrl, RemotePdf, YouTube, etc.)
                        └─ Output: Vec<ParsedFile>
                             │
                             └─→ Step 4: GRAPH CONSTRUCTION
                                ├─ For each parsed file:
                                │  ├─ Add file node (Document kind)
                                │  ├─ Add entity nodes (Code kind)
                                │  ├─ Add import/reference edges
                                │  └─ Tag confidence (Extracted)
                                └─ Output: KnowledgeGraph
                                     │
                                     └─→ Step 5: CLUSTERING (Phase 3) ✅
                                        ├─ Run Leiden primary + Louvain fallback
                                        ├─ Assign community IDs
                                        ├─ Calculate modularity Q
                                        ├─ Split oversized communities
                                        └─ Output: Clustered KnowledgeGraph
                                             │
                                             └─→ Step 6: SAVE & VISUALIZE
                                                ├─ Serialize to graph.json
                                                ├─ Generate graph.html (interactive)
                                                ├─ Log statistics + confidence breakdown
                                                └─ Output: graph_data/ directory
```

## LLM Extraction Architecture (Phase 1B - In Progress)

### LLM Integration Flow

```
INPUT: KnowledgeGraph with parser edges + non-code files

1. FILE FILTERING
   └─ Process non-code files only (.md, .txt, .rst)
   └─ Support DOCX/XLSX converted to markdown
   └─ Respect api_key configuration (graceful skip if missing)

2. EXTRACTION MODES
   ├─ NORMAL (conservative)
   │  ├─ Extract explicit semantic relationships
   │  ├─ Skip speculative inferences
   │  └─ Confidence: 0.6-0.9
   │
   └─ DEEP (aggressive inference)
      ├─ Extract semantic + implicit relationships
      ├─ Aggressive concept linking
      └─ Confidence: 0.4-0.9

3. PROMPT GENERATION
   ├─ System prompt: domain awareness + output format
   ├─ User prompt: document content (truncated at 100K chars)
   └─ JSON response format for structured extraction

4. API CALL (Anthropic or OpenAI)
   ├─ Anthropic: Claude via ANTHROPIC_API_KEY endpoint
   ├─ OpenAI: GPT via OPENAI_API_KEY endpoint (default: gpt-4o-mini)
   ├─ Custom base URLs supported (e.g., pikaai.xyz gateway)
   ├─ Retry logic: 429/5xx with exponential backoff (3 retries)
   ├─ Timeout: 30s per request
   └─ Token tracking for budget management

5. RESPONSE PARSING
   ├─ Extract JSON response
   ├─ Validate node/edge structure
   ├─ Support hyperedges (3+ node groupings)
   ├─ Track source_nodes + contributor metadata
   ├─ Tag confidence (Inferred, 0.4-0.9)
   └─ Handle parse errors gracefully

6. GRAPH UPSERT
   ├─ Add semantic nodes to graph
   ├─ Create edges with LLM-extracted relationships
   ├─ Avoid duplicates by node name matching
   ├─ Metadata tracks extraction mode + confidence breakdown
   └─ Output: Enriched KnowledgeGraph

ERROR HANDLING:
├─ Missing API key → Skip LLM, continue with parser edges
├─ 429/5xx → Retry with backoff, continue on failure
├─ Truncation → Warn, process first 100K chars
├─ Parse errors → Log, continue with valid extractions
└─ Unsupported file format → Skip with info log
```

### LLM API (`src/llm/mod.rs`)

```rust
pub trait LlmClient {
    async fn extract(&self, content: &str) -> Result<ExtractionResult>
    /// Extract semantic relationships from content
}

pub struct AnthropicClient;
/// Claude API implementation via reqwest

pub struct OpenAiClient;
/// OpenAI/GPT API implementation via reqwest (default: gpt-4o-mini)
/// Supports custom base_url for gateway proxies

pub enum ExtractionMode {
    Normal,    // Conservative extraction
    Deep,      // Aggressive inference
}

pub struct ExtractionResult {
    pub nodes: Vec<(String, String)>,          // (id, name)
    pub edges: Vec<(String, String, String)>,  // (source, target, kind)
    pub hyperedges: Vec<Hyperedge>,            // 3+ node groupings
}

pub struct Hyperedge {
    pub nodes: Vec<String>,   // participating node IDs
    pub label: String,        // relationship label
}
```

### Configuration (`src/config.rs`)

```toml
[llm]
api_key = "sk-ant-..."          # or env var ANTHROPIC_API_KEY / OPENAI_API_KEY
model = "claude-3-5-sonnet"     # Anthropic default (OpenAI: gpt-4o-mini)
base_url = "https://api.anthropic.com"  # customizable for proxy gateways
max_tokens = 2048               # response limit
```

## Clustering Architecture (Phase 3 - Complete)

### Leiden + Louvain Algorithm Flow

```
INPUT: KnowledgeGraph with directed edges

PRIMARY: LEIDEN ALGORITHM
├─ Refined modularity optimization (improves on Louvain)
├─ Better handling of oversized communities
└─ Output: High-quality community partition

FALLBACK: LOUVAIN ALGORITHM (if Leiden fails)
├─ 1. INITIALIZATION
│   └─ Each node = own community
│   └─ Build undirected adjacency (union of in/out edges)
│   └─ Weight = confidence_score (0.0-1.0)
│
├─ 2. PHASE 1: LOCAL MOVES (repeat until convergence)
│   ├─ For each node (sorted by ID for determinism):
│   │  ├─ Compute modularity gain for moving to each neighbor's community
│   │  ├─ Accept move that maximizes gain
│   │  └─ Update community assignments
│   └─ If any move made: repeat
│
├─ 3. PHASE 2: AGGREGATION
│   ├─ Collapse communities into super-nodes
│   ├─ Super-edges = sum of inter-community edges
│   ├─ Self-loops = intra-community edges
│   └─ Create super-graph
│
├─ 4. REPEAT
│   └─ Run Phase 1+2 on super-graph until modularity plateau (gain < 0.001)
│
└─ 5. POST-PROCESSING
    ├─ Flatten community hierarchy
    ├─ Renumber by size (largest = 0)
    ├─ Calculate modularity Q score
    └─ Apply assignments to original KnowledgeGraph

OVERSIZED SPLITTING:
├─ If community size > max(10, 0.25 * total_nodes):
│  ├─ Extract subgraph
│  ├─ Recursively run Leiden/Louvain
│  └─ Assign sub-community IDs
└─ Output: Final community assignments

METRICS:
├─ Modularity Q: sum of (actual - expected) / 2m
├─ Cohesion per community: actual_edges / max_possible_edges
└─ Deterministic: Same graph + seed → Same assignments
```

### Phase 3 API (`src/cluster/mod.rs`)

```rust
pub fn cluster_graph(graph: &mut KnowledgeGraph) -> Result<ClusterStats>
/// Main entry point for clustering

pub fn modularity(graph: &KnowledgeGraph, communities: &HashMap<NodeIndex, u32>) -> f64
/// Calculate overall modularity Q score

pub fn cohesion_score(
    graph: &KnowledgeGraph,
    community_nodes: &[NodeIndex],
) -> f64
/// Calculate per-community cohesion (density)
```

### Integration into Build Command

```rust
// In src/commands/build.rs, Step 5:
let stats = cluster_graph(&mut graph)?;
info!(
    "Detected {} communities (modularity: {:.3}, cohesion: {:.3})",
    stats.num_communities, stats.modularity, stats.avg_cohesion
);
```

## Execution Context

### Multi-threaded Model
- **Main thread:** CLI, config, orchestration
- **File processing:** Rayon worker pool (4-8 threads by default)
- **Parser threads:** One tree-sitter Parser per worker (thread-safe isolation)
- **Clustering:** Single-threaded (graph-wide algorithm)

### Memory Model
- **Target:** < 150MB RAM on 10k-node graphs
- **Strategy:** Stream processing where possible, stable indices for graph
- **Indices:** petgraph StableGraph survives node removal

## Test Coverage

### Test Modules (483 tests)

| Module | Tests | Status |
|--------|-------|--------|
| Unit tests | 198 | ✅ |
| `e2e_cli.rs` | 14 | ✅ |
| `e2e_build.rs` | 16 | ✅ |
| `e2e_parser.rs` | 18 | ✅ (1 ignored) |
| `e2e_clustering.rs` | 16 | ✅ |
| `e2e_export.rs` | 17 | ✅ |
| `e2e_report.rs` | 17 | ✅ |
| `e2e_query.rs` | 10 | ✅ |
| `e2e_lint.rs` | 15 | ✅ |
| `e2e_watch.rs` | 13 | ✅ |
| `e2e_add.rs` | 7 | ✅ (3 network-ignored) |
| `e2e_incremental.rs` | 5 | ✅ (1 ignored) |
| `e2e_pipeline.rs` | 3 | ✅ |
| `e2e_graph.rs` | 33 | ✅ |
| `e2e_confidence.rs` | 8 | ✅ |
| `e2e_semantic.rs` | 6 | ✅ |
| `e2e_multilang.rs` | 7 | ✅ |
| `e2e_llm_integration.rs` | 6 | ✅ (9 ignored, require API keys) |
| **TOTAL** | **483** | ✅ **15 ignored** |

## Error Handling

- **GraphifyError** — Application-level errors (file I/O, config, graph logic)
- **ParserError** — Tree-sitter parsing failures (recoverable)
- **Strategy:** Log and skip on parse errors, halt on critical I/O failures
- **User feedback:** Progress bars, summary statistics, detailed error messages

## Obsidian Export Architecture

The Obsidian export (`src/export/obsidian.rs`) generates a full vault:

```
graph.obsidian/
├─ .obsidian/
│  └─ graph.json           # Community color groups from COMMUNITY_PALETTE
├─ _COMMUNITY_{label}.md   # Per-community articles with:
│  ├─ Node listing          #   All nodes in community
│  ├─ Dataview queries      #   Live queries for god nodes, edges
│  ├─ Inter-community edges #   Cross-community connections
│  └─ Bridge nodes          #   Top 5 by community reach
├─ {god_node}.md            # YAML frontmatter:
│  ├─ source_file, type     #   tags: graphify/{kind}, community/{label}
│  ├─ community, location   #   Inline tags at bottom
│  └─ Connections           #   Wiki-linked neighbors
└─ index.md                 # Overview with community links
```

## Future Enhancements

### LLM Pipeline Integration (Next Priority)
- Full integration of LLM extraction into `build` command pipeline
- Semantic cache for incremental LLM extraction
- Local model support (llama.cpp / candle)

### Streaming Export
- For 100K+ node graphs, streaming JSON/HTML writers

### Vision Support
- Image/diagram parsing via vision models
- Screenshot-to-graph extraction

### Additional Languages
- Haskell, OCaml, Dart, etc. via tree-sitter
