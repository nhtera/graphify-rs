# Security Policy

## Supported Versions

| Version | Supported |
|---------|-----------|
| 0.1.x | Yes |

## Reporting Vulnerabilities

Please report security issues via GitHub Issues with the `security` label, or email the maintainer directly. Do not open public issues for actively exploitable vulnerabilities — use responsible disclosure.

Expected response time: 48 hours for acknowledgement, 7 days for initial assessment.

## Security Model

graphify-rs processes untrusted input (source code, documents, URLs) and optionally sends content to external LLM APIs. The security model assumes:

- **Local files** are read-only — graphify-rs never modifies input files
- **Network access** is opt-in — only triggered by `add` command (URL/arXiv/tweet ingestion) and LLM extraction
- **LLM API keys** are user-provided via environment variables or config file — never logged or transmitted elsewhere
- **Output files** (graph.json, reports) contain extracted metadata, not raw file contents

## Threat Surface

| Threat | Vector | Mitigation | Status |
|--------|--------|------------|--------|
| **SSRF** | `add` command fetches arbitrary URLs | DNS validation blocks private/loopback IPs; manual redirect handling rejects non-HTTP(S) schemes; 10 redirect cap | Implemented |
| **DNS Rebinding** | DNS resolves to public IP initially, then private IP on follow-up | Pre-flight DNS resolution check before every request; all resolved IPs validated against private ranges | Implemented |
| **Oversized Downloads** | Malicious URL returns unbounded response | 10 MB body size limit; 10-second timeout | Implemented |
| **Path Traversal** | Symlinks escape corpus directory | `walkdir` with cycle detection; optional `--follow-symlinks` flag (off by default) | Implemented |
| **Sensitive File Leakage** | `.env`, private keys, credentials accidentally ingested | 6 compiled regex patterns filter sensitive filenames before processing | Implemented |
| **Prompt Injection** | Malicious content in files manipulates LLM extraction | LLM output is parsed as structured JSON — only node/edge data is accepted; free-text responses are discarded | Partial |
| **XSS in HTML Export** | User-controlled node labels rendered in HTML visualization | Labels are HTML-escaped before insertion into the template | Implemented |
| **Cloud Metadata SSRF** | URL resolves to 169.254.169.254 (cloud metadata endpoint) | Explicit check for cloud metadata IP in private IP validation | Implemented |

## Sensitive File Patterns

Files matching these patterns are automatically excluded from processing:

| Pattern | What It Catches |
|---------|----------------|
| `^\.env(rc\|\..*)?$` | `.env`, `.envrc`, `.env.local`, `.env.production` |
| `\.(pem\|key\|p12\|pfx\|cert\|crt\|der\|p8\|jks)$` | TLS certificates, private keys, keystores |
| `(credential\|secret\|passwd\|password\|token\|private_key)` | Any file with credential keywords in name |
| `^id_(rsa\|dsa\|ecdsa\|ed25519)(\.pub)?$` | SSH key pairs |
| `^\.?(netrc\|pgpass\|htpasswd)$` | Database and HTTP auth files |
| `(aws_credentials\|gcloud_credentials\|service[\._]account)` | Cloud provider credential files |

## Skipped Directories

These directories are always excluded from file discovery:

`.git`, `node_modules`, `target`, `__pycache__`, `.venv`, `venv`, `.tox`, `dist`, `build`, `graph_data`, `graphify-out`

## What graphify-rs Does NOT Do

- **Does not execute code** — files are parsed via tree-sitter AST, never compiled or run
- **Does not modify input files** — strictly read-only access to the corpus
- **Does not store API keys** — keys are read from environment variables or config at runtime
- **Does not phone home** — no telemetry, no analytics, no automatic update checks
- **Does not cache LLM responses with raw content** — semantic cache stores only extracted graph nodes/edges

## Network Calls

Network access occurs only in these situations:

| Feature | When | Destination |
|---------|------|-------------|
| LLM extraction | `build` command with docs/papers/images | Anthropic API or OpenAI API (user-configured) |
| URL ingestion | `add <url>` command | User-specified URL |
| arXiv ingestion | `add <arxiv-url>` command | arxiv.org API |
| Tweet ingestion | `add <tweet-url>` command | Twitter/X API |

All network calls can be avoided by:
1. Using code-only corpora (AST extraction needs no LLM)
2. Not using the `add` command
3. Setting no LLM API key (LLM extraction is skipped gracefully)

## LLM API Key Handling

- Keys are read from `ANTHROPIC_API_KEY` or `OPENAI_API_KEY` environment variables
- Alternatively set in `graphify.toml` under `[llm]` section
- Keys are passed only in HTTP Authorization headers to the configured API endpoint
- Keys are never logged, even at `RUST_LOG=trace` level
- Keys are never written to graph.json or any output file
