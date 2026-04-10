# Multi-Language Example

A 5-file polyglot project demonstrating graphify-rs handling Python, TypeScript, Rust, Go, and Markdown in a single corpus.

## Corpus

| File | Language | Description | Lines |
|------|----------|-------------|-------|
| `server.py` | Python | REST API server with UserService and ApiServer classes | 48 |
| `client.ts` | TypeScript | Frontend API client with typed HTTP calls | 48 |
| `lib.rs` | Rust | Core validation library with Validator struct | 48 |
| `utils.go` | Go | Logging, metrics collection, and health checks | 60 |
| `architecture.md` | Markdown | Design doc linking all components | 40 |

## Run

```bash
graphify-rs build worked/multi-lang/raw -o worked/multi-lang/output
graphify-rs report -g worked/multi-lang/output
```

## Expected Output

- **64 nodes** — AST symbols from 4 languages + LLM-extracted concepts from Markdown
- **63 edges** — structural Contains + semantic SharesDataWith, RationaleFor
- **15 communities** — language-specific clusters + cross-language semantic groups
- **4 god nodes** — one per language file (server.py, utils.go, lib.rs, client.ts)

## What It Demonstrates

- Cross-language AST parsing (Python + TypeScript + Rust + Go)
- LLM extraction from Markdown design documents
- Semantic edges connecting components across language boundaries
- God node detection identifying central files in a polyglot system
