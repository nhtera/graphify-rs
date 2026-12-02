//! Post-processing: call graph resolution, rationale comment extraction,
//! and cross-file import resolution.
//!
//! Call graph needs the full symbol table (all files parsed), so it runs
//! as a 2nd pass in build.rs after per-file AST extraction.

use crate::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind, file_node_id};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use tree_sitter::{Language, Parser};

use super::extractor::{collect_nodes_of_kind, node_text, symbol_id};
use super::module_resolution::{JsModuleResolver, JsResolution};
use super::typescript::JS_MODULE_PREFIX;

// ---------------------------------------------------------------------------
// Call expression AST node kinds per language
// ---------------------------------------------------------------------------

/// Return the tree-sitter node kinds that represent call expressions,
/// and the child field name that holds the callee identifier.
/// Per-language handling for Swift, Kotlin, Scala, C#, PHP, C++ specifics.
fn call_info(ext: &str) -> Option<(&'static [&'static str], &'static str)> {
    match ext {
        "py" => Some((&["call"], "function")),
        "ts" | "tsx" | "js" | "jsx" => Some((&["call_expression"], "function")),
        "rs" => Some((&["call_expression"], "function")),
        "go" => Some((&["call_expression"], "function")),
        "java" => Some((&["method_invocation"], "name")),
        "c" | "h" => Some((&["call_expression"], "function")),
        // C++: call_expression + qualified identifiers
        "cpp" | "cc" | "cxx" | "hpp" => Some((&["call_expression"], "function")),
        "rb" => Some((&["call", "method_call"], "method")),
        // C#: invocation_expression covers both free and member calls
        "cs" => Some((&["invocation_expression"], "function")),
        // PHP: function_call + member_call + scoped_call
        "php" => Some((
            &["function_call_expression", "member_call_expression", "scoped_call_expression"],
            "function",
        )),
        // Scala: call_expression covers method chains
        "scala" => Some((&["call_expression"], "function")),
        // Swift: call_expression with callee via "function" field
        "swift" => Some((&["call_expression"], "function")),
        // Kotlin: call_expression + navigation_expression for method calls
        "kt" | "kts" => Some((&["call_expression", "navigation_expression"], "function")),
        _ => None,
    }
}

/// Get tree-sitter Language for an extension.
fn language_for_ext(ext: &str) -> Option<Language> {
    match ext {
        "py" => Some(tree_sitter_python::LANGUAGE.into()),
        "rs" => Some(tree_sitter_rust::LANGUAGE.into()),
        "ts" | "js" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "tsx" | "jsx" => Some(tree_sitter_typescript::LANGUAGE_TSX.into()),
        "go" => Some(tree_sitter_go::LANGUAGE.into()),
        "java" => Some(tree_sitter_java::LANGUAGE.into()),
        "c" | "h" => Some(tree_sitter_c::LANGUAGE.into()),
        "cpp" | "cc" | "cxx" | "hpp" => Some(tree_sitter_cpp::LANGUAGE.into()),
        "rb" => Some(tree_sitter_ruby::LANGUAGE.into()),
        "cs" => Some(tree_sitter_c_sharp::LANGUAGE.into()),
        "scala" => Some(tree_sitter_scala::LANGUAGE.into()),
        "php" => Some(tree_sitter_php::LANGUAGE_PHP.into()),
        "swift" => Some(tree_sitter_swift::LANGUAGE.into()),
        "kt" | "kts" => Some(tree_sitter_kotlin_ng::LANGUAGE.into()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// resolve_calls — 2nd-pass call graph extraction
// ---------------------------------------------------------------------------

/// Build call graph edges by re-parsing source files and resolving call
/// expressions against the symbol table already in the graph.
///
/// Returns the number of `Calls` edges added.
pub fn resolve_calls(graph: &mut KnowledgeGraph, root: &Path) -> usize {
    // 1. Build symbol tables per language family:
    //    family -> lowercase label -> Vec<(node_id, source_file)>.
    //    A call can only target a symbol in a compatible language (a Python
    //    call never resolves to a Go function of the same name). Multiple
    //    symbols can share the same name (e.g., parse() in different files).
    let mut symbol_tables: HashMap<String, SymbolTable> = HashMap::new();
    for node in graph.inner().node_weights() {
        if node.kind != NodeKind::Code {
            continue;
        }
        let Some(ext) = node
            .source_file
            .as_deref()
            .and_then(|f| Path::new(f).extension())
            .and_then(|e| e.to_str())
        else {
            continue;
        };
        symbol_tables
            .entry(language_family(ext).to_string())
            .or_default()
            .entry(node.label.to_lowercase())
            .or_default()
            .push((node.id.clone(), node.source_file.clone()));
    }

    if symbol_tables.is_empty() {
        return 0;
    }

    // 2. Collect source files to re-parse (unique source_file values)
    let source_files: Vec<(String, String)> = graph
        .inner()
        .node_weights()
        .filter(|n| n.kind == NodeKind::Code)
        .filter_map(|n| {
            let sf = n.source_file.as_deref()?;
            Some((n.id.clone(), sf.to_string()))
        })
        .collect();

    // Deduplicate by source_file
    let mut unique_files: HashMap<String, Vec<String>> = HashMap::new();
    for (node_id, sf) in &source_files {
        unique_files
            .entry(sf.clone())
            .or_default()
            .push(node_id.clone());
    }

    let mut seen_pairs: HashSet<(String, String)> = HashSet::new();
    let mut edges_added = 0usize;
    let mut new_edges: Vec<(String, String, Edge)> = Vec::new();

    for (source_file, node_ids) in &unique_files {
        let file_path = root.join(source_file);
        let ext = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");

        let Some((call_kinds, callee_field)) = call_info(ext) else {
            continue;
        };
        let Some(lang) = language_for_ext(ext) else {
            continue;
        };
        let Some(symbol_table) = symbol_tables.get(language_family(ext)) else {
            continue;
        };

        let content = match std::fs::read(&file_path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let mut parser = Parser::new();
        if parser.set_language(&lang).is_err() {
            continue;
        }
        let Some(tree) = parser.parse(&content, None) else {
            continue;
        };

        let call_nodes = collect_nodes_of_kind(tree.root_node(), call_kinds);

        for call_node in call_nodes {
            // Extract callee name from the call expression
            let callee_name = if let Some(callee) = call_node.child_by_field_name(callee_field) {
                extract_leaf_identifier(callee, &content)
            } else if let Some(first_child) = call_node.named_child(0) {
                // Fallback: first named child (e.g., C# invocation_expression)
                extract_leaf_identifier(first_child, &content)
            } else {
                continue;
            };

            let callee_lower = callee_name.to_lowercase();
            let Some(candidates) = symbol_table.get(&callee_lower) else {
                continue;
            };

            // Resolve ambiguity: prefer same-file symbol, skip if still ambiguous.
            let target_id = resolve_symbol(candidates, source_file);
            let Some(target_id) = target_id else {
                continue;
            };

            // Find which symbol this call is inside (the caller)
            let call_line = call_node.start_position().row;
            let caller_id = find_enclosing_symbol(call_line, node_ids, graph);
            let Some(caller_id) = caller_id else {
                continue;
            };

            // Skip self-calls
            if caller_id == target_id {
                continue;
            }

            let pair = (caller_id.clone(), target_id.clone());
            if seen_pairs.contains(&pair) {
                continue;
            }
            seen_pairs.insert(pair);

            // Determine if call is within same file (EXTRACTED) or cross-file (INFERRED)
            let target_file = candidates
                .iter()
                .find(|(id, _)| *id == target_id)
                .and_then(|(_, sf)| sf.as_deref());
            let same_file = target_file == Some(source_file);
            let (confidence, score) = if same_file {
                (Confidence::Extracted, 1.0)
            } else {
                (Confidence::Inferred, 0.8)
            };

            new_edges.push((
                caller_id,
                target_id,
                Edge {
                    kind: EdgeKind::Calls,
                    confidence,
                    confidence_score: score,
                    weight: score,
                    source_file: Some(source_file.clone()),
                    source_location: Some(format!("L{}", call_line + 1)),
                },
            ));
        }
    }

    // Add collected edges to the graph
    for (from, to, edge) in new_edges {
        if graph.add_edge(&from, &to, edge).is_some() {
            edges_added += 1;
        }
    }

    edges_added
}

/// Lowercase symbol label -> candidates as (node id, source file).
type SymbolTable = HashMap<String, Vec<(String, Option<String>)>>;

/// Group extensions whose code can call each other directly.
fn language_family(ext: &str) -> &str {
    match ext {
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "cts" => "js",
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "m" | "mm" => "c",
        "java" | "kt" | "kts" | "scala" => "jvm",
        "ex" | "exs" => "elixir",
        other => other,
    }
}

/// Resolve a symbol name to a single target node ID.
/// If multiple candidates share the same name, prefer the one in the same source file.
/// If still ambiguous (multiple candidates, none in same file), skip.
fn resolve_symbol(candidates: &[(String, Option<String>)], caller_file: &str) -> Option<String> {
    if candidates.len() == 1 {
        return Some(candidates[0].0.clone());
    }

    // Prefer same-file match.
    let same_file: Vec<&(String, Option<String>)> = candidates
        .iter()
        .filter(|(_, sf)| sf.as_deref() == Some(caller_file))
        .collect();

    if same_file.len() == 1 {
        return Some(same_file[0].0.clone());
    }

    // Ambiguous: multiple candidates, no unique same-file match → skip.
    None
}

/// Extract the leaf identifier from a potentially chained expression.
/// E.g., `self.foo()` → "foo", `module.Class.method()` → "method",
/// `Namespace::func()` → "func" (C++ qualified), `$obj->method()` → "method" (PHP).
fn extract_leaf_identifier<'a>(node: tree_sitter::Node<'a>, source: &'a [u8]) -> &'a str {
    // Walk down to rightmost named child if this is an attribute/member access
    let mut current = node;
    loop {
        // C#/Kotlin/Swift: member_access_expression → "name" field
        // PHP: member_call_expression → "name" field
        // C++: qualified_identifier → last child (identifier)
        // Python: attribute → "field"

        if let Some(child) = current.child_by_field_name("field") {
            return node_text(child, source);
        }
        if let Some(child) = current.child_by_field_name("name") {
            return node_text(child, source);
        }
        // For member_expression / property access (JS/TS)
        if let Some(child) = current.child_by_field_name("property") {
            return node_text(child, source);
        }
        // PHP scoped_call_expression: try "scope" then fall through
        // C++ qualified_identifier: try "name" already handled above
        // Kotlin navigation_expression: try last named child

        // Check if this is already a leaf identifier
        if current.named_child_count() == 0 {
            return node_text(current, source);
        }
        // Walk to last named child
        if let Some(last) = current.named_child(current.named_child_count().saturating_sub(1) as u32) {
            if last.id() == current.id() {
                break;
            }
            current = last;
        } else {
            break;
        }
    }
    node_text(current, source)
}

/// Find which Code node (by line number) encloses a given source line.
fn find_enclosing_symbol(
    line: usize,
    candidate_ids: &[String],
    graph: &KnowledgeGraph,
) -> Option<String> {
    let mut best: Option<(usize, String)> = None;

    for id in candidate_ids {
        if let Some(node) = graph.get_node(id) {
            if let Some(loc) = &node.source_location {
                if let Some(node_line) = loc.strip_prefix('L').and_then(|s| s.parse::<usize>().ok())
                {
                    // Closest preceding definition line
                    if node_line <= line + 1 {
                        let dist = line + 1 - node_line;
                        if best.as_ref().is_none_or(|(d, _)| dist < *d) {
                            best = Some((dist, id.clone()));
                        }
                    }
                }
            }
        }
    }

    best.map(|(_, id)| id)
}

// ---------------------------------------------------------------------------
// resolve_cross_file_imports — generic cross-file import resolution
// ---------------------------------------------------------------------------

/// Known code file extensions and how to derive a module stem from the filename.
/// Returns the extension to strip (e.g., ".py", ".kt") or None if unsupported.
fn module_stem_ext(source_file: &str) -> Option<&'static str> {
    let exts = &[
        ".py", ".rs", ".ts", ".tsx", ".js", ".jsx", ".go", ".java",
        ".c", ".h", ".cpp", ".cc", ".cxx", ".hpp", ".rb", ".cs", ".scala", ".php", ".swift",
        ".lua", ".zig", ".ps1", ".ex", ".exs", ".m", ".mm", ".kt", ".kts",
    ];
    exts.iter().find(|&&ext| source_file.ends_with(ext)).copied()
}

/// Unresolved import edge from AST parsing (target module didn't match any node).
pub struct UnresolvedImport {
    pub from_id: String,
    pub target_module: String,
    pub edge: Edge,
}

/// Add one file's parse result to the graph, as both `build` and `watch` do.
///
/// `source_file` values equal to `file_id` are rewritten to the real relative
/// path. Import and uses edges whose target is not a node yet (module names,
/// raw `jsmod:` specifiers) are collected in `unresolved` for
/// [`resolve_cross_file_imports`]. Returns (nodes added, edges added).
pub fn add_parse_result(
    graph: &mut KnowledgeGraph,
    result: super::ParseResult,
    file_id: &str,
    rel_path: &str,
    unresolved: &mut Vec<UnresolvedImport>,
) -> (usize, usize) {
    let (mut nodes, mut edges) = (0, 0);
    for mut node in result.nodes {
        if node.source_file.as_deref() == Some(file_id) {
            node.source_file = Some(rel_path.to_string());
        }
        graph.add_node(node);
        nodes += 1;
    }
    for (from, to, mut edge) in result.edges {
        if edge.source_file.as_deref() == Some(file_id) {
            edge.source_file = Some(rel_path.to_string());
        }
        if matches!(edge.kind, EdgeKind::Imports | EdgeKind::ImportsFrom | EdgeKind::Uses)
            && graph.get_node(&to).is_none()
        {
            unresolved.push(UnresolvedImport { from_id: from, target_module: to, edge });
        } else if graph.add_edge(&from, &to, edge).is_some() {
            edges += 1;
        }
    }
    (nodes, edges)
}

/// Resolve cross-file imports for ALL languages by matching `Imports` and
/// `ImportsFrom` edge targets to known module stems or exported symbols.
///
/// Accepts both edges already in the graph AND unresolved import edges
/// collected during AST parsing (where the target didn't exist as a node).
///
/// **Pass 1**: Build module_stem → file_node_id map (e.g., "models" → "models_py")
/// and file_node_id → {symbol_label → symbol_node_id} map.
///
/// **Pass 2**: For each import edge whose target contains a module stem,
/// create `Uses` edges (symbol-level) or `DependsOn` edges (file-level)
/// with `Confidence::Inferred`.
///
/// Returns number of edges added.
pub fn resolve_cross_file_imports(
    graph: &mut KnowledgeGraph,
    root: &Path,
    unresolved_imports: &[UnresolvedImport],
) -> usize {
    // JS/TS specifiers ("jsmod:<spec>") go through real module resolution;
    // everything else uses the stem matching below.
    let (js_imports, other_imports): (Vec<&UnresolvedImport>, Vec<&UnresolvedImport>) =
        unresolved_imports
            .iter()
            .partition(|imp| imp.target_module.starts_with(JS_MODULE_PREFIX));
    let mut edges_added = resolve_js_imports(graph, root, &js_imports);

    // Pass 1a: Build module_stem → file_node_id for file-level nodes only.
    // File nodes have label == relative path (e.g., "api.py") and were created
    // in build.rs Step 3 with upsert_node().
    let mut module_map: HashMap<String, String> = HashMap::new();
    // Bare filename stems ("utils" for src/utils.py) are a weaker signal than a
    // full path match, so they live in their own map and yield INFERRED edges.
    let mut bare_map: HashMap<String, String> = HashMap::new();
    // Track bare stems that collide (e.g., src/utils.py vs lib/utils.py both → "utils").
    // On collision, remove the bare stem entry to force full-path matching.
    let mut bare_stem_collisions: HashSet<String> = HashSet::new();
    for node in graph.inner().node_weights() {
        if let Some(sf) = &node.source_file {
            if let Some(ext) = module_stem_ext(sf) {
                // Only map file-level nodes (id matches the file_id pattern).
                // File nodes have id like "api_py", symbols have "api_py_handle_delete".
                let file_id_pattern = file_node_id(sf);
                if node.id == file_id_pattern {
                    // "storage.py" → stem "storage" → file node "storage_py"
                    let stem = sf
                        .trim_end_matches(ext)
                        .replace(['/', '\\'], "_")
                        .to_lowercase();
                    // Also insert bare filename stem (without path) for simple imports
                    let bare_stem = std::path::Path::new(sf)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    module_map.insert(stem.clone(), node.id.clone());
                    if bare_stem != stem {
                        if bare_map.remove(&bare_stem).is_some() {
                            // Collision: two files with same bare name (e.g., src/utils.py + lib/utils.py).
                            // Drop the ambiguous bare stem — force full-path matching.
                            bare_stem_collisions.insert(bare_stem);
                        } else if !bare_stem_collisions.contains(&bare_stem) {
                            bare_map.insert(bare_stem, node.id.clone());
                        }
                    }
                }
            }
        }
    }

    // Pass 1b: Build source_file → {lowercase_label → symbol_node_id}.
    // Also index by file_node_id for symbol-level import resolution.
    let mut symbol_map: HashMap<String, HashMap<String, String>> = HashMap::new();
    for node in graph.inner().node_weights() {
        if node.kind == NodeKind::Code {
            if let Some(sf) = &node.source_file {
                let entry = (node.label.to_lowercase(), node.id.clone());
                symbol_map
                    .entry(sf.clone())
                    .or_default()
                    .insert(entry.0.clone(), entry.1.clone());
                // Also key by file_node_id (e.g., "validator_py") for import resolution
                let file_id_key = file_node_id(sf);
                symbol_map
                    .entry(file_id_key)
                    .or_default()
                    .insert(entry.0, entry.1);
            }
        }
    }

    // Pass 2: Resolve import edges — both from graph AND unresolved imports.
    // Collect existing import/uses edges from graph.
    let edges_snapshot: Vec<(String, String, EdgeKind)> = graph
        .edges()
        .iter()
        .filter(|(_, _, e)| {
            e.kind == EdgeKind::Imports
                || e.kind == EdgeKind::ImportsFrom
                || e.kind == EdgeKind::Uses
        })
        .map(|(src, tgt, e)| (src.to_string(), tgt.to_string(), e.kind.clone()))
        .collect();

    // Also include unresolved imports from AST parsing (targets didn't exist as nodes).
    let mut all_imports: Vec<(String, String, EdgeKind)> = edges_snapshot;
    for imp in other_imports {
        all_imports.push((
            imp.from_id.clone(),
            imp.target_module.clone(),
            imp.edge.kind.clone(),
        ));
    }

    let mut new_edges: Vec<(String, String, Edge)> = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

    for (src_id, target_id, edge_kind) in &all_imports {
        // Uses edges go through symbol-level resolution only (not file-level).
        if *edge_kind == EdgeKind::Uses {
            // Symbol-level: target is "module_symbolname", resolve to actual symbol node.
            // Unique bare filename stems count too ("utils_helper" for src/utils.py).
            for (stem, file_id) in module_map.iter().chain(bare_map.iter()) {
                let prefix = format!("{stem}_");
                if let Some(symbol_part) = target_id.strip_prefix(&prefix) {
                    if let Some(symbols) = symbol_map.get(file_id.as_str()) {
                        if let Some(symbol_node_id) = symbols.get(symbol_part) {
                            let pair = (src_id.clone(), symbol_node_id.clone());
                            if !seen.contains(&pair) {
                                seen.insert(pair);
                                new_edges.push((
                                    src_id.clone(),
                                    symbol_node_id.clone(),
                                    Edge {
                                        kind: EdgeKind::Uses,
                                        confidence: Confidence::Inferred,
                                        confidence_score: 0.5,
                                        weight: 0.5,
                                        source_file: None,
                                        source_location: None,
                                    },
                                ));
                            }
                        }
                    }
                }
            }
            continue;
        }

        // Import edges: resolve module name to file node.
        // The target_id from import extraction is a lowercased module name like
        // "storage", "collections_ordereddict", or "os". Match against module stems.

        // Full-path module match → EXTRACTED; unique bare filename stem → INFERRED.
        let resolved = module_map
            .get(target_id)
            .map(|id| (id, Confidence::Extracted, 1.0))
            .or_else(|| bare_map.get(target_id).map(|id| (id, Confidence::Inferred, 0.6)));
        if let Some((target_file_id, confidence, score)) = resolved
            && src_id != target_file_id
        {
            let pair = (src_id.clone(), target_file_id.clone());
            if seen.insert(pair) {
                new_edges.push((
                    src_id.clone(),
                    target_file_id.clone(),
                    Edge {
                        kind: EdgeKind::ImportsFrom,
                        confidence,
                        confidence_score: score,
                        weight: score,
                        source_file: None,
                        source_location: None,
                    },
                ));
            }
        }
    }

    for (from, to, edge) in new_edges {
        if graph.add_edge(&from, &to, edge).is_some() {
            edges_added += 1;
        }
    }

    edges_added
}

/// Resolve JS/TS import specifiers to repo files and add `ImportsFrom`
/// file → file edges. Bare package names (`react`, `fs`) are external and
/// produce no edge. Returns the number of edges added.
fn resolve_js_imports(graph: &mut KnowledgeGraph, root: &Path, imports: &[&UnresolvedImport]) -> usize {
    if imports.is_empty() {
        return 0;
    }

    // Repo files = file nodes (id is the mangled relative path).
    let files: Vec<String> = graph
        .inner()
        .node_weights()
        .filter_map(|n| {
            let sf = n.source_file.as_deref()?;
            (n.label == sf && n.id == file_node_id(sf)).then(|| sf.replace('\\', "/"))
        })
        .collect();
    let resolver = JsModuleResolver::new(root, files);

    let (mut added, mut external, mut unresolved) = (0usize, 0usize, 0usize);
    for imp in imports {
        let spec = &imp.target_module[JS_MODULE_PREFIX.len()..];
        let Some(importer) = imp.edge.source_file.as_deref() else {
            continue;
        };
        match resolver.resolve(importer, spec) {
            JsResolution::File { path, confidence } => {
                let target = file_node_id(&path);
                if target == imp.from_id {
                    continue;
                }
                let score = if confidence == Confidence::Extracted { 1.0 } else { 0.9 };
                let edge = Edge {
                    kind: EdgeKind::ImportsFrom,
                    confidence,
                    confidence_score: score,
                    weight: score,
                    source_file: Some(importer.to_string()),
                    source_location: imp.edge.source_location.clone(),
                };
                if graph.add_edge(&imp.from_id, &target, edge).is_some() {
                    added += 1;
                }
            }
            JsResolution::External => external += 1,
            JsResolution::Unresolved => unresolved += 1,
        }
    }
    tracing::info!(
        "JS/TS imports: {added} file edges, {external} external package imports skipped, {unresolved} unresolved"
    );
    added
}

// ---------------------------------------------------------------------------
// extract_rationale_comments — scan source for NOTE/HACK/TODO/etc.
// ---------------------------------------------------------------------------

/// Rationale comment prefixes to detect.
const RATIONALE_PREFIXES: &[&str] = &[
    "// NOTE:", "// IMPORTANT:", "// HACK:", "// WHY:", "// RATIONALE:", "// TODO:", "// FIXME:",
    "# NOTE:", "# IMPORTANT:", "# HACK:", "# WHY:", "# RATIONALE:", "# TODO:", "# FIXME:",
    "-- NOTE:", "-- IMPORTANT:", "-- TODO:", "-- HACK:", "-- FIXME:",
];

/// Scan source code for rationale comments (NOTE, HACK, TODO, FIXME, WHY, RATIONALE).
/// Returns nodes and edges to add to the graph.
pub fn extract_rationale_comments(
    source: &[u8],
    file_id: &str,
    symbol_lines: &[(String, usize)], // (symbol_id, start_line) sorted by line
) -> super::ParseResult {
    let mut result = super::ParseResult::default();
    let text = String::from_utf8_lossy(source);

    for (line_num, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        let Some(prefix) = RATIONALE_PREFIXES
            .iter()
            .find(|p| trimmed.starts_with(**p))
        else {
            continue;
        };

        let comment_text = trimmed[prefix.len()..].trim();
        if comment_text.len() < 5 {
            continue; // skip trivially short comments
        }

        let rationale_id = symbol_id(file_id, &format!("rationale_L{}", line_num + 1));
        let label = format!(
            "{}: {}",
            prefix.trim_start_matches(['/', '#', '-', ' ']).trim_end_matches(':'),
            comment_text
        );

        result.nodes.push(Node {
            id: rationale_id.clone(),
            label,
            kind: NodeKind::Rationale,
            source_file: Some(file_id.to_string()),
            source_location: Some(format!("L{}", line_num + 1)),
            community: None,
            metadata: std::collections::HashMap::new(),
        });

        // Link to nearest preceding symbol
        if let Some(parent_id) = find_nearest_symbol(line_num + 1, symbol_lines) {
            result.edges.push((
                rationale_id,
                parent_id.to_string(),
                Edge {
                    kind: EdgeKind::RationaleFor,
                    confidence: Confidence::Extracted,
                    confidence_score: 1.0,
                    weight: 1.0,
                    source_file: Some(file_id.to_string()),
                    source_location: Some(format!("L{}", line_num + 1)),
                },
            ));
        }
    }

    result
}

/// Find the nearest symbol definition for a given line.
/// Prefers preceding symbols, but falls back to the nearest following symbol
/// (comments often appear right before their function).
fn find_nearest_symbol(line: usize, symbols: &[(String, usize)]) -> Option<&str> {
    let mut best: Option<(usize, &str)> = None;

    // First: try nearest preceding symbol
    for (id, sym_line) in symbols {
        if *sym_line <= line {
            let dist = line - sym_line;
            if best.as_ref().is_none_or(|(d, _)| dist < *d) {
                best = Some((dist, id.as_str()));
            }
        }
    }

    if best.is_some() {
        return best.map(|(_, id)| id);
    }

    // Fallback: nearest following symbol (for comments above a function)
    let mut nearest_after: Option<(usize, &str)> = None;
    for (id, sym_line) in symbols {
        if *sym_line > line {
            let dist = sym_line - line;
            if nearest_after.as_ref().is_none_or(|(d, _)| dist < *d) {
                nearest_after = Some((dist, id.as_str()));
            }
        }
    }

    nearest_after.map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_node(rel: &str) -> Node {
        Node {
            id: file_node_id(rel),
            label: rel.to_string(),
            kind: NodeKind::Code,
            source_file: Some(rel.to_string()),
            source_location: None,
            community: None,
            metadata: HashMap::new(),
        }
    }

    /// `from utils import helper` with `src/utils.py` resolves both the file
    /// import (bare stem, INFERRED) and the symbol-level `Uses` edge.
    #[test]
    fn test_bare_stem_import_resolves_uses_edge() {
        let mut graph = KnowledgeGraph::new();
        let mut registry = crate::parser::ParserRegistry::new();
        let mut unresolved = Vec::new();
        for (rel, src) in [
            ("src/utils.py", "def helper():\n    return 1\n"),
            ("main.py", "from utils import helper\n\nhelper()\n"),
        ] {
            graph.upsert_node(file_node(rel));
            let id = file_node_id(rel);
            let result = registry.parse("py", src.as_bytes(), &id).unwrap();
            add_parse_result(&mut graph, result, &id, rel, &mut unresolved);
        }
        resolve_cross_file_imports(&mut graph, Path::new("."), &unresolved);
        let edges = graph.edges();
        let find = |kind: EdgeKind, to: &str| {
            edges.iter().find(|(f, t, e)| *f == "main_py" && *t == to && e.kind == kind)
        };
        let imp = find(EdgeKind::ImportsFrom, "src_utils_py").expect("file import");
        assert_eq!(imp.2.confidence, Confidence::Inferred);
        let helper = graph
            .inner()
            .node_weights()
            .find(|n| n.label == "helper()" || n.label == "helper")
            .map(|n| n.id.clone())
            .expect("helper symbol");
        assert!(find(EdgeKind::Uses, &helper).is_some(), "Uses edge to helper was dropped");
    }

    #[test]
    fn test_rationale_extraction() {
        let source = b"// NOTE: Using unsafe for FFI boundary\nfn call_ffi() {}\n";
        let symbols = vec![("test_call_ffi".to_string(), 2)];
        let result = extract_rationale_comments(source, "test", &symbols);

        assert_eq!(result.nodes.len(), 1);
        assert_eq!(result.nodes[0].kind, NodeKind::Rationale);
        assert!(result.nodes[0].label.contains("NOTE"));
        assert!(result.nodes[0].label.contains("Using unsafe"));
        assert_eq!(result.edges.len(), 1);
        assert_eq!(result.edges[0].2.kind, EdgeKind::RationaleFor);
    }

    #[test]
    fn test_rationale_python_comments() {
        let source = b"# TODO: Refactor this into smaller functions\ndef big_func():\n    pass\n";
        let symbols = vec![("test_big_func".to_string(), 2)];
        let result = extract_rationale_comments(source, "test", &symbols);

        assert_eq!(result.nodes.len(), 1);
        assert!(result.nodes[0].label.contains("TODO"));
    }

    #[test]
    fn test_rationale_important_prefix() {
        let source = b"// IMPORTANT: This must run before the event loop starts\nfn init_system() {}\n";
        let symbols = vec![("test_init_system".to_string(), 2)];
        let result = extract_rationale_comments(source, "test", &symbols);

        assert_eq!(result.nodes.len(), 1);
        assert_eq!(result.nodes[0].kind, NodeKind::Rationale);
        assert!(result.nodes[0].label.contains("IMPORTANT"));
        assert!(result.nodes[0].label.contains("This must run before"));
        assert_eq!(result.edges.len(), 1);
        assert_eq!(result.edges[0].2.kind, EdgeKind::RationaleFor);
    }

    #[test]
    fn test_rationale_important_python_prefix() {
        let source = b"# IMPORTANT: Cache invalidation requires lock acquisition\ndef invalidate_cache():\n    pass\n";
        let symbols = vec![("test_invalidate_cache".to_string(), 2)];
        let result = extract_rationale_comments(source, "test", &symbols);

        assert_eq!(result.nodes.len(), 1);
        assert!(result.nodes[0].label.contains("IMPORTANT"));
    }

    #[test]
    fn test_rationale_important_sql_prefix() {
        let source = b"-- IMPORTANT: This migration is irreversible, backup first\nCREATE TABLE users;\n";
        let symbols = vec![("test_create_table".to_string(), 2)];
        let result = extract_rationale_comments(source, "test", &symbols);

        assert_eq!(result.nodes.len(), 1);
        assert!(result.nodes[0].label.contains("IMPORTANT"));
    }

    #[test]
    fn test_rationale_skips_short_comments() {
        let source = b"// NOTE: ok\n";
        let symbols = vec![];
        let result = extract_rationale_comments(source, "test", &symbols);
        // "ok" is only 2 chars, should be skipped (< 5)
        assert_eq!(result.nodes.len(), 0);
    }

    #[test]
    fn test_resolve_calls_empty_graph() {
        let mut graph = KnowledgeGraph::new();
        let tmp = std::env::temp_dir();
        let count = resolve_calls(&mut graph, &tmp);
        assert_eq!(count, 0);
    }
}
