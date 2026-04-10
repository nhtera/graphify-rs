# Reproducible Example

A small document pipeline — parser, validator, processor, storage, API — with architecture notes and research notes. Seven files, two languages, clear call relationships between modules.

Run graphify-rs on it and you get a knowledge graph showing how the modules connect, which functions call which, and how the architecture notes relate to the code.

## Input files

```
raw/
├── parser.py        — reads files, detects format, kicks off the pipeline
├── validator.py     — schema checks, calls processor for text normalization
├── processor.py     — keyword extraction, cross-reference detection
├── storage.py       — persists everything, maintains the index
├── api.py           — HTTP handlers that orchestrate the above four modules
├── architecture.md  — design decisions and module responsibilities
└── notes.md         — open questions and tradeoffs
```

## How to run

```bash
# From source
cargo install --path .

# Or build directly
cargo build --release
```

Then build the graph, generate a report, and export the interactive visualization:

```bash
graphify-rs build worked/example/raw -o worked/example/output
graphify-rs report -g worked/example/output
graphify-rs export -g worked/example/output -f html -o worked/example/output/graph.html
```

Python files are parsed locally via tree-sitter (AST pass). Markdown files go through LLM semantic extraction. Code never leaves your machine.

## What to expect

- `storage.py` as the highest-degree god node (everything reads and writes through it)
- `api.py` as a hub node connected to all four modules
- `parser.py` calling `validator.py` and `storage.py`
- `architecture.md` and `notes.md` linked to the code modules they discuss via LLM-inferred edges
- ~43 communities: core module clusters, function-docstring pairs, and semantic concept groups from the markdown docs

## Output files

```
output/
├── graph.json         — full knowledge graph (nodes, edges, hyperedges)
├── graph.html         — interactive visualization (open in browser)
├── GRAPH_REPORT.md    — human-readable analysis with god nodes, communities, gaps
├── manifest.json      — build metadata (file list, timestamps, hashes)
└── semantic_cache/    — cached LLM responses for incremental rebuilds
```

## After it runs

Query the graph from the CLI:

```bash
# Inspect a node and its connections
graphify-rs query explain storage -g worked/example/output

# Find shortest path between two nodes
graphify-rs query path parser_py storage_py -g worked/example/output

# Check graph health
graphify-rs lint -g worked/example/output
```

Or open `output/graph.html` in a browser to explore the graph interactively.
