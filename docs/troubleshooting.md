# Troubleshooting — graphify-rs

## Common Issues

### No nodes extracted from my project
**Symptom:** `graphify-rs build .` completes but graph has 0 nodes.

**Causes:**
1. No supported file extensions in directory — check [supported languages](../README.md#file-types)
2. `.graphifyignore` too aggressive — check patterns in project root and ancestor dirs up to `.git` boundary
3. All files filtered as sensitive — `.env`, credential files excluded by default

**Fix:** Run with `RUST_LOG=debug` to see which files are discovered vs skipped.
```bash
RUST_LOG=debug graphify-rs build .
```

### LLM extraction is skipped
**Symptom:** Documents/papers/images present but no semantic edges in graph.

**Cause:** No API key configured — graphify-rs requires `ANTHROPIC_API_KEY` or `OPENAI_API_KEY` for document/image processing.

**Fix:** Set an LLM provider API key via environment variable:
```bash
export ANTHROPIC_API_KEY=sk-ant-...
graphify-rs build .
```

Or configure in `graphify.toml`:
```toml
[llm]
provider = "anthropic"
api_key = "sk-ant-..."
```

Without an API key, AST-only mode skips all `.md`, `.pdf`, and image files.

### Cache not working / files re-processed every build
**Symptom:** Every `build` reprocesses all files, even unchanged ones.

**Causes:**
1. Not using `--update` flag — without it, builds process everything from scratch
2. `.graphify_cache.json` deleted between runs
3. For markdown: YAML frontmatter changes don't invalidate cache (by design)

**Fix:** Use incremental mode:
```bash
graphify-rs build . --update
```

The `--update` flag enables content-hash comparison (SHA256) and mtime checking to skip unchanged files.

### Watch mode loops / infinite rebuilds
**Symptom:** `graphify-rs watch .` rebuilds continuously without stopping.

**Cause:** Output directory is inside the watched directory, triggering file system events on write.

**Fix:** Use a separate output directory:
```bash
graphify-rs watch . -o /tmp/graphify-output
```

Or ensure `graphify-out/` is in the default excluded directories list.

### Empty or single community
**Symptom:** All nodes assigned to community 0, no community structure.

**Causes:**
1. Graph too small (<5 nodes) — clustering needs meaningful connectivity
2. All nodes linearly connected (no branching structure)

**Fix:** Add more files to the corpus, or use `--mode deep` for richer LLM extraction:
```bash
export ANTHROPIC_API_KEY=sk-ant-...
graphify-rs build . --mode deep
```

### Neo4j export fails
**Symptom:** Error when using `export --format neo4j`.

**Causes:**
1. Missing feature flag — Neo4j live push requires `--features neo4j` build
2. Wrong bolt URL format

**Fix:**
```bash
# Build with Neo4j support
cargo build --release --features neo4j

# Use correct URL format (bolt://host:port)
graphify-rs export --format neo4j \
  --neo4j-uri bolt://localhost:7687 \
  --neo4j-user neo4j \
  --neo4j-password password
```

### High memory usage
**Symptom:** Process uses >200MB RAM.

**Causes:** Large corpus (10K+ files) with many parallel workers.

**Fix:**
1. Reduce worker threads: `graphify-rs build . --jobs 2`
2. Use `.graphifyignore` to exclude large directories (vendor, node_modules, etc.)
3. Use incremental mode: `--update`

```bash
graphify-rs build . --jobs 2 --update
```

### Slow builds
**Symptom:** Build takes minutes for a medium project.

**Causes:**
1. LLM extraction on many documents (API latency ~0.5–1s per file)
2. Too many files being processed
3. Network latency to LLM API

**Fix:**
1. Use incremental mode: `--update` (biggest speedup)
2. Reduce document count with `.graphifyignore`
3. Increase parallelism: `--jobs 8` (for code parsing)
4. For code-only analysis: don't set API key (skips LLM entirely)

```bash
# Code-only, fast
graphify-rs build . --jobs 8

# Incremental with LLM
export ANTHROPIC_API_KEY=sk-ant-...
graphify-rs build . --update --jobs 4
```

### HTML visualization is blank
**Symptom:** `graph.html` opens but shows empty canvas.

**Causes:**
1. Graph has 0 nodes (see "No nodes extracted" section)
2. Browser blocking local file JavaScript (due to CORS policy)
3. Large graph exceeds browser rendering limits

**Fix:** Serve via HTTP:
```bash
cd graphify-out
python3 -m http.server 8000
# Open http://localhost:8000/graph.html
```

### Query returns no results
**Symptom:** `graphify-rs query search "..."` returns empty.

**Causes:**
1. Graph not built yet — build first
2. Search terms don't match any node labels/metadata
3. Token budget too small for full traversal

**Fix:**
```bash
# Check graph exists
ls graphify-out/graph.json

# Increase budget and enable verbose output
graphify-rs query search "your query" --budget 5000

# Try DFS traversal for harder-to-reach nodes
graphify-rs query search "your query" --dfs
```

### graphify-rs command not found
**Symptom:** Shell can't find the binary after `cargo build`.

**Fix:**
```bash
# Option 1: Use full path
./target/release/graphify-rs build .

# Option 2: Install to cargo bin (~/.cargo/bin/)
cargo install --path .

# Option 3: Add to PATH
export PATH="$PWD/target/release:$PATH"
graphify-rs build .
```

### Failed to parse config
**Symptom:** Error: `Failed to parse config` or `invalid type` when starting build.

**Cause:** Malformed `graphify.toml` — TOML syntax error or wrong type.

**Fix:** Validate TOML syntax:
```bash
# Check syntax (using `toml-cli` if installed, or manually)
cat graphify.toml

# Common errors:
# ✗ [llm] api_key = 123  (number instead of string)
# ✓ [llm] api_key = "sk-ant-..."
```

## Error Messages Reference

| Error | Cause | Solution |
|-------|-------|----------|
| `scheme 'file' not allowed` | URL uses `file://` scheme | Use `http://` or `https://` only; local files must go through `add` command |
| `private/local/metadata host not allowed` | URL points to localhost/private IP | Use public URLs only; 10.x.x.x, 192.168.x.x, 127.0.0.1 blocked |
| `path escapes root` | Path traversal detected in relative path | Ensure paths stay within corpus root |
| `Failed to parse config` | Invalid `graphify.toml` syntax | Check TOML formatting, value types, and section names |
| `No graph found` | `graph.json` missing in graph-dir | Run `build` first, or specify correct `--graph-dir` |
| `Node not found: ...` | Node referenced but not in graph | Rebuild graph, or check node label spelling |
| `Invalid edge: ... -> ...` | Edge references non-existent nodes | Graph corruption or wrong graph file — rebuild |
| `Parse error: ...` | Tree-sitter or custom parser failed | Check file encoding (UTF-8), syntax, or report bug |

## Debug Mode

Enable detailed logging with `RUST_LOG` environment variable:

```bash
# Info level (default)
RUST_LOG=info graphify-rs build .

# Debug — shows file discovery, parsing, edge creation
RUST_LOG=debug graphify-rs build .

# Trace — maximum verbosity (very noisy)
RUST_LOG=trace graphify-rs build .
```

### What to look for:

- **Discovery:** `"Discovered N files"` — confirms file traversal works
- **Classification:** `"Classified as Code/Document"` — check file type detection
- **Parsing:** `"Parsed N entities from file"` — AST extraction status
- **Clustering:** `"Detected N communities (modularity: X)"` — community quality score
- **Skipped:** `"Skipping sensitive file"` or `"Matched ignore pattern"` — security/ignore filter in action
- **LLM:** `"Extracting semantic edges for ..."` — document processing progress

## Performance Tuning

### Expected Build Times

| Corpus Size | AST Only | AST + LLM | Notes |
|------------|----------|-----------|-------|
| 100 files | ~5s | ~30s | Small project |
| 1,000 files | ~45s | ~5min | Medium project |
| 5,000 files | ~3min | ~15min | Large project |
| 10,000+ files | ~8min | ~30min+ | Use `--update` for incremental |

### Optimization Checklist

1. **Use `--update` for incremental builds** (biggest speedup — typically 5–10x faster)
   ```bash
   graphify-rs build . --update
   ```

2. **Set `--jobs` to match CPU cores**
   ```bash
   graphify-rs build . --jobs 8  # If you have 8 cores
   ```

3. **Use `.graphifyignore` to exclude generated/vendor code**
   ```
   target/
   node_modules/
   dist/
   venv/
   __pycache__/
   ```

4. **For code-only analysis: skip LLM by not setting API key**
   ```bash
   # No ANTHROPIC_API_KEY set → documents/images skipped
   graphify-rs build .
   ```

5. **For large repos: start with a subdirectory, expand incrementally**
   ```bash
   # Build src/ first to validate setup
   graphify-rs build ./src -o ./output-test
   
   # Then the full repo
   graphify-rs build . -o ./output-full
   ```

## Frequently Asked Questions

**Q: Can I run graphify-rs without internet?**
A: Yes. Code files are always parsed locally via tree-sitter (no network). Documents/papers/images require an LLM API key to process — if you don't set one, they're skipped. Run in code-only mode to stay fully offline.

**Q: How do I exclude files from the graph?**
A: Create a `.graphifyignore` file in your project root. It uses gitignore-style glob patterns:
```
# .graphifyignore
tests/fixtures/*
*.tmp
node_modules/
```

**Q: Can I query without building?**
A: No. The `query` command requires an existing `graph.json` file. Run `build` first.

**Q: Why are my secrets in the graph?**
A: By default, graphify-rs skips sensitive files (`.env`, `.pem`, etc.). If secrets leak, it's because they're in code files as string literals. Use `.graphifyignore` to exclude those files.

**Q: What's the difference between `--update` and `--rebuild`?**
A: `--update` uses incremental mode (content hash + mtime checks, only re-parses changed files). Without a flag, it's a full rebuild from scratch.

---

**Still stuck?** Open an issue: https://github.com/yourusername/graphify-rs/issues
