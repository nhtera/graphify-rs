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
Knowledge Graph ──────────────→ 4B. LLM EXTRACTION
(with parser edges)            ├─ Run on non-code files (.md, .txt, .rst)
                               ├─ Two modes: normal (conservative), deep (aggressive)
                               ├─ Extract semantic relationships via Claude/OpenAI
                               ├─ Handle retries (429+5xx), truncation (100K chars)
                               ├─ E2E integration tests (Anthropic + OpenAI)
                               └─ Tag confidence (Inferred, 0.4-0.9)
    ↓
Enhanced Graph ───────────────→ 5. CLUSTERING
(nodes + edges)                ├─ Leiden primary + Louvain fallback
                               ├─ Community ID assignment
                               ├─ Oversized community splitting (>25% nodes)
                               └─ Modularity Q score calculation
    ├──→ WATCH MODE
    │   ├─ File system watcher (notify v6)
    │   ├─ Event filtering & debounce
    │   ├─ Incremental rebuild on changes
    │   └─ Graceful Ctrl+C shutdown
    │
    ↓
Clustered Graph ───────────────→ 6. Export
                               ├─ JSON (full graph with metadata)
                               ├─ HTML (interactive vis.js visualization)
                               ├─ Obsidian (full vault: YAML frontmatter, Dataview, graph.json)
                               ├─ GraphML (Neo4j import)
                               ├─ SVG (static diagram via graphviz)
                               └─ Neo4j (Cypher script)
    ↓
Exported Data ─────────────────→ 7. Report Generation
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

### Pipeline Flow (Mermaid)

```mermaid
graph LR
    A[Files] --> B[Discovery]
    B --> C[Hash & Incremental]
    C --> D[AST Parse<br/>Rayon parallel]
    D --> E[Graph Construction]
    E --> F[LLM Extraction<br/>Optional]
    F --> G[Clustering<br/>Leiden/Louvain]
    G --> H[Export]
    G --> I[Report]
```

## Module Dependencies

```
                        Graph Utils
                        ├─ Node/Edge types
                        ├─ KnowledgeGraph wrapper
                        └─ Basic API
                             │
                             ├──────────────────────┬──────────────┬──────────────┬─────────────────┐
                             │                      │              │              │                 │
                        AST Parsing             Query            Lint         Security       Watch        LLM Extract
                             │
                             ↓
                       Clustering & Communities
                          (Leiden/Louvain)
                             │
                             ├──────────────────┐
                             │                  │
                        Export System        Report Gen
                    (JSON/HTML/            (God nodes,
                     GraphML/              Communities,
                    Obsidian/SVG)          Gaps)
                       ↓
                   Add Command &
                   Incremental
```

## Core Data Structures

### KnowledgeGraph
- **Type:** `petgraph::StableGraph<Node, Edge, Directed>`
- **Nodes:** Code, Document, Paper, Image (+ community ID from clustering)
- **Edges:** 18 edge types (Structural + Semantic)
- **Community Labels:** `HashMap<u32, String>` — LLM-generated labels per community
- **Operations:**
  - Add/remove nodes and edges
  - Node/edge property access
  - Community assignment
  - Community label management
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

## Build Command Pipeline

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
                                     └─→ Step 5: CLUSTERING
                                        ├─ Run Leiden primary + Louvain fallback
                                        ├─ Assign community IDs
                                        ├─ Calculate modularity Q
                                        ├─ Split oversized communities
                                        └─ Output: Clustered KnowledgeGraph
                                             │
                                             └─→ Step 6: COMMUNITY LABELING
                                                ├─ Generate labels for each community (LLM)
                                                ├─ Store in graph.community_labels
                                                └─ Output: Labeled KnowledgeGraph
                                                     │
                                                     └─→ Step 7: SAVE & VISUALIZE
                                                        ├─ Serialize to graph.json
                                                        ├─ Generate graph.html (interactive)
                                                        ├─ Log statistics + confidence breakdown
                                                        ├─ Log cache metrics (cache_hits, cache_misses)
                                                        └─ Output: graph_data/ directory
```

### Build Command Sequence (Mermaid)

```mermaid
sequenceDiagram
    participant User
    participant CLI
    participant Discovery
    participant Cache
    participant Parser
    participant LLM
    participant Graph
    participant Cluster

    User->>CLI: graphify-rs build ./path
    CLI->>Discovery: traverse & classify files
    Discovery->>Cache: check hashes (SHA256)
    Cache-->>Discovery: changed files only
    Discovery->>Parser: parallel parse (Rayon)
    Parser->>Graph: add nodes & edges
    Graph->>LLM: extract semantics (if API key set)
    LLM-->>Graph: inferred edges (0.4-0.9)
    Graph->>Cluster: Leiden → Louvain fallback
    Cluster-->>Graph: community assignments
    Graph->>CLI: save graph.json + graph.html
```

## LLM Extraction Architecture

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

6B. COMMUNITY LABELING
   ├─ Extract top K nodes per community (by degree)
   ├─ Prompt LLM to generate concise community label
   ├─ Store labels in graph.community_labels (HashMap<u32, String>)
   ├─ Used in reports, exports, and interactive visualizations
   └─ Gracefully skipped if API key missing or LLM fails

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
    
    async fn label_community(&self, nodes: &[(String, String)]) -> Result<String>
    /// Generate concise label for a community from top N nodes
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

### Community Labeling (`src/llm/labeling.rs`)

```rust
pub async fn label_communities(
    graph: &KnowledgeGraph,
    client: &dyn LlmClient,
) -> Result<HashMap<u32, String>>
/// Generate LLM-based labels for each community
/// Extracts top-3 nodes (by degree) per community, prompts LLM for label
/// Returns map: community_id → label

pub async fn label_community(
    graph: &KnowledgeGraph,
    community_id: u32,
    client: &dyn LlmClient,
) -> Result<String>
/// Label a single community
```

### Configuration (`src/config.rs`)

```toml
[llm]
api_key = "sk-ant-..."          # or env var ANTHROPIC_API_KEY / OPENAI_API_KEY
model = "claude-3-5-sonnet"     # Anthropic default (OpenAI: gpt-4o-mini)
base_url = "https://api.anthropic.com"  # customizable for proxy gateways
max_tokens = 2048               # response limit
```

## Clustering Architecture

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

### Clustering Flowchart (Mermaid)

```mermaid
flowchart TD
    A[Input: Directed Graph] --> B[Run Leiden]
    B --> C{Communities > 1?}
    C -->|Yes| E[Check oversized]
    C -->|No| D[Run Louvain fallback]
    D --> F{Louvain better?}
    F -->|Yes| E
    F -->|No| G[Keep Leiden result]
    E --> H{Any > 25% of nodes?}
    H -->|Yes| I[Recursive split<br/>Leiden → Louvain fallback]
    H -->|No| J[Renumber by size desc]
    I --> J
    G --> J
    J --> K[Assign community IDs]
    K --> L[Compute modularity Q]
```

METRICS:
├─ Modularity Q: sum of (actual - expected) / 2m
├─ Cohesion per community: actual_edges / max_possible_edges
└─ Deterministic: Same graph + seed → Same assignments
```

### Clustering API (`src/cluster/mod.rs`)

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

## Export System Architecture

```mermaid
graph TD
    G[KnowledgeGraph] --> E{ExportFormat}
    E -->|json| J[Full JSON + metadata]
    E -->|html| H[vis.js interactive]
    E -->|obsidian| O[Markdown vault<br/>YAML + Dataview]
    E -->|graphml| M[XML for Neo4j/Cytoscape]
    E -->|svg| S[Static graphviz]
    E -->|neo4j| N[Cypher script]
    E -->|canvas| C[JSON Canvas]
```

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

## Architecture Decision Records

### ADR-1: petgraph StableGraph
**Decision:** Use `petgraph::StableGraph<Node, Edge, Directed>` as the core graph engine.

**Context:** Need a graph library supporting directed edges, stable node indices (survive removal), and efficient traversal.

**Alternatives considered:** Custom adjacency list, `graphlib`, in-memory Neo4j.

**Rationale:** StableGraph provides O(1) node/edge access, stable indices (important for incremental updates via `upsert_node()`), and Rust ownership guarantees. petgraph is the de facto Rust graph crate.

### ADR-2: tree-sitter for AST Parsing
**Decision:** Use tree-sitter with per-language grammar bindings for code parsing.

**Context:** Need to extract functions, classes, imports from 19 languages without compiling code.

**Alternatives considered:** `syn` (Rust-only), regex-based extraction, Language Server Protocol.

**Rationale:** tree-sitter is incremental, error-tolerant, supports 19+ languages with unified API, and produces concrete syntax trees. `syn` only works for Rust. LSP requires running language servers. Regex is fragile across languages.

### ADR-3: Leiden + Louvain for Clustering
**Decision:** Leiden as primary community detection, Louvain as fallback.

**Context:** Need to partition knowledge graph into meaningful topic clusters.

**Alternatives considered:** Girvan-Newman (edge betweenness), spectral clustering, label propagation.

**Rationale:** Leiden improves on Louvain's tendency to produce poorly-connected communities. Both optimize modularity Q in O(n log n). Girvan-Newman is O(m²n) — too slow for large graphs. Louvain fallback handles edge cases where Leiden collapses to 1 community.

### ADR-4: Directed Graph with Undirected Clustering
**Decision:** Store edges as directed (Calls, Imports, Extends have direction) but use `neighbors_undirected()` for clustering.

**Context:** Edges like "A calls B" are inherently directional, but community detection should consider proximity regardless of direction.

**Rationale:** Directed edges preserve semantic meaning for queries and reports. Undirected adjacency for clustering prevents artificial community splits (e.g., utility modules only called, never calling). The graph's `directed_mode` flag controls JSON output format.

### ADR-5: Confidence Tagging on Every Edge
**Decision:** Tag every edge with Confidence (Extracted/Inferred/Ambiguous) and numeric score.

**Context:** Mixing AST-derived edges (certain) with LLM-derived edges (probabilistic) requires distinguishing reliability.

**Rationale:** "Honest AI" — users and downstream tools can filter by confidence. AST edges are always Extracted (1.0). LLM edges range 0.4–0.9 (Inferred) or 0.1–0.3 (Ambiguous). Reports highlight ambiguity ratios. Lint command flags graphs with >20% ambiguous edges.

## Data Flow Trace: Single File Example

Tracing `src/main.rs` through the full pipeline:

### Stage 1: Discovery
```
Input: Directory "src/"
Output: ("src/main.rs", FileKind::Code)
        Classification by extension: .rs → Code
        SHA256 hash: a1b2c3...
        Not in .graphifyignore → include
```

### Stage 2: Incremental Check
```
Cache lookup: src/main.rs
  mtime: 2026-04-11T10:00:00
  hash:  a1b2c3... (matches cache → SKIP)
  OR
  hash:  d4e5f6... (differs → REPROCESS)
```

### Stage 3: AST Parsing (tree-sitter)
```rust
// tree-sitter extracts:
ParseResult {
    nodes: [
        Node { id: "main_rs", label: "main.rs", kind: Code },
        Node { id: "main_rs_main", label: "main", kind: Code },
        Node { id: "main_rs_parse_args", label: "parse_args", kind: Code },
    ],
    edges: [
        Edge { from: "main_rs", to: "main_rs_main", kind: Contains, confidence: Extracted, score: 1.0 },
        Edge { from: "main_rs_main", to: "main_rs_parse_args", kind: Calls, confidence: Extracted, score: 1.0 },
    ],
}
```

### Stage 4: Graph Construction
Nodes added to KnowledgeGraph via `add_node()`. Edges deduplicated — if `main_rs → main_rs_main (Contains)` already exists, skipped. Node IDs generated via `make_id(&["main.rs"])` → `"main_rs"`.

### Stage 5: Clustering
Community assignment via Leiden. Result: `main_rs` → community 0 (largest cluster). Modularity Q = 0.42.

### Stage 6: Output
```json
// graph.json (excerpt)
{
  "nodes": [{
    "id": "main_rs_main",
    "label": "main",
    "kind": "code",
    "source_file": "src/main.rs",
    "source_location": "L1",
    "community": 0
  }],
  "edges": [{
    "source": "main_rs",
    "target": "main_rs_main",
    "kind": "contains",
    "confidence": "EXTRACTED",
    "confidence_score": 1.0
  }]
}
```

## Scalability & Bottlenecks

### Threading Model

```mermaid
graph TD
    M[Main Thread<br/>CLI + orchestration] --> R[Rayon Pool<br/>4-8 workers]
    M --> A[Async Runtime<br/>tokio]
    R --> P1[Parser Worker 1<br/>tree-sitter]
    R --> P2[Parser Worker 2]
    R --> P3[Parser Worker N]
    A --> L[LLM Client<br/>sequential HTTP]
    M --> C[Clustering<br/>single-threaded]
```

### Performance Profile

| Component | Threading | Complexity | Bottleneck Risk |
|-----------|-----------|------------|-----------------|
| File discovery | Single | O(n) walkdir | Low |
| Hash computation | Parallel (Rayon) | O(n) SHA256 | Low |
| AST parsing | Parallel (Rayon) | O(n × file_size) | Low — embarrassingly parallel |
| LLM extraction | Sequential (async) | O(n × API_latency) | **High** — rate-limited |
| Graph construction | Single | O(n + e) | Low |
| Clustering | Single | O(n log n) | Medium on 100K+ nodes |
| Export | Single | O(n + e) | Low |

### Memory Budget (Target: < 150MB on 10K nodes)

| Component | Estimated Usage |
|-----------|----------------|
| StableGraph (10K nodes, 50K edges) | ~20MB |
| Node index HashMap | ~5MB |
| tree-sitter parsers (19 languages) | ~10MB |
| File content buffers (Rayon workers) | ~50MB peak |
| JSON serialization buffer | ~30MB |
| **Total estimated** | **~115MB** |

### Known Bottlenecks
1. **LLM extraction is sequential** — API rate limits force one-at-a-time requests. Mitigation: skip with AST-only mode.
2. **Clustering is single-threaded** — Leiden/Louvain operate on the whole graph. Acceptable up to ~50K nodes.
3. **HTML export** — vis.js template embedded at compile time; rendering 10K+ nodes may slow browser.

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
