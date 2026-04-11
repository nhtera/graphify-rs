# Pipeline Deep Dive — graphify-rs

This document traces data through every stage of the `graphify-rs build` pipeline with decision trees, algorithms, and concrete examples.

## End-to-End Pipeline

```mermaid
flowchart TD
    A[Input Directory] --> B["Stage 1: Discovery"]
    B --> C["Stage 2: Incremental Detection"]
    C --> D["Stage 3: AST Parsing<br/>Parallel via Rayon"]
    D --> E["Stage 4: Graph Construction"]
    E --> F["Stage 4a: Rationale Extraction<br/>Comment analysis"]
    F --> G["Stage 4b: Call Graph Resolution<br/>2-pass symbol binding"]
    G --> H["Stage 4c: Cross-file Imports<br/>Unresolved reference binding"]
    H --> I{API Key Set?}
    I -->|Yes| J["Stage 5: LLM Extraction<br/>Async with Semaphore"]
    I -->|No| K["Skip LLM"]
    J --> L["Stage 5a: Semantic Dedup<br/>Merge near-duplicates"]
    K --> L
    L --> M["Stage 6: Clustering<br/>Leiden + Louvain"]
    M --> N["Stage 7: Export & Report<br/>7 formats + analysis"]
    N --> O["Output: graph.json + HTML + report + cache"]
```

---

## Stage 1: File Discovery & Classification

**Module:** `src/commands/build_discovery.rs`

### Process

1. **Recursive traversal** via `walkdir` from corpus root
2. **Load `.graphifyignore` patterns** from project root AND walk up ancestor directories (stop at `.git` boundary or filesystem root)
3. **Classify each file** by extension
4. **Filter sensitive files** via 6 compiled regex patterns (env, keys, credentials, SSH, auth dotfiles, cloud)
5. **Skip hardcoded directories**: `.git`, `node_modules`, `target`, `__pycache__`, `.venv`, `venv`, `.tox`, `dist`, `build`, `graphify-out`
6. **Handle symlinks** with cycle detection (when `--follow-symlinks` enabled)

### Classification Decision Tree

```mermaid
flowchart TD
    F["File Found"] --> E{Extension?}
    E -->|.rs .py .js .ts .go .java .c .cpp| C["Code"]
    E -->|.md .txt .rst .adoc .org| D["Document"]
    E -->|.pdf| P["Paper"]
    E -->|.png .jpg .jpeg .gif .webp| I["Image"]
    E -->|.docx| DX["Document<br/>+ convert to .md"]
    E -->|.xlsx| XL["Document<br/>+ convert to .md"]
    E -->|.mp4 .mp3 .mov| V["Document<br/>+ transcribe"]
    E -->|Other| S["Skip"]
    
    C --> SF{Filename<br/>matches sensitive?}
    D --> SF
    P --> SF
    I --> SF
    DX --> SF
    XL --> SF
    V --> SF
    
    SF -->|Yes: .env, .pem, secret, id_rsa| SK["Skip file"]
    SF -->|No| IG{In<br/>.graphifyignore?}
    IG -->|Yes| SK
    IG -->|No| OK["Include in file list"]
```

### Supported Languages (19)

| Language | Extensions | Parser | Notes |
|----------|-----------|--------|-------|
| Rust | `.rs` | tree-sitter-rust | Primary language |
| Python | `.py` | tree-sitter-python | Full AST support |
| TypeScript | `.ts`, `.tsx` | tree-sitter-typescript | Shared JS grammar |
| JavaScript | `.js`, `.jsx` | tree-sitter-typescript | JSX support |
| Go | `.go` | tree-sitter-go | Cross-file imports tracked |
| Java | `.java` | tree-sitter-java | Package hierarchy |
| C | `.c`, `.h` | tree-sitter-c | Unified with C++ |
| C++ | `.cpp`, `.cc`, `.cxx`, `.hpp` | tree-sitter-cpp | Header files included |
| Ruby | `.rb` | tree-sitter-ruby | Dynamic symbols inferred |
| C# | `.cs` | tree-sitter-c-sharp | .NET types |
| Scala | `.scala` | tree-sitter-scala | Mix-in analysis |
| PHP | `.php` | tree-sitter-php | Namespace support |
| Swift | `.swift` | tree-sitter-swift | Protocol extraction |
| Lua | `.lua` | tree-sitter-lua | Lightweight syntax |
| Zig | `.zig` | tree-sitter-zig | Emerging lang |
| PowerShell | `.ps1` | tree-sitter-powershell | Cmdlet analysis |
| Elixir | `.ex`, `.exs` | tree-sitter-elixir | Macro expansion |
| Objective-C | `.m`, `.mm` | tree-sitter-objc | iOS/macOS |
| Kotlin | `.kt`, `.kts` | tree-sitter-kotlin | JVM interop |
| Julia | `.jl` | tree-sitter-julia | Scientific computing |

**Generic fallback:** Shell (`.sh`, `.bash`, `.zsh`), Vue (`.vue`), Svelte (`.svelte`) — classified as Code but use generic extraction (no language-specific grammar).

### Sensitive File Patterns

Matching is **case-insensitive** on filename only:

| Pattern | Examples | Matched |
|---------|----------|---------|
| `.env*` | `.env`, `.envrc`, `.env.local` | Files matching `(?i)^\.env(rc\|\..+)?$` |
| Key/cert extensions | `.pem`, `.key`, `.p12`, `.pfx`, `.cert`, `.crt`, `.der`, `.p8`, `.jks` | Files with these extensions |
| Credential keywords | `credential`, `secret`, `passwd`, `password`, `token`, `private_key` | Filenames containing these (case-insensitive) |
| SSH keys | `id_rsa`, `id_dsa`, `id_ecdsa`, `id_ed25519`, with optional `.pub` | SSH key names |
| Auth dotfiles | `.netrc`, `.pgpass`, `.htpasswd` | POSIX auth config |
| Cloud credentials | `aws_credentials`, `gcloud_credentials`, `service_account` | Cloud provider config |

---

## Stage 2: Incremental Detection via Hashing

**Module:** `src/ingest/cache.rs`

### Cache Strategy

1. **Read file content** from disk
2. **Strip markdown frontmatter** (if `.md`) before hashing (metadata-only changes don't invalidate cache)
3. **Compute SHA256** of stripped content
4. **Compare against `.graphify_cache.json`**:
   - **Hash match + mtime match** → skip (unchanged)
   - **Hash match + mtime differs** → skip (content identical despite filesystem timestamp)
   - **Hash differs** → reprocess (content changed)
   - **Not in cache** → process (new file)

### Cache Format

```json
{
  "version": 1,
  "files": {
    "src/main.rs": {
      "hash": "a1b2c3d4e5f6...",
      "mtime": 1712345678,
      "node_id": "src_main_rs"
    },
    "src/lib.rs": {
      "hash": "d4e5f6g7h8i9...",
      "mtime": 1712345700,
      "node_id": "src_lib_rs"
    }
  }
}
```

Persisted at `{output_dir}/.graphify_cache.json` for fast incremental rebuilds.

### Incremental Update Flow

When `--update` is used:

1. Load existing `graph.json` and `.graphify_cache.json`
2. Compute hashes for all current files
3. **Unchanged files** (hash + mtime match) → **skip parsing**
4. **Modified files** (hash differs) → **re-parse and upsert nodes**
5. **Deleted files** (in cache but not on disk) → **remove from graph**
6. **New files** → **parse normally**
7. Re-run clustering on updated graph
8. Print diff summary: `+N nodes, -M nodes, +X edges, -Y edges`

---

## Stage 3: AST Parsing

**Modules:** `src/parser/mod.rs`, `src/parser/extractor.rs`, per-language modules

### Parallelism Model

- **Thread pool:** Rayon (default: auto-detect CPU cores, override with `--jobs N`)
- **Parser isolation:** One `tree-sitter::Parser` per worker thread (thread-safe, reusable)
- **File batching:** Files processed in parallel via `rayon::par_iter()`
- **Memory:** Each parser caches a parse tree between invocations; safe for reuse

### Per-File Extraction

For each code file, tree-sitter extracts:

- **Functions:** name, signature, optional return type, line number
- **Classes/Structs/Interfaces:** name, field members, method signatures
- **Imports:** module references, specific imported items (e.g., `from foo import bar`)
- **Comments** tagged with keywords:
  - `// NOTE:` → rationale attachment
  - `// TODO:` → task/obligation
  - `// FIXME:` → known issue
  - `// HACK:` → quick fix with debt
  - `// WHY:` → design rationale
  - `// RATIONALE:` → design decision
- **Type definitions:** enums, traits/interfaces, type aliases, generics

### Output: ParseResult

```rust
ParseResult {
    nodes: Vec<Node>,   // Extracted entities (functions, classes, etc.)
    edges: Vec<(from_id, to_id, Edge)>,  // Relationships
}
```

All edges tagged:
- **Confidence:** `Extracted`
- **Confidence score:** `1.0` (AST-derived, not inferred)
- **EdgeKind:** `Contains`, `Extends`, `Implements`, `HasField`, `Imports`, `ImportFrom`, `Uses`, etc.

### Office File Conversion

Non-code documents are **automatically converted** before parsing:

- **DOCX:** Extract `word/document.xml` from ZIP → convert to plain text → save to `{output}/converted/{stem}.md`
- **XLSX:** Use `calamine` crate → iterate sheets → convert to markdown tables → save sidecar

Converted files are added to the file list for LLM extraction.

---

## Stage 4a: Rationale Comment Extraction

**Module:** `src/commands/build.rs::run_rationale_extraction()`

### Process

1. Re-parse each code file (2nd pass) to find inline comments
2. Match patterns: `NOTE:`, `TODO:`, `FIXME:`, `HACK:`, `WHY:`, `RATIONALE:`
3. For each comment, determine the closest preceding symbol (function/class) via line number
4. Create a **Rationale node** linking the comment to its parent symbol
5. Output: new nodes (`Rationale`) + edges (`Explains`, `Documents`)

### Example

**Code:**
```rust
// TODO: Handle null values in sorted order
fn merge_sorted(a: Vec<i32>, b: Vec<i32>) -> Vec<i32> { ... }
```

**Extracted:**
- Node: `merge_sorted_rs_rationale_1` (Rationale)
- Edge: `merge_sorted_rs_rationale_1` --[Documents]--> `merge_sorted_rs` (Code)

---

## Stage 4b: Call Graph Resolution

**Module:** `src/parser/call_graph.rs`

### Two-Pass Symbol Binding

**Pass 1 — Local symbol table:**
- Scan each file independently
- Collect function names, class names, imports, exported symbols
- Build per-file symbol table

**Pass 2 — Cross-file resolution:**
- For each call/use edge with a target not found locally
- Search in imported modules (via import statements)
- Resolve unresolved imports by checking possible source files

### Unresolved Imports Handling

If an import/use edge points to a non-existent target:

1. Store as `UnresolvedImport { from_id, target_module, edge }`
2. Attempt resolution in second pass
3. If resolved → add edge to graph
4. If unresolved → log warning (often external library)

### Example

**file1.rs:**
```rust
use crate::utils::parse;
fn process() { parse(...) }
```

**Unresolved:** `process_rs` --[Uses]--> `parse` (no local definition)

**Pass 2 attempts:**
- Check `src/utils.rs` for `pub fn parse`
- Check `src/utils/mod.rs` for `pub fn parse`
- If found → add edge `process_rs` --[Calls]--> `utils_parse_rs`
- If not found → skip (likely external crate)

---

## Stage 4c: Cross-File Import Resolution

**Module:** `src/parser/call_graph.rs::resolve_cross_file_imports()`

### Process

1. Iterate all `Imports` / `ImportsFrom` / `Uses` edges with unresolved targets
2. For each module reference, attempt to locate source file
3. Check common patterns:
   - `import foo` → look for `foo.py`, `foo/mod.rs`, `foo/index.js`, etc.
   - `from foo.bar import baz` → look for `foo/bar.rs`, `foo/bar.py`, etc.
4. If source file found and symbol extracted → create cross-file edge
5. Otherwise → edge remains unresolved but logged

### Example

**Python project:**
```python
# main.py
from utils import helper
helper.process()
```

**Extracted:**
- Pre-resolution: `main_py` --[ImportsFrom]--> `utils` (unresolved)
- Post-resolution: `main_py` --[ImportsFrom]--> `utils_py`, `main_py` --[Uses]--> `helper_py`

---

## Stage 5: Graph Construction

**Module:** `src/graph/mod.rs`

### Node Addition via Upsert

1. **Generate node ID:** `make_id()` → concatenate identifying parts → strip non-alphanumeric (keep `_`) → lowercase → deduplicate underscores
   - Example: `src/main.rs :: main()` → `src_main_rs_main`
2. **Check `node_index` HashMap** — O(1) lookup by ID
   - If ID exists → return existing `NodeIndex` (deduplication)
   - If new → add to `StableGraph`, register in `node_index` map
3. **Preserve semantics:** Same node ID always points to same `NodeIndex`

### Edge Addition

1. **Look up source and target** `NodeIndex` from `node_index`
2. **Check for existing edge** with same `EdgeKind` (dedup by kind, not weight)
3. **If unique** → add to graph with:
   - Confidence tag (`Extracted` / `Inferred` / `Ambiguous`)
   - Confidence score (used as edge weight for clustering)

### Confidence Assignment

| Source | Confidence | Score | Example |
|--------|-----------|-------|---------|
| AST extraction | `Extracted` | `1.0` | Function calls, imports, type relationships |
| LLM Normal mode | `Inferred` | `0.6–0.9` | Explicit design patterns, documented relationships |
| LLM Deep mode | `Inferred` | `0.4–0.9` | Implicit patterns, speculative cross-domain links |
| LLM speculative | `Ambiguous` | `0.1–0.3` | Weak signals, uncertain relationships |

### Semantic Deduplication (Level 3)

After LLM extraction, merge near-duplicate nodes:
- Same `kind` (both Code, both Document, etc.)
- Similar labels (Levenshtein distance < threshold)
- Consolidate to single node with combined edges

Reduces spurious LLM duplicates (e.g., "AuthenticationManager" vs "Auth Manager").

---

## Stage 5: LLM Extraction (Optional)

**Modules:** `src/commands/build_llm_extraction.rs`, `src/llm/`

### Prerequisite

API key required: `ANTHROPIC_API_KEY` or `OPENAI_API_KEY` set in environment OR via `graphify.toml`.

Without key: stage skipped gracefully (AST-only mode).

### Extraction Modes

| Mode | Flag | Behavior | Confidence Range |
|------|------|----------|-----------------|
| Normal | `--mode normal` (default) | Conservative — explicit relationships only | 0.6–0.9 |
| Deep | `--mode deep` | Aggressive — implicit + speculative links | 0.4–0.9 |

### LLM Request Flow

```mermaid
sequenceDiagram
    participant Build as build.rs
    participant Cache as Cache
    participant Prompt as Prompt
    participant Queue as Semaphore
    participant LLM as LLM API
    participant Parser as JSON Parser
    participant Graph as Graph

    Build->>Cache: Check semantic cache
    alt Cache Hit
        Cache-->>Build: Cached JSON
        Build->>Parser: Parse cached response
        Parser-->>Graph: Add nodes/edges
    else Cache Miss
        Build->>Prompt: build_prompt(text, source_file, mode)
        Prompt-->>Build: JSON prompt with schema
        Build->>Queue: Acquire permit (max concurrency)
        Queue-->>Build: Permit granted
        Build->>LLM: POST /v1/messages
        
        alt Success (200)
            LLM-->>Build: JSON response
            Build->>Cache: Store response (hash)
            Build->>Parser: parse_response(json)
            Parser-->>Build: ExtractionResult
            Build->>Graph: Upsert nodes/edges with confidence
        else Rate Limited (429)
            LLM-->>Build: 429 Too Many Requests
            Build->>Build: Retry with exponential backoff (3×)
        else Server Error (5xx)
            LLM-->>Build: 500/502/503
            Build->>Build: Retry with backoff
        else Parse Error
            Build->>Build: Log warning, continue
        end
    end
```

### Input Constraints

- **Maximum input:** 100K characters (truncated with warning if larger)
- **Timeout:** 60 seconds per request
- **Sequential processing:** LLM requests are sequential (API rate limits prevent parallelism)
- **Concurrency:** Bounded by `--llm-concurrency N` (default 3) via `tokio::Semaphore`
- **Token budget:** Tracked per file and accumulated across build in `cost.json`

### Non-Code File Processing Order

1. **Cache hits** (semantic cache) applied immediately
2. **Cache misses** spawned as async tasks (up to N concurrent)
3. **Results** collected and merged sequentially into graph (graph is not `Sync`)

### Semantic Cache

Stored at `{output_dir}/.graphify_semantic_cache/`:

```
.graphify_semantic_cache/
├── {SHA256_HASH}.json  # Cached LLM response
├── {SHA256_HASH}.json
└── ...
```

Lookup by file content hash. On hit, re-use LLM response without re-querying.

---

## Stage 6: Clustering & Community Detection

**Module:** `src/cluster/mod.rs`, `src/cluster/leiden.rs`, `src/cluster/louvain.rs`

### Algorithm Selection

```mermaid
flowchart TD
    A["Start: Run Leiden"] --> B{Communities > 1<br/>or single-node graph?}
    B -->|Yes| C["Accept Leiden result"]
    B -->|No multi-node| D["Run Louvain fallback"]
    D --> E{Louvain better?}
    E -->|Yes| F["Use Louvain"]
    E -->|No| G["Keep Leiden"]
    C --> H["Check oversized communities"]
    F --> H
    G --> H
    H --> I{"Any community ><br/>max 10 or 25% nodes?"}
    I -->|Yes| J["Split via Leiden recursively"]
    I -->|No| K["Renumber: largest = 0"]
    J --> K
    K --> L["Apply community IDs to graph"]
    L --> M["Compute modularity Q"]
```

### Leiden Algorithm Detail

**Initialization:**
- Each node in own community
- Build undirected adjacency (union of in/out edges)
- Edge weight = `confidence_score`

**Phase 1 — Local Moves:**
- For each node (sorted by ID for determinism)
- Compute modularity gain of moving to each neighbor's community
- Accept best move
- Repeat until no improvement

**Phase 2 — Aggregation:**
- Collapse communities into super-nodes
- Super-edges = sum of inter-community edge weights
- Self-loops = intra-community edge weights

**Repeat** Phases 1+2 until modularity gain < 0.001

### Louvain Algorithm Detail

Similar to Leiden but:
- No resolution parameter (no refinement phase)
- May converge to local optima faster
- Used as fallback when Leiden collapses (single community on multi-node graph)

### Oversized Community Splitting

Communities exceeding `max(10, 25% of nodes)` are recursively split:

1. Run Leiden on subgraph of oversized community
2. If Leiden produces single community → try Louvain fallback
3. If split succeeds → remap sub-community IDs to global namespace
4. Continue until all communities below threshold

### Final Renumbering

Communities renumbered so:
- **Largest community** → `0`
- **Next largest** → `1`
- ... etc. (descending by size)

This ensures consistent ordering across builds.

### Metrics

- **Modularity Q:** `Σ(actual_edges − expected_edges) / 2m` where m = total edge weight
  - Higher = better community structure
  - Typical range: 0.3–0.7
  - Maximum: 1.0 (perfect partition)
- **Cohesion:** Per-community `actual_edges / max_possible_edges`
  - Density measure: how tightly interconnected each community is

---

## Stage 7: Export & Report

### Export Formats (7)

| Format | File | Module | Use Case |
|--------|------|--------|----------|
| **JSON** | `graph.json` | `export/json.rs` | Machine-readable, always generated, contains full graph + metadata |
| **HTML** | `graph.html` | `export/html.rs` | Interactive viz (vis.js), 2D force-directed layout, search, filters (skip with `--no-viz`) |
| **Obsidian** | `graph.obsidian/` | `export/obsidian.rs` | Full vault: one `.md` per node, YAML frontmatter, Dataview queries, local graph pane |
| **GraphML** | `graph.graphml` | `export/graphml.rs` | XML for Neo4j Desktop, Cytoscape, yEd |
| **SVG** | `graph.svg` | `export/svg.rs` | Static diagram via graphviz, printable |
| **Neo4j** | `graph.cypher` | `export/neo4j.rs` | Cypher script for bulk import; live push with `--features neo4j` |
| **Canvas** | `graph.canvas` | `export/canvas.rs` | JSON Canvas format (Obsidian canvas, Logseq) |

### Report Sections

| Section | Module | Content |
|---------|--------|---------|
| **God Nodes** | `report/god_nodes.rs` | Top N by degree × centrality × PageRank score |
| **Communities** | `report/community_summary.rs` | Per-community: size, cohesion, major entities, role in graph |
| **Surprising** | `report/surprising.rs` | Cross-community edges scored by 6 factors (rarity, bridge importance, etc.) |
| **Questions** | `report/questions.rs` | Suggested investigations: "Why X depends on Y?", "What connects X to Z?" |
| **Gaps** | `report/gaps.rs` | Isolated nodes, singleton communities, ambiguous edges |
| **Diff** | `report/graph_diff.rs` | Snapshot comparison: new/removed nodes/edges (on `--update`) |
| **Hyperedges** | Main report | Split: Semantic (LLM-inferred, 3+ nodes) vs Structural (pattern-detected) |
| **Confidence** | Main report | Breakdown: `EXTRACTED` (%) vs `INFERRED` (%) vs `AMBIGUOUS` (%) |

### Report Generation

After clustering, `generate_report(&graph, &path)` produces `GRAPH_REPORT.md` with:

- Corpus summary (files, word count, languages detected)
- Graph topology (nodes, edges, density, average path length)
- Each section above with Markdown tables, lists, and code blocks
- Token cost (if LLM used)
- Warnings (corpus health, skipped files, unresolved imports)

---

## Cross-cutting: Incremental Rebuild

### `--update` Flow

**Scenario:** Developer modifies 3 files out of 100, re-runs `build . --update`

1. **Load cache + existing graph** from `graph.json` + `.graphify_cache.json`
2. **Discover files** normally (100 files)
3. **Hash all files** (parallel)
4. **Filter via cache:** 97 unchanged → skip, 3 modified → process
5. **Re-parse 3 files** → extract new symbols/edges
6. **Upsert nodes:** Use `node_index` map to preserve existing node references
7. **Update edges:** Merge new edges with old; remove obsolete edges from deleted symbols
8. **Re-cluster** on updated graph
9. **Snapshot diff:** Compare pre-merge and post-merge, print summary
10. **Save:** Updated `graph.json`, cache, cost tracker

### Auto-Diff Output

```
Diff: +12 nodes, -3 nodes, +8 edges, -2 edges
New: src/parser.rs, src/analyzer.rs, ... (first 5)
```

Helps developers track what changed in the graph after editing.

---

## Performance Tuning

### Parallelism

- **AST parsing:** Set `--jobs N` to match CPU cores (default: auto-detect)
- **LLM extraction:** Set `--llm-concurrency N` to balance API rate limits vs latency (default: 3)
- **File hashing:** Automatic via Rayon (parallel)

### Caching

- **Incremental cache (`.graphify_cache.json`):** Skip re-parsing unchanged files (use `--update`)
- **Semantic cache (`.graphify_semantic_cache/`):** Skip re-querying LLM for unchanged documents
- **In-memory graph:** Reused when possible (e.g., `--cluster-only` reloads + re-clusters)

### Output Size

- **Skip HTML:** Use `--no-viz` to skip generating `graph.html` (saves time/space)
- **Filter via `.graphifyignore`:** Reduce corpus size to relevant files only
- **Monitor word count:** Corpus health warnings if > 500K words (high LLM cost)

---

## Troubleshooting

### No nodes extracted

1. Check file discovery: `RUST_LOG=debug graphify build . | grep "Discovered"`
2. Check file classification: Verify extensions in `build_discovery.rs`
3. Check sensitivity filter: See if files matched sensitive patterns
4. Check parser support: Run `RUST_LOG=debug` to see parse errors

### Unresolved imports

1. Expected if using external libraries (not defined locally)
2. Check cross-file resolution: `RUST_LOG=debug` to see resolution attempts
3. Verify `.graphifyignore` doesn't exclude source files

### High token cost

1. Check corpus size: `GRAPH_REPORT.md` shows total words
2. Filter large documents: Add to `.graphifyignore` if not relevant
3. Use `--mode normal` instead of `--mode deep` (fewer inferred edges)

### Slow clustering

1. Check graph size: `GRAPH_REPORT.md` shows node/edge counts
2. Leiden/Louvain scale to 100K nodes with reasonable perf
3. Reduce via `.graphifyignore` if needed

---

## API Reference

### Core Types

**Node:**
- `id: String` — unique identifier (snake_case)
- `label: String` — human-readable name
- `kind: NodeKind` — Code | Document | Paper | Image | Rationale
- `source_file: Option<String>` — relative path to source
- `source_location: Option<String>` — line number `L123` or offset
- `community: Option<u32>` — assigned by clustering
- `metadata: HashMap<String, String>` — arbitrary key-value pairs

**Edge:**
- `from: String`, `to: String` — node IDs
- `kind: EdgeKind` — Contains, Calls, Imports, Extends, Implements, Uses, etc.
- `confidence: Confidence` — Extracted | Inferred | Ambiguous
- `confidence_score: f64` — 0.0–1.0
- `source_file: Option<String>` — where edge was detected
- `metadata: HashMap<String, String>` — edge-specific data

**ExtractionMode:**
- `Normal` — conservative (confidence 0.6–0.9)
- `Deep` — aggressive (confidence 0.4–0.9)

### Configuration

Via CLI, env, or `graphify.toml`:

```toml
[build]
output = "./graphify-out"
jobs = 8
llm_concurrency = 3
mode = "normal"  # or "deep"
no_viz = false
follow_symlinks = false

[llm]
provider = "anthropic"  # or "openai"
model = "claude-3-5-sonnet-20241022"

[video]
enabled = true
model = "base"        # or "tiny", "small", "medium", "large"
language = "en"       # auto-detected if not set
```

