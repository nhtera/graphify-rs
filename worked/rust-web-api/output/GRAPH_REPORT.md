# Knowledge Graph Report

## Summary

- **Nodes:** 46
- **Edges:** 40
- **Communities:** 12

## God Nodes

_No significant hub nodes detected._

## Communities

### Community 0 — Code: Database, db.rs, connect

- **Size:** 8 nodes
- **Cohesion:** 0.25
- **Top nodes:** db_rs_database, db_rs, db_rs_database_connect, db_rs_database_delete_user, db_rs_database_find_all_users, db_rs_database_find_user_by_email, db_rs_database_insert_user, db_rs_rationale_l1

### Community 1 — Code: AuthMiddleware, create_session, new

- **Size:** 6 nodes
- **Cohesion:** 0.33
- **Top nodes:** auth_rs_authmiddleware, auth_rs_authmiddleware_create_session, auth_rs_authmiddleware_new, auth_rs_authmiddleware_validate_token, auth_rs_authmiddleware_verify_password, auth_rs_rationale_l1

### Community 2 — Code: auth.rs, current_timestamp, decode_jwt

- **Size:** 5 nodes
- **Cohesion:** 0.40
- **Top nodes:** auth_rs, auth_rs_current_timestamp, auth_rs_decode_jwt, auth_rs_generate_jwt, auth_rs_hash_password

### Community 3 — Code: handlers.rs, create_user, health_check

- **Size:** 5 nodes
- **Cohesion:** 0.40
- **Top nodes:** handlers_rs, handlers_rs_create_user, handlers_rs_health_check, handlers_rs_login, handlers_rs_validate_email

### Community 4 — Code: Response, not_found, ok

- **Size:** 4 nodes
- **Cohesion:** 0.50
- **Top nodes:** router_rs_response, router_rs_response_not_found, router_rs_response_ok, router_rs_response_unauthorized

### Community 5 — Code: Router, NOTE: Route definitions — maps HTTP paths to handler functions, dispatch

- **Size:** 4 nodes
- **Cohesion:** 0.50
- **Top nodes:** router_rs_router, router_rs_rationale_l1, router_rs_router_dispatch, router_rs_router_new

### Community 6 — Code: models.rs, LoginRequest, Session

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** models_rs, models_rs_loginrequest, models_rs_session

### Community 7 — Code: User, NOTE: Domain models — shared across handlers, db, and auth layers, is_admin

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** models_rs_user, models_rs_rationale_l1, models_rs_user_is_admin

### Community 8 — Rationale: list_users, NOTE: Request handlers — each validates auth then delegates to db layer

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** handlers_rs_list_users, handlers_rs_rationale_l1

### Community 9 — Code: main.rs, main

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** main_rs, main_rs_main

### Community 10 — Code: AppState, NOTE: Application entry point — bootstraps server with router and auth middleware

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** main_rs_appstate, main_rs_rationale_l1

### Community 11 — Code: router.rs, create_router

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** router_rs, router_rs_create_router

## Surprising Connections

_No surprising connections found._

## Ambiguous Edges

_No ambiguous edges found._

## Gaps & Issues

### Isolated Nodes (degree ≤ 1)

- auth_rs_authmiddleware_create_session
- auth_rs_authmiddleware_new
- auth_rs_authmiddleware_validate_token
- auth_rs_authmiddleware_verify_password
- auth_rs_current_timestamp
- auth_rs_decode_jwt
- auth_rs_generate_jwt
- auth_rs_hash_password
- auth_rs_rationale_l1
- db_rs
- db_rs_database_connect
- db_rs_database_delete_user
- db_rs_database_find_all_users
- db_rs_database_find_user_by_email
- db_rs_database_insert_user
- db_rs_rationale_l1
- handlers_rs_create_user
- handlers_rs_health_check
- handlers_rs_login
- handlers_rs_rationale_l1
- handlers_rs_validate_email
- main_rs_main
- main_rs_rationale_l1
- models_rs_loginrequest
- models_rs_rationale_l1
- models_rs_session
- models_rs_user_is_admin
- router_rs_create_router
- router_rs_rationale_l1
- router_rs_response_not_found
- router_rs_response_ok
- router_rs_response_unauthorized
- router_rs_router_dispatch
- router_rs_router_new

### Thin Communities (< 3 nodes)

- Community 8
- Community 9
- Community 10
- Community 11

## Hyperedges

_No hyperedge patterns detected._

## Suggested Questions

1. How do community 0 (Code: Database, db.rs, connect) and community 1 (Code: AuthMiddleware, create_session, new) interact?
2. What are the isolated components and should they be connected?
3. How does `AuthMiddleware` bridge communities 2, 1?

