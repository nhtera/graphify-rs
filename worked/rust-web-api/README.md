# Rust Web API Example

A realistic 6-file Rust web API demonstrating how graphify-rs extracts knowledge graphs from a typical backend project.

## Corpus

| File | Description | Lines |
|------|-------------|-------|
| `main.rs` | Entry point — bootstraps server with router and auth middleware | 30 |
| `router.rs` | Route definitions — maps HTTP paths to handler functions | 48 |
| `handlers.rs` | Request handlers — validates auth then delegates to DB layer | 50 |
| `models.rs` | Domain models — User, Session, LoginRequest, Role | 38 |
| `db.rs` | Database layer — PostgreSQL operations for user management | 30 |
| `auth.rs` | Authentication middleware — JWT token generation and password hashing | 55 |

## Run

```bash
graphify-rs build worked/rust-web-api/raw -o worked/rust-web-api/output
graphify-rs report -g worked/rust-web-api/output
```

## Expected Output

- **46 nodes** — functions, structs, enums, rationale comments
- **40 edges** — Contains (struct→method), Imports (file→file)
- **12 communities** — one per logical module (db, auth, handlers, models, router, main)
- **No god nodes** — well-factored code with no single hub

## What It Demonstrates

- AST-only extraction (no LLM API key required)
- Cross-file structural analysis
- Community detection grouping related modules
- Rationale extraction from `// NOTE:` comments
