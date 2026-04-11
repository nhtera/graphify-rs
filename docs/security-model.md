# Security Model — graphify-rs

## Overview

graphify-rs processes untrusted input (source code, documents, URLs) and optionally sends content to external LLM APIs. This document describes the security model, threat surface, and mitigations.

## Security Principles

1. **Read-only** — never modifies input files
2. **Network opt-in** — only when using `add` command or LLM extraction
3. **No telemetry** — zero analytics, tracking, or update checks
4. **Defense in depth** — multiple validation layers
5. **Fail-safe defaults** — sensitive data excluded by default, LLM opt-in via API key

## Threat Model

```mermaid
graph TD
    U[Untrusted Input] --> A[File Discovery]
    U --> B[URL Ingestion]
    U --> C[LLM API Response]
    
    A --> D{Sensitive File Filter}
    D -->|Pass| E[AST Parse]
    D -->|Block| F[Skip .env, keys, creds]
    
    B --> G{URL Validation}
    G -->|Pass| H[Fetch Content]
    G -->|Block| I[Reject private/local]
    
    H --> J{Size Limit}
    J -->|<10MB| K[Process]
    J -->|>10MB| L[Reject]
    
    C --> M{JSON Parse}
    M -->|Valid| N[Extract nodes/edges]
    M -->|Invalid| O[Discard]
    
    E --> P[Label Sanitization]
    K --> P
    N --> P
    P --> Q[Safe Output]
```

## Network Security (SSRF Protection)

### URL Validation (`validate_url()`)

Only `http://` and `https://` schemes allowed. All others rejected.

**Blocked hosts:**

| Category | Blocked Values |
|----------|---------------|
| Loopback | `localhost`, `127.0.0.1`, `0.0.0.0`, `::1` |
| Private Class A | `10.*` |
| Private Class B | `172.16.*` – `172.31.*` |
| Private Class C | `192.168.*` |
| Cloud Metadata | `169.254.169.254`, `metadata.google.internal`, `metadata.google.com` |

### DNS Rebinding Protection

Pre-flight DNS resolution check validates all resolved IPs against private ranges before every request. This prevents attackers from resolving a public domain initially, then changing DNS records to point to private IPs on follow-up requests.

### Download Limits

- Maximum body size: **10 MB**
- Request timeout: **10 seconds**
- Maximum redirects: **10** (manual handling rejects non-HTTP(S) redirect targets)

## Filesystem Security

### Path Traversal Prevention (`prevent_path_traversal()`)

Both the target path and root are canonicalized. The resolved path must start with the canonical root. Symlinks are not followed by default (`walkdir` cycle detection enabled).

### Sensitive File Patterns

6 compiled regex patterns automatically exclude files from processing:

| Pattern | Examples |
|---------|----------|
| `^\.env(rc\|\..*)?$` | `.env`, `.envrc`, `.env.local`, `.env.production` |
| `\.(pem\|key\|p12\|pfx\|cert\|crt\|der\|p8\|jks)$` | TLS certs, private keys, keystores |
| `(credential\|secret\|passwd\|password\|token\|private_key)` | Any file with credential keyword |
| `^id_(rsa\|dsa\|ecdsa\|ed25519)(\.pub)?$` | SSH key pairs |
| `^\.?(netrc\|pgpass\|htpasswd)$` | Database/HTTP auth files |
| `(aws_credentials\|gcloud_credentials\|service[\._]account)` | Cloud provider credentials |

### Skipped Directories

Always excluded: `.git`, `node_modules`, `target`, `__pycache__`, `.venv`, `venv`, `.tox`, `dist`, `build`, `graphify-out`

### Symlink Handling

- Follow symlinks: **off by default** (disabled unless `--follow-symlinks` flag used)
- Cycle detection: **enabled** when following symlinks (prevents infinite loops)
- Traversal validation: All symlink targets must remain within the corpus root

## Data Privacy

### What Stays Local

- **All source code** — parsed via tree-sitter AST locally, never sent to any API
- **graph.json** — stays on disk, never transmitted
- **Reports** — generated locally (HTML, Markdown, Obsidian, etc.)

### What Goes to LLM APIs

- **Documents** (.md, .txt, .rst, .docx, .xlsx) — content sent for semantic extraction *only when API key is configured*
- **Papers** (.pdf) — content sent for semantic extraction *only when API key is configured*
- **Images** (.png, .jpg, etc.) — sent for vision extraction *only when API key is configured*

Gracefully skipped if no LLM API key is set.

### API Key Handling

- Read from environment variables (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`) or `graphify.toml`
- Passed only in HTTP Authorization headers to configured API endpoint
- Never logged (even at `RUST_LOG=trace` level)
- Never written to graph.json or any output file
- Never cached or persisted beyond runtime

## Output Safety

### Label Sanitization (`sanitize_label()`)

All user-controlled labels undergo sanitization before rendering:

1. **Strip control characters** (null bytes, bell, ESC, etc.)
2. **Truncate to 256 characters** maximum
3. **HTML-escape** `<`, `>`, `&` to prevent XSS in HTML export

### HTML Export XSS Prevention

Node labels are HTML-escaped before insertion into the vis.js visualization template. JavaScript strings are properly escaped to prevent injection.

## Network Call Audit

| Feature | Trigger | Destination | Opt-Out |
|---------|---------|-------------|---------|
| LLM extraction | `build` with docs/papers/images | Anthropic API or OpenAI API | Don't set API key |
| URL ingestion | `add <url>` | User-specified URL | Don't use `add` |
| arXiv ingestion | `add <arxiv-url>` | arxiv.org API | Don't use `add` |
| Tweet ingestion | `add <tweet-url>` | Twitter/X oEmbed API | Don't use `add` |

### Running Fully Offline

To operate graphify-rs with zero network access:

1. **Use code-only corpora** — no `.md`, `.pdf`, or image files
2. **Don't use the `add` command** — skips all URL/arXiv/tweet ingestion
3. **Don't set any LLM API key** — LLM extraction is skipped gracefully

## Threat Surface & Mitigations

| Threat | Vector | Mitigation | Status |
|--------|--------|------------|--------|
| **SSRF** | `add` command fetches arbitrary URLs | DNS validation blocks private/loopback IPs; manual redirect handling rejects non-HTTP(S) schemes; 10 redirect cap | Implemented |
| **DNS Rebinding** | DNS resolves to public IP initially, then private IP on follow-up | Pre-flight DNS resolution check before every request; all resolved IPs validated against private ranges | Implemented |
| **Oversized Downloads** | Malicious URL returns unbounded response | 10 MB body size limit; 10-second timeout | Implemented |
| **Path Traversal** | Symlinks or `../` sequences escape corpus directory | `walkdir` with cycle detection; optional `--follow-symlinks` flag (off by default) | Implemented |
| **Sensitive File Leakage** | `.env`, private keys, credentials accidentally ingested | 6 compiled regex patterns filter sensitive filenames before processing | Implemented |
| **Prompt Injection** | Malicious content in files manipulates LLM extraction | LLM output is parsed as structured JSON — only node/edge data is accepted; free-text responses are discarded | Implemented |
| **XSS in HTML Export** | User-controlled node labels rendered in HTML visualization | Labels are HTML-escaped before insertion into the template | Implemented |
| **Cloud Metadata SSRF** | URL resolves to 169.254.169.254 or GCP metadata endpoints | Explicit check for cloud metadata IP and hostname in private IP validation | Implemented |

## What graphify-rs Does NOT Do

- **Execute code** — files are parsed via tree-sitter AST, never compiled or run
- **Modify input files** — strictly read-only access to the corpus
- **Store API keys in output** — keys never appear in graph.json or reports
- **Phone home** — no telemetry, analytics, or automatic update checks
- **Cache raw LLM content** — only extracted nodes/edges are cached
- **Follow untrusted symlinks by default** — cycle detection and explicit opt-in flag

## Reporting Vulnerabilities

Report security issues via GitHub Issues with the `security` label, or email the maintainer directly. Do not open public issues for actively exploitable vulnerabilities — use responsible disclosure.

**Expected response times:**
- 48 hours for acknowledgement
- 7 days for initial assessment
- 30 days for patch release (target)
