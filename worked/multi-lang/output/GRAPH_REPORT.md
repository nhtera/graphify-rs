# Knowledge Graph Report

## Summary

- **Nodes:** 64
- **Edges:** 63
- **Communities:** 15

## God Nodes

- **Python Backend (server.py)** — 8 edges, score 0.67 (community 3)
- **Go Utilities (utils.go)** — 7 edges, score 0.52 (community 4)
- **Rust Core Library (lib.rs)** — 5 edges, score 0.36 (community 8)
- **TypeScript Frontend (client.ts)** — 4 edges, score 0.31 (community 7)
- **Polyglot Microservice Architecture** — 4 edges, score 0.29 (community 8)
- **In-Memory Cache** — 3 edges, score 0.22 (community 3)
- **ApiClient** — 2 edges, score 0.15 (community 7)
- **PostgreSQL** — 2 edges, score 0.13 (community 3)
- **ApiServer** — 1 edges, score 0.07 (community 3)
- **Bearer Token Authentication** — 1 edges, score 0.07 (community 7)

## Communities

### Community 0 — Code: utils.go, Error, Info

- **Size:** 9 nodes
- **Cohesion:** 0.22
- **Top nodes:** utils_go, utils_go_*logger_error, utils_go_*logger_info, utils_go_*metricscollector_increment, utils_go_*metricscollector_recordtiming, utils_go_healthcheck, utils_go_metricscollector, utils_go_newlogger

### Community 1 — Code: UserService, NOTE: Backend API server — handles user requests and coordinates with Rust core, __init__

- **Size:** 7 nodes
- **Cohesion:** 0.29
- **Top nodes:** server_py_userservice, server_py_rationale_l1, server_py_userservice___init__, server_py_userservice__fetch_from_db, server_py_userservice_create_user, server_py_userservice_docstring, server_py_userservice_get_user

### Community 2 — Code: ApiClient, constructor, createUser

- **Size:** 6 nodes
- **Cohesion:** 0.33
- **Top nodes:** client_ts_apiclient, client_ts_apiclient_constructor, client_ts_apiclient_createuser, client_ts_apiclient_getuser, client_ts_apiclient_request, client_ts_apiclient_settoken

### Community 3 — Code: Python Backend (server.py), In-Memory Cache, PostgreSQL

- **Size:** 6 nodes
- **Cohesion:** 0.40
- **Top nodes:** python_backend, in_memory_cache, postgresql, api_server, cache_aside_pattern, user_service

### Community 4 — Code: Go Utilities (utils.go), Centralized Logging, HealthCheck()

- **Size:** 5 nodes
- **Cohesion:** 0.40
- **Top nodes:** go_utilities, centralized_logging, health_check, logger, metrics_collector

### Community 5 — Code: Validator, NOTE: Core processing library — shared validation and transform logic, add_rule

- **Size:** 5 nodes
- **Cohesion:** 0.40
- **Top nodes:** lib_rs_validator, lib_rs_rationale_l1, lib_rs_validator_add_rule, lib_rs_validator_new, lib_rs_validator_validate

### Community 6 — Code: ApiServer, __init__, REST API server exposing user management endpoints.

- **Size:** 5 nodes
- **Cohesion:** 0.40
- **Top nodes:** server_py_apiserver, server_py_apiserver___init__, server_py_apiserver_docstring, server_py_apiserver_handle_request, server_py_apiserver_start

### Community 7 — Document: TypeScript Frontend (client.ts), ApiClient, Bearer Token Authentication

- **Size:** 4 nodes
- **Cohesion:** 0.50
- **Top nodes:** typescript_frontend, api_client, bearer_token_auth, event_driven_updates

### Community 8 — Code: Rust Core Library (lib.rs), Polyglot Microservice Architecture, Shared Validation

- **Size:** 4 nodes
- **Cohesion:** 0.50
- **Top nodes:** rust_core_library, polyglot_microservice_architecture, shared_validation, validator

### Community 9 — Code: client.ts, ApiResponse, buildHeaders

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** client_ts, client_ts_apiresponse, client_ts_buildheaders

### Community 10 — Code: lib.rs, hash_value, normalize

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** lib_rs, lib_rs_hash_value, lib_rs_normalize

### Community 11 — Rationale: User, NOTE: Frontend API client — communicates with Python backend server

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** client_ts_user, client_ts_rationale_l1

### Community 12 — Code: server.py, create_server

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** server_py, server_py_create_server

### Community 13 — Rationale: Logger, NOTE: Utility functions — logging, metrics collection, and health checks

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** utils_go_logger, utils_go_rationale_l1

### Community 14 — Document: architecture.md

- **Size:** 1 nodes
- **Cohesion:** 1.00
- **Top nodes:** architecture_md

## Surprising Connections

- **typescript_frontend** → **event_driven_updates** — RationaleFor (Inferred, confidence 85%, surprise 32%)
- **rust_core_library** → **go_utilities** — SharesDataWith (Inferred, confidence 85%, surprise 26%)
- **go_utilities** → **python_backend** — SharesDataWith (Inferred, confidence 85%, surprise 26%)
- **in_memory_cache** → **postgresql** — DependsOn (Inferred, confidence 85%, surprise 12%)

## Ambiguous Edges

_No ambiguous edges found._

## Gaps & Issues

### Isolated Nodes (degree ≤ 1)

- api_server
- architecture_md
- bearer_token_auth
- cache_aside_pattern
- centralized_logging
- client_ts_apiclient_constructor
- client_ts_apiclient_createuser
- client_ts_apiclient_getuser
- client_ts_apiclient_request
- client_ts_apiclient_settoken
- client_ts_apiresponse
- client_ts_buildheaders
- client_ts_rationale_l1
- event_driven_updates
- health_check
- lib_rs_hash_value
- lib_rs_normalize
- lib_rs_rationale_l1
- lib_rs_validator_add_rule
- lib_rs_validator_new
- lib_rs_validator_validate
- logger
- metrics_collector
- server_py_apiserver___init__
- server_py_apiserver_docstring
- server_py_apiserver_handle_request
- server_py_apiserver_start
- server_py_create_server
- server_py_rationale_l1
- server_py_userservice___init__
- server_py_userservice__fetch_from_db
- server_py_userservice_create_user
- server_py_userservice_docstring
- server_py_userservice_get_user
- shared_validation
- user_service
- utils_go_*logger_error
- utils_go_*logger_info
- utils_go_*metricscollector_increment
- utils_go_*metricscollector_recordtiming
- utils_go_healthcheck
- utils_go_metricscollector
- utils_go_newlogger
- utils_go_newmetricscollector
- utils_go_rationale_l1
- validator

### Thin Communities (< 3 nodes)

- Community 11
- Community 12
- Community 13
- Community 14

## Hyperedges

_No hyperedge patterns detected._

## Suggested Questions

1. What role does `Python Backend (server.py)` play across the codebase? (8 connections)
2. How do community 0 (Code: utils.go, Error, Info) and community 1 (Code: UserService, NOTE: Backend API server — handles user requests and coordinates with Rust core, __init__) interact?
3. Why is `typescript_frontend` connected to `event_driven_updates`? (RationaleFor, confidence 85%)
4. What are the isolated components and should they be connected?
5. Trace the dependency chain from `Python Backend (server.py)` to `Go Utilities (utils.go)`
6. Verify: are the inferred connections to `Go Utilities (utils.go)` accurate?
7. How does `Rust Core Library (lib.rs)` bridge communities 3, 4, 8?

