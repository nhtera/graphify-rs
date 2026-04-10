# Architecture Overview

This project demonstrates a polyglot microservice architecture with four components communicating across language boundaries.

## Components

### Python Backend (`server.py`)
- REST API server handling HTTP requests
- `UserService` manages user CRUD with an in-memory cache
- `ApiServer` routes requests to the appropriate service method
- Connects to PostgreSQL for persistent storage

### TypeScript Frontend (`client.ts`)
- `ApiClient` provides typed HTTP calls to the backend
- Extends `EventEmitter` for real-time UI updates on user creation
- `buildHeaders()` manages Bearer token authentication

### Rust Core Library (`lib.rs`)
- `Validator` enforces field-level validation rules (Required, MaxLength, Pattern)
- `normalize()` and `hash_value()` provide shared data transforms
- Used by both the Python backend and Go utilities

### Go Utilities (`utils.go`)
- `Logger` for structured logging across all services
- `MetricsCollector` tracks request counts and latencies (thread-safe)
- `HealthCheck()` verifies system readiness

## Data Flow

```
User Request → TypeScript Client → Python Server → Rust Validator → PostgreSQL
                                        ↓
                                  Go Logger/Metrics
```

## Key Design Decisions

1. **Shared validation**: Rust core library ensures consistent rules regardless of calling language
2. **Event-driven updates**: TypeScript client emits events so the UI reacts to backend changes
3. **Centralized logging**: Go logger collects structured logs from all components
4. **Cache-aside pattern**: Python server caches users in memory, falls back to database
