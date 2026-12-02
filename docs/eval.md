# `graphify-rs eval` — edge precision and recall

`eval` measures whether graphify-rs call and import edges are correct, by
comparing `graph.json` with a reference. `bench` measures token savings; `eval`
measures accuracy, so a change to edge resolution can be judged by numbers.

## Usage

```
graphify-rs eval [--graph-dir ./graphify-out | --graph path/graph.json]
                 (--scip index.scip | --expected expected.json)
                 [--sample N] [--seed 7] [--json report.json]
                 [--baseline baseline.json] [--max-drop 0.02]
```

| Flag | Meaning |
|---|---|
| `--graph-dir` / `--graph` | Where to load the graph from (`<dir>/graph.json` or an explicit file). |
| `--scip` | SCIP index used as ground truth (large repos). |
| `--expected` | Hand-written expected edges (CI fixtures, no indexers needed). |
| `--sample N --seed S` | SCIP only (rejected with `--expected`): deterministically sample N ≥ 1 callable definitions and evaluate only call edges whose caller is in the sample. The sample size and seed become part of the report's `reference`. |
| `--json` | Write the report as JSON. |
| `--baseline`, `--max-drop` | Compare precision and recall per edge kind with a saved `--json` report. Exits non-zero if any value drops by more than `--max-drop` (a number from 0 to 1, default 0.02), an edge kind disappears, or the baseline was made against a different reference (`expected`, `scip`, or `scip` with another sample). |

`--json` and `--baseline` may name the same file to gate and refresh in one run: the baseline is read and checked first, and the report is written only when the gate passes, so a failed run leaves the old baseline in place.

## Report

- Per edge kind: `calls`, `imports_from`, and `extends` (when the reference has it) with precision, recall, F1, TP/FP/FN.
- Calls broken down by confidence (`EXTRACTED` / `INFERRED`, precision only, because reference edges carry no confidence), `scope:same_file` / `scope:cross_file`, and `lang:<extension>` of the caller file.
- The 20 most common false-positive and false-negative callee names.
- SCIP mode: node coverage (share of graph symbols mapped to a SCIP definition, and the reverse).

An empty denominator counts as 1.0 (for example precision when the graph predicts no edges in scope), so always read precision together with recall.

## Expected-edges JSON

```json
{
  "calls":   [ { "from": "src/a.py::main", "to": "src/b.py::helper" },
               { "from": "src/a.py::Service.run", "to": "src/a.py::Service.step" } ],
  "imports": [ { "from": "src/a.py", "to": "src/b.py" } ],
  "extends": [ { "from": "src/a.py::Child", "to": "src/b.py::Base" } ]
}
```

- Paths are relative to the build root, with `/` separators.
- A symbol is `file::name`, or `file::Parent.name` when the graph has a `contains` edge from a non-file node (class, struct) to it.
- `imports` are file to file; they are compared with `imports_from` edges.
- `extends` is optional; it is compared with `extends` and `implements` edges. It is only evaluated when the key is present (an empty list means "no such edges expected").
- Unknown keys (a typo such as `"call"` or `"import"`) are an error, and so is a file with no edges at all.
- Only files that appear in the expected file are evaluated: a graph edge counts as a false positive only when both of its files are listed. List every file whose edges you want checked.

Example: `tests/fixtures/eval_project/expected_edges.json`; CI test: `tests/e2e_eval.rs`.

## SCIP indexes

Generate the index at the pinned commit, with the index root equal to the root you pass to `graphify-rs build` (paths must match `source_file`):

```bash
# Go
scip-go                                # writes index.scip
# TypeScript / JavaScript
npx @sourcegraph/scip-typescript index --yarn-workspaces   # or --pnpm-workspaces
# Python
npx @sourcegraph/scip-python index . --project-name erpnext

graphify-rs build . -o graphify-out
graphify-rs eval --graph-dir graphify-out --scip index.scip --sample 500 --seed 7 --json report.json
```

graphify-rs decodes the index itself (minimal protobuf reader, no extra dependency).

### Benchmark set

| Repo | Commit | Language | SCIP indexer |
|---|---|---|---|
| kubernetes/kubernetes | `3596eb69` | Go | scip-go |
| microsoft/vscode | `71455ead` | TypeScript | scip-typescript |
| frappe/erpnext | `0ec76c8` | Python | scip-python |

### Results

Not yet recorded. Run the commands above on each pinned commit and paste the tables here.

### How ground truth is derived

- Definitions: occurrences with the Definition role whose symbol is callable (last descriptor ends in `).`) or a type (`#`). `local` symbols are ignored.
- Calls: each non-definition occurrence of a callable defined in the index is attributed to the enclosing callable definition of the same document (innermost `enclosing_range` containing it; otherwise the closest preceding callable definition). Self-edges are skipped.
- Imports: file A to file B when A has an occurrence with the Import role of any global symbol (function, type, constant, variable, field) defined in B. A document with no Import-role occurrences falls back to every reference to a symbol defined in another file.
- Mapping to graph nodes: by (file, bare name) within 3 lines of the SCIP definition line, preferring a node with the same parent type (`Thing.Run` for `pkg/Thing#Run().`), then the closest line; otherwise a node on the same line whose name matches ignoring case. Unmapped definitions keep a `file::name` key, so edges touching them are false negatives; coverage tells you how much this affects the numbers.

### Known approximations

- References are not calls: a SCIP reference to a function value (callback, assignment) counts as a call edge, which can lower measured precision of a correct graph and raise recall demands.
- The enclosing-function heuristic can misattribute references at module level, in nested closures, or when the indexer provides no `enclosing_range`.
- Go: a file with no import statements falls back to counting same-package references as imports, although Go has no file-level import of the same package. Go package imports point at a package, not a file, so expect low import precision/recall for Go.
- Type references (class use, inheritance) are not calls and are not part of the calls reference. SCIP mode currently has no `extends` reference.
- Graph nodes that cannot be mapped (renamed by label merging, anonymous functions) show up as both false positives and false negatives.
