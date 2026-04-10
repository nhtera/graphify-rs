# Mixed Corpus Example

A 4-file corpus mixing Rust code with Markdown documentation, demonstrating how graphify-rs combines AST extraction with LLM semantic analysis.

## Corpus

| File | Type | Description | Lines |
|------|------|-------------|-------|
| `processor.rs` | Code | Data processor — validates and transforms records | 65 |
| `pipeline.rs` | Code | Pipeline orchestrator — chains processors with error handling | 111 |
| `design_notes.md` | Doc | Design rationale: architecture decisions and trade-offs | 45 |
| `api_spec.md` | Doc | REST API specification for the data processing service | 55 |

## Run

```bash
graphify-rs build worked/mixed-corpus/raw -o worked/mixed-corpus/output
graphify-rs report -g worked/mixed-corpus/output
```

## Expected Output

- **55 nodes** — AST symbols from Rust code + LLM-extracted concepts from docs
- **46 edges** — Contains, DependsOn, ConceptuallyRelatedTo, RationaleFor
- **21 communities** — code modules + document concept clusters
- **1 hyperedge** — error_isolation ← enrichment_stage, pipeline_architecture, validation_stage

## What It Demonstrates

- Code + documentation graph in a single corpus
- LLM extraction of concepts, decisions, and rationale from Markdown
- Hyperedge detection linking multiple concepts
- Surprising connections between design docs and implementation
- God nodes emerging from architectural concepts (not just code)
