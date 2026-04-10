# Review: Rust Web API Graph

## Graph Statistics

| Metric | Value |
|--------|-------|
| Nodes | 46 |
| Edges | 40 |
| Communities | 12 |
| Modularity (Q) | 0.745 |

## God Nodes

No god nodes detected. The codebase is well-factored — each file has a clear responsibility with no single struct or function becoming a hub. This is ideal architecture.

## Community Analysis

The Louvain algorithm identified 12 communities, closely matching the file structure:

| Community | Cohesion | Key Members |
|-----------|----------|-------------|
| 0 (Database) | 0.25 | Database, connect, find_all_users, insert_user |
| 1 (Auth middleware) | 0.33 | AuthMiddleware, create_session, verify_password |
| 2 (Auth helpers) | 0.40 | hash_password, generate_jwt, decode_jwt |
| 3 (Handlers) | 0.40 | create_user, login, health_check, validate_email |
| 4 (Response) | 0.50 | Response, ok, not_found, unauthorized |
| 5 (Router) | 0.50 | Router, dispatch, new |
| 6 (Models) | 0.67 | LoginRequest, Session |
| 7 (User) | 0.67 | User, is_admin |

**Observation:** Auth logic was correctly split into two communities — the middleware struct (community 1) vs. the helper functions (community 2). This reflects the code's actual separation.

## Edge Quality

- **Contains edges** correctly link structs to their methods (e.g., Database→connect, AuthMiddleware→create_session)
- **No cross-file call edges** — AST extraction doesn't trace function calls across files, only structural containment
- All edges are Extracted confidence (1.0)

## Gaps

- 34 isolated nodes (degree ≤ 1) — most are methods that only have a single Contains edge from their parent struct
- 4 thin communities (< 3 nodes) — main.rs and router.rs entry points
- No surprising connections — expected for pure AST extraction without LLM semantic analysis

## Verdict

**Quality: Good** — The graph accurately captures module structure and code organization. Community detection matches the intended architecture. Adding LLM extraction (`--mode deep`) would reveal cross-file call relationships (handlers→db, handlers→auth) that AST alone cannot detect.
