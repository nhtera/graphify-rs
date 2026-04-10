# Architecture

How graphify-rs turns a directory of files into a queryable knowledge graph.

## Pipeline

```
                  +------------------+
                  |  File Discovery  |  walkdir + .graphifyignore + sensitive filter
                  +--------+---------+
                           |
                  +--------v---------+
                  |  Classification   |  Extension → NodeKind (Code/Document/Paper/Image)
                  +--------+---------+
                           |
                  +--------v---------+
                  | Incremental Hash  |  SHA-256 content hash, skip unchanged (--update)
                  +--------+---------+
                           |
              +------------+-------------+
              |                          |
    +---------v----------+   +-----------v-----------+
    |  AST Parsing       |   |  LLM Extraction       |
    |  (tree-sitter,     |   |  (Anthropic / OpenAI,  |
    |   19 languages,    |   |   docs/papers/images)  |
    |   Rayon parallel)  |   |                        |
    +---------+----------+   +-----------+-----------+
              |                          |
              +------------+-------------+
                           |
                  +--------v---------+
                  | Graph Assembly    |  Dedup nodes by ID, add edges
                  +--------+---------+
                           |
                  +--------v---------+
                  | Louvain Cluster   |  Community detection, modularity score
                  +--------+---------+
                           |
              +------------+-------------+
              |            |             |
    +---------v---+  +-----v------+  +---v-----------+
    |   Report    |  |    HTML    |  |    Export      |
    |   (.md)     |  |    Viz     |  |  (7 formats)  |
    +-------------+  +------------+  +---------------+
```

## Module Responsibilities

| Module | Path | Responsibility |
|--------|------|----------------|
| **cli** | `src/cli.rs` | Clap derive CLI definition — all subcommands and args |
| **config** | `src/config.rs` | GlobalConfig: CLI > env > TOML file > defaults |
| **error** | `src/error.rs` | GraphifyError, ParserError via thiserror |
| **graph** | `src/graph/` | KnowledgeGraph (petgraph StableGraph), Node, Edge, NodeKind, EdgeKind, Confidence |
| **parser** | `src/parser/` | Tree-sitter AST parsers for 19 languages, symbol + relationship extraction |
| **llm** | `src/llm/` | Anthropic + OpenAI clients, prompt engineering, response parsing, hyperedge extraction |
| **cluster** | `src/cluster/` | Louvain community detection on undirected projection |
| **report** | `src/report/` | GRAPH_REPORT.md generation: god nodes, surprising connections, gaps, questions |
| **export** | `src/export/` | 7 formats: JSON, HTML, GraphML, Obsidian, Canvas, SVG, Neo4j |
| **ingest** | `src/ingest/` | URL, arXiv, tweet, PDF, DOCX, XLSX ingestion with SSRF protection |
| **utils** | `src/utils/` | Tokenizer, content hashing |
| **commands** | `src/commands/` | One module per subcommand: build, add, query, report, watch, spec, lint, export |

## Graph Model

Directed graph using `petgraph::StableGraph<Node, Edge, Directed>`. Stable indices survive node removal.

### Node Types

| NodeKind | Source | Description |
|----------|--------|-------------|
| `Code` | AST | Functions, structs, classes, methods, enums |
| `Document` | AST/LLM | Markdown, text, DOCX concepts |
| `Paper` | LLM | arXiv papers, PDFs |
| `Image` | LLM | PNG, JPG, diagrams |
| `Rationale` | AST | `// NOTE:`, `// HACK:`, `// WHY:` comments |

### Edge Types

**Structural (from AST):**

| EdgeKind | Meaning | Example |
|----------|---------|---------|
| `Contains` | Parent has child | `struct Foo` → `fn bar()` |
| `Calls` | Function invokes function | `main()` → `parse_args()` |
| `Imports` | File imports file | `main.rs` → `router.rs` |
| `ImportsFrom` | Imports specific symbol | `handler.rs` → `User` |
| `Implements` | Implements trait/interface | `AuthService` → `Service` |
| `Extends` | Inherits from | `Admin` → `User` |
| `Uses` | Uses a type | `handler()` → `Database` |

**Semantic (from LLM):**

| EdgeKind | Meaning | Example |
|----------|---------|---------|
| `Cites` | Academic citation | paper A → paper B |
| `ConceptuallyRelatedTo` | Thematic link | `batch_processing` → `pipeline` |
| `SharesDataWith` | Data flows between | `rust_core` → `go_utils` |
| `SemanticallySimilarTo` | Cosine/LLM similarity | `validate()` → `check()` |
| `RationaleFor` | Design decision | `error_isolation` → `pipeline` |
| `ParticipatesIn` | Part of a hyperedge | node → group relationship |

**General:**

| EdgeKind | Meaning |
|----------|---------|
| `DependsOn` | Runtime or build dependency |
| `References` | Mentions or links to |
| `Defines` | Declares or defines |
| `Tests` | Test covers target |
| `Documents` | Documentation for |

### Confidence Labels

Every edge carries a confidence classification and numeric score:

| Confidence | Score Range | Source | Meaning |
|------------|-------------|--------|---------|
| `EXTRACTED` | 1.0 | AST parser | Explicitly found in source (import, call, contains) |
| `INFERRED` | 0.4 - 0.9 | LLM | Reasonably deduced from context |
| `AMBIGUOUS` | 0.1 - 0.3 | LLM | Uncertain, flagged for human review |

### Hyperedges

Multi-node group relationships that simple edges can't represent. Extracted by LLM when a concept connects 3+ nodes simultaneously.

```json
{
  "id": "error_isolation_rationale",
  "kind": "RationaleFor",
  "members": ["enrichment_stage", "pipeline_architecture", "validation_stage"],
  "target": "error_isolation",
  "confidence": "INFERRED",
  "confidence_score": 0.85
}
```

## Extraction Schema

### graph.json

```json
{
  "directed": true,
  "nodes": [
    {
      "id": "main_rs_parse_args",
      "label": "parse_args",
      "kind": "code",
      "source_file": "src/main.rs",
      "source_location": "L42",
      "community": 3,
      "metadata": {}
    }
  ],
  "edges": [
    {
      "source": "main_rs",
      "target": "main_rs_parse_args",
      "kind": "contains",
      "confidence": "EXTRACTED",
      "confidence_score": 1.0,
      "weight": 1.0,
      "source_file": "src/main.rs",
      "source_location": null
    }
  ],
  "hyperedges": []
}
```

## Adding a New Language Parser

1. Add tree-sitter grammar to `Cargo.toml`:
   ```toml
   tree-sitter-mylang = "0.x"
   ```

2. Create `src/parser/mylang.rs`:
   ```rust
   use super::*;

   pub fn parse(source: &str, file_path: &str, lang: Language) -> ParseResult {
       let mut parser = Parser::new();
       parser.set_language(&lang).unwrap();
       let tree = parser.parse(source, None).unwrap();
       // Walk AST, extract nodes + edges
       // Return ParseResult { nodes, edges }
   }
   ```

3. Register in `src/parser/mod.rs` → `ParserRegistry::new()`:
   ```rust
   ("mylang_ext", tree_sitter_mylang::LANGUAGE.into()),
   ```

4. Add extension to `src/commands/build_discovery.rs` → `classify_file()`:
   ```rust
   "mylang_ext" => Some(NodeKind::Code),
   ```

5. Add test fixture: `tests/fixtures/sample_project/sample.mylang_ext`

6. Run `cargo test` to verify extraction works.

## Testing

```bash
cargo test              # All tests (unit + E2E)
cargo test --lib        # Unit tests only
cargo test --test '*'   # E2E tests only
RUST_LOG=debug cargo run -- build .  # With tracing
```

Test modules cover: CLI parsing, build pipeline, graph operations, confidence scoring, export formats, security filtering, parser integration (19 languages), LLM response parsing, incremental mode, and configuration precedence.

## Security

See [SECURITY.md](SECURITY.md) for the full threat model and mitigation table.

Key protections:
- Sensitive file filtering (6 regex patterns: .env, certs, SSH keys, cloud credentials)
- SSRF protection (DNS validation, private IP blocking, redirect limiting)
- Path traversal prevention (symlink cycle detection, glob-based filtering)
- 10 MB download size limit
