# Data Model — graphify-rs

## Overview

graphify-rs represents knowledge as a **directed property graph** where:
- **Nodes** represent entities: code constructs, documents, papers, images, and rationale
- **Edges** represent relationships: structural (from AST), semantic (from LLM), or general connections
- **Confidence tagging** tracks certainty: Extracted (AST) vs. Inferred/Ambiguous (LLM)
- **Hyperedges** group 3+ nodes into multi-entity relationships

The graph is internally stored as `petgraph::StableGraph<Node, Edge, Directed>` with O(1) node lookup via `HashMap<String, NodeIndex>`. Edges preserve directionality for semantic fidelity (calls, imports, extends), but `neighbors_undirected()` is used for clustering.

## Graph Schema

```mermaid
erDiagram
    KnowledgeGraph ||--o{ Node : contains
    KnowledgeGraph ||--o{ Edge : contains
    KnowledgeGraph ||--o{ Hyperedge : contains
    
    Node {
        string id PK "snake_case, e.g. main_rs_parse_args"
        string label "human-readable name"
        NodeKind kind "Code, Document, Paper, Image, Rationale"
        string source_file "relative path to origin"
        string source_location "line number, e.g. L42"
        u32 community "cluster ID after detection"
        map metadata "author, contributor, captured_at, etc."
    }
    
    Edge {
        EdgeKind kind "Contains, Calls, Cites, etc."
        Confidence confidence "Extracted, Inferred, Ambiguous"
        f64 confidence_score "0.0-1.0"
        f64 weight "for graph algorithms"
        string source_file "where found"
        string source_location "line info"
    }
    
    Hyperedge {
        string id "unique identifier"
        string label "group description"
        list node_ids "member node IDs"
        Confidence confidence "group confidence"
        f64 confidence_score "group score"
    }
```

## Node Types

Nodes are classified into 5 `NodeKind` variants, each tagged by source:

| NodeKind | Description | Source | Confidence | Example ID |
|----------|-------------|--------|-----------|------------|
| `Code` | Functions, classes, structs, imports, constants | tree-sitter AST | Extracted (1.0) | `main_rs_parse_args` |
| `Document` | Markdown files, plaintext, RST documentation | LLM extraction | Inferred (0.4–0.9) | `readme_md_introduction` |
| `Paper` | Academic papers (PDF extracted, arXiv metadata) | LLM extraction | Inferred (0.4–0.9) | `arxiv_2401_12345_abstract` |
| `Image` | PNG, JPG, SVG diagrams, screenshots | LLM vision extraction | Inferred (0.4–0.9) | `architecture_png_database_layer` |
| `Rationale` | Docstrings, NOTE/HACK/TODO/FIXME/WHY/RATIONALE comments | tree-sitter AST | Extracted (1.0) | `main_rs_l42_note` |

### Node ID Generation

Node IDs are deterministic and content-addressable via `make_id()`:
1. Concatenate parts with underscore: `["src/main.rs", "parse_args"]` → `"src/main.rs_parse_args"`
2. Replace non-alphanumeric chars (except `_`) with underscore: `"src/main.rs_parse_args"` → `"src_main_rs_parse_args"`
3. Convert to lowercase
4. Deduplicate consecutive underscores

**Example:** `make_id(&["src/main.rs", "parse_args"])` → `"src_main_rs_parse_args"`

This matching with Python's `_make_id()` ensures cross-version graph compatibility.

### Node Metadata

Nodes carry optional `metadata: HashMap<String, String>` for contextual data:
- `author` — original author if tracked
- `contributor` — who modified/enriched the node
- `captured_at` — timestamp (ISO 8601 format)
- `source_url` — external URL (for papers, external docs)
- `community_label` — human-friendly cluster label (assigned after clustering)
- Custom key-value pairs from LLM extraction

## Edge Types

Edges are classified into 18 `EdgeKind` variants across three categories:

### Structural Edges (AST-derived)

These edges are always extracted with confidence score **1.0** from tree-sitter parsing:

| EdgeKind | Direction | Description | Example |
|----------|-----------|-------------|---------|
| `Contains` | file → entity | File contains function/class/module | `src_main_rs` → `src_main_rs_parse_args` |
| `Calls` | caller → callee | Function/method invocation | `main` → `parse_args` |
| `Imports` | importer → imported | Entire module import | `app_py` → `utils_py` |
| `ImportsFrom` | module → item | Specific import: `from X import Y` | `app_py` → `parse_json` |
| `Implements` | type → trait/interface | Trait/interface implementation | `MyStruct` → `Display` |
| `Extends` | child → parent | Inheritance/extension (class, struct) | `AdminUser` → `User` |
| `Uses` | user → used | Type/value usage in expression | `handler` → `Config` |

### Semantic Edges (LLM-derived)

These edges are inferred by the LLM with confidence scores **0.4–0.9**:

| EdgeKind | Direction | Description | Confidence Range |
|----------|-----------|-------------|-----------------|
| `Cites` | citing → cited | Citation or reference to another work | 0.6–0.9 |
| `ConceptuallyRelatedTo` | bidirectional | Shared abstract concept | 0.4–0.8 |
| `SharesDataWith` | producer → consumer | Data flow or shared state | 0.5–0.9 |
| `SemanticallySimilarTo` | bidirectional | Similar meaning or purpose | 0.4–0.7 |
| `RationaleFor` | rationale → code | Design justification/WHY for code | 0.6–0.9 |
| `ParticipatesIn` | node → hyperedge | Member of multi-node group | 0.5–0.8 |

### General Edges

These edges abstract common relationships detected by AST or LLM:

| EdgeKind | Description |
|----------|-------------|
| `DependsOn` | Direct dependency relationship |
| `References` | General reference (weaker than specific types) |
| `Defines` | Definition/declaration relationship |
| `Tests` | Test code → tested production code |
| `Documents` | Documentation → documented code |

## Confidence Model

The `Confidence` enum tracks **certainty** of edges with 3 levels:

| Level | Serde Repr. | Default Score | Source | Usage |
|-------|------------|----------------|--------|-------|
| `Extracted` | `EXTRACTED` | 1.0 | tree-sitter AST | All structural edges; explicit code relationships |
| `Inferred` | `INFERRED` | 0.7 | LLM extraction | High-confidence semantic inferences |
| `Ambiguous` | `AMBIGUOUS` | 0.2 | LLM extraction | Uncertain relationships; flagged for manual review |

Each edge carries:
- `confidence: Confidence` — level enum
- `confidence_score: f64` — numeric value (0.0–1.0) from LLM or 1.0 from AST
- `weight: f64` — for graph algorithms (defaults to `confidence_score`)

**Example:** A `Calls` edge (AST-extracted) has confidence 1.0; a `ConceptuallyRelatedTo` edge inferred by LLM may be 0.6–0.8 based on token probability.

### Confidence Defaults

```rust
impl Confidence {
    pub fn default_score(&self) -> f64 {
        match self {
            Confidence::Extracted => 1.0,
            Confidence::Inferred => 0.7,
            Confidence::Ambiguous => 0.2,
        }
    }
}
```

## Hyperedge Model

A **hyperedge** represents a single relationship involving **3+ nodes** (group relationships). Two categories:

### Semantic Hyperedges (LLM-extracted)

Example: "Error isolation is the rationale for validation, enrichment, and pipeline design"
- Nodes: `[validation, enrichment, pipeline_design]`
- Label: "Error isolation rationale"
- Confidence: Inferred (0.5–0.8)

### Structural Hyperedges (pattern-detected)

Example: Multiple functions sharing the same import pattern
- Nodes: `[func_a, func_b, func_c]`
- Label: "HTTP handler functions"
- Confidence: Extracted (1.0)

### Hyperedge Structure

```rust
pub struct Hyperedge {
    pub id: String,                    // Unique ID (e.g., "rationale_001")
    pub label: String,                 // Human-readable group name
    pub node_ids: Vec<String>,         // Member node IDs
    pub confidence: Confidence,        // Group confidence level
    pub confidence_score: f64,         // Numeric score (0.0–1.0)
}
```

## Serialization Formats

### graph.json Schema

The primary export format is JSON with nodes, edges, and hyperedges:

```json
{
  "directed": true,
  "nodes": [
    {
      "id": "src_main_rs",
      "label": "src/main.rs",
      "kind": "code",
      "source_file": "src/main.rs",
      "source_location": null,
      "community": 0,
      "metadata": {
        "author": "team",
        "captured_at": "2024-04-11T10:30:00Z"
      }
    },
    {
      "id": "src_main_rs_parse_args",
      "label": "parse_args",
      "kind": "code",
      "source_file": "src/main.rs",
      "source_location": "L42",
      "community": 0,
      "metadata": {}
    }
  ],
  "edges": [
    {
      "source": "src_main_rs",
      "target": "src_main_rs_parse_args",
      "kind": "contains",
      "confidence": "EXTRACTED",
      "confidence_score": 1.0,
      "weight": 1.0,
      "source_file": "src/main.rs",
      "source_location": null
    },
    {
      "source": "main_function",
      "target": "parse_args",
      "kind": "calls",
      "confidence": "EXTRACTED",
      "confidence_score": 1.0,
      "weight": 1.0,
      "source_file": "src/main.rs",
      "source_location": "L10"
    }
  ],
  "hyperedges": [
    {
      "id": "auth_stack_001",
      "label": "Authentication Stack",
      "node_ids": ["login_handler", "jwt_validator", "session_store"],
      "confidence": "INFERRED",
      "confidence_score": 0.75
    }
  ]
}
```

**Serialization Details:**
- `NodeKind` serializes as lowercase snake_case: `code`, `document`, `paper`, `image`, `rationale`
- `Confidence` serializes as uppercase snake_case: `EXTRACTED`, `INFERRED`, `AMBIGUOUS`
- `EdgeKind` serializes as lowercase snake_case: `contains`, `calls`, `cites`, etc.
- Optional fields (e.g., `source_location`, `community`) may be `null`

### .graphify_cache.json Schema

Incremental cache format tracking file hashes for skipped processing:

```json
{
  "version": 1,
  "files": {
    "src/main.rs": {
      "sha256": "a1b2c3d4e5f6...",
      "node_id": "src_main_rs",
      "nodes": ["src_main_rs", "src_main_rs_parse_args"],
      "edges": [
        ["src_main_rs", "src_main_rs_parse_args", "contains"]
      ]
    },
    "README.md": {
      "sha256": "f6e5d4c3b2a1...",
      "node_id": "readme_md",
      "nodes": ["readme_md"],
      "edges": []
    }
  }
}
```

**Hash Strategy:**
- SHA256 content hash for each file
- For Markdown files: YAML frontmatter is stripped before hashing so metadata-only changes don't invalidate the cache
- Incremental builds skip files where `cached_hash == current_hash`

## Configuration Schema

### graphify.toml Full Reference

```toml
# Core settings
output_dir = "./graphify-out"        # Output directory for graph data
jobs = 4                             # Worker threads (null = auto-detect)
verbose = false                      # Enable verbose logging
log_level = "info"                   # Log level: "debug", "trace", "info", "warn"

# LLM integration settings
[llm]
provider = "anthropic"               # "anthropic" | "openai" | "gemini"
api_key = "sk-ant-..."               # Anthropic API key (fallback: ANTHROPIC_API_KEY)
openai_api_key = "sk-..."            # OpenAI API key (fallback: OPENAI_API_KEY)
gemini_api_key = "..."               # Google Gemini key (fallback: GOOGLE_API_KEY)
model = "claude-sonnet-4-20250514"   # Model identifier
base_url = "https://api.anthropic.com"   # Anthropic API endpoint
openai_base_url = "https://api.openai.com"   # OpenAI API endpoint
gemini_base_url = "https://generativelanguage.googleapis.com"   # Gemini endpoint
max_tokens = 4096                    # Max output tokens per request
timeout_secs = 60                    # Request timeout in seconds

# Video/audio transcription settings
[video]
whisper_model = "base"               # Whisper model: "base" | "small" | "medium" | "large"
whisper_prompt = "..."               # Domain-aware prompt for transcription
whisper_language = "en"              # Language hint: "en", "ja", etc.
```

### Environment Variable Precedence

Configuration resolves in order: **CLI args > environment variables > TOML file > defaults**

| Environment Variable | Config Field | Default |
|---------------------|-------------|---------|
| `GRAPHIFY_OUTPUT` | `output_dir` | `./graphify-out` |
| `GRAPHIFY_JOBS` | `jobs` | Auto-detect CPU count |
| `ANTHROPIC_API_KEY` | `llm.api_key` | None (AST-only mode) |
| `ANTHROPIC_AUTH_TOKEN` | `llm.api_key` (fallback) | None |
| `OPENAI_API_KEY` | `llm.openai_api_key` | None |
| `GOOGLE_API_KEY` | `llm.gemini_api_key` | None (fallback) |
| `GEMINI_API_KEY` | `llm.gemini_api_key` | None |
| `LLM_PROVIDER` | `llm.provider` | `"anthropic"` |
| `ANTHROPIC_DEFAULT_SONNET_MODEL` | `llm.model` | `"claude-sonnet-4-20250514"` |
| `ANTHROPIC_BASE_URL` | `llm.base_url` | `"https://api.anthropic.com"` |
| `OPENAI_BASE_URL` | `llm.openai_base_url` | `"https://api.openai.com"` |
| `GRAPHIFY_WHISPER_MODEL` | `video.whisper_model` | `"base"` |
| `GRAPHIFY_WHISPER_PROMPT` | `video.whisper_prompt` | None |
| `GRAPHIFY_WHISPER_LANG` | `video.whisper_language` | None |
| `RUST_LOG` | N/A | `"info"` |

### Config File Locations

Configuration files are searched in order (first found is used):
1. `./graphify.toml` — Project-local configuration (checked first, highest priority)
2. `~/.config/graphify-rs/config.toml` — XDG user configuration (fallback)

**Example ~/.config/graphify-rs/config.toml:**
```toml
output_dir = "~/Projects/graphs"
jobs = 8

[llm]
provider = "openai"
api_key = "sk-proj-..."
model = "gpt-4o"
max_tokens = 8192

[video]
whisper_model = "medium"
whisper_language = "en"
```

## Graph Operations

### Building the Graph

1. **File Discovery** (`build_discovery.rs`): Walk project directories, classify files by extension, apply `.graphifyignore` filters
2. **AST Extraction** (`parser/extractor.rs`): Parallel tree-sitter parsing (Rayon), produce structural nodes & edges
3. **LLM Extraction** (`build_llm_extraction.rs`): Sequential async extraction for documents, papers, images; add semantic nodes & edges
4. **Deduplication** (`semantic_merge_dedup()`): Merge near-duplicate nodes by Levenshtein distance
5. **Clustering** (`cluster/mod.rs`): Leiden (primary) or Louvain (fallback) community detection
6. **Reporting** (`report/`): Generate god nodes, surprising edges, gaps, questions
7. **Export** (`export/`): Format graph to JSON, HTML, Obsidian, GraphML, Canvas, SVG, or Neo4j

### Node Lookup

- **By ID** (O(1)): `kg.get_node(id)` via `HashMap<String, NodeIndex>`
- **All neighbors** (undirected): `kg.neighbors_undirected(id)` for clustering
- **With edge info**: `kg.neighbors_with_edges(id)` includes edge direction & weight

### Edge Deduplication

When adding an edge, if an edge with the same `kind` already exists between the same two nodes, the existing edge is returned (no duplicate added).

### Serialization

- **Save**: `kg.save_to_json(path)` — Pretty-printed JSON
- **Load**: `KnowledgeGraph::load_from_json(path)` — Reconstructs full graph with `node_index` map

## Backwards Compatibility

- `directed` field defaults to `true` for JSON files without this field
- `weight` field defaults to `1.0` for edges deserialized from old JSON
- Node ID generation matches Python's `_make_id()` for cross-version compatibility
