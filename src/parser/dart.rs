//! Dart AST extractor — class, method, top-level function, import, extends.
//!
//! Node kinds used (tree-sitter-dart v0.1):
//!   class_declaration  — `class Foo extends Bar { ... }`
//!   superclass         — child of class_declaration, field "type" → type_identifier
//!   class_body         — body of class; contains class_member nodes
//!   class_member       — wrapper; children: method_signature | declaration + function_body
//!   method_signature   — wrapper inside class_member; child: function_signature
//!   function_signature — both top-level and method; field "name" → identifier
//!   import_or_export   — top-level import/export statement
//!   library_import     — child of import_or_export
//!   import_specification — child of library_import; field "uri" → uri node
//!   uri                — wraps a string_literal holding the import path

use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use std::collections::HashMap;
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Dart source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_classes(&mut result, root, source, file_id);
    extract_top_level_functions(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

    result
}

// ---------------------------------------------------------------------------
// Classes — class_declaration → methods inside class_body
// ---------------------------------------------------------------------------

fn extract_classes(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["class_declaration"]) {
        let Some(name) = get_name(node, source) else {
            continue;
        };
        let class_id = symbol_id(file_id, name);
        let line = node.start_position().row + 1;
        result.nodes.push(make_symbol_node(&class_id, name, file_id, line));
        result.edges.push((
            file_id.to_string(),
            class_id.clone(),
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));

        // Extends edge — superclass field → superclass node → type field → type_identifier
        extract_extends(result, node, source, file_id, &class_id);

        // Methods — walk class_body → class_member → method_signature/declaration
        extract_class_methods(result, node, source, file_id, name, &class_id);
    }
}

/// Emit an Extends edge when the class has a `superclass` field.
fn extract_extends(
    result: &mut ParseResult,
    class_node: TsNode,
    source: &[u8],
    file_id: &str,
    class_id: &str,
) {
    let Some(superclass_node) = class_node.child_by_field_name("superclass") else {
        return;
    };
    // superclass node has a "type" field pointing to the type_identifier
    let Some(type_node) = superclass_node.child_by_field_name("type") else {
        return;
    };
    let base_name = node_text(type_node, source);
    if base_name.is_empty() {
        return;
    }
    let base_id = symbol_id(file_id, base_name);
    // Placeholder node for the base class (de-duplicated by add_node downstream)
    result.nodes.push(Node {
        id: base_id.clone(),
        label: base_name.to_string(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: HashMap::new(),
    });
    result.edges.push((
        class_id.to_string(),
        base_id,
        make_extracted_edge(EdgeKind::Extends, file_id),
    ));
}

/// Collect all method `function_signature` nodes inside a class body.
///
/// Tree shape:
///   class_declaration
///     class_body
///       class_member          (one per member)
///         method_signature    (for regular methods)
///           function_signature
///         declaration         (also may wrap function_signature for static methods)
///           function_signature
fn extract_class_methods(
    result: &mut ParseResult,
    class_node: TsNode,
    source: &[u8],
    file_id: &str,
    class_name: &str,
    class_id: &str,
) {
    let Some(body_node) = class_node.child_by_field_name("body") else {
        return;
    };
    // Collect function_signature nodes that are direct children of method_signature
    // or declaration nodes inside class_body — avoids picking up nested lambdas.
    for member in collect_nodes_of_kind(body_node, &["method_signature", "declaration"]) {
        for sig in collect_nodes_of_kind(member, &["function_signature"]) {
            let Some(method_name) = get_name(sig, source) else {
                continue;
            };
            let label = format!("{class_name}_{method_name}");
            let method_id = symbol_id(file_id, &label);
            let method_line = sig.start_position().row + 1;
            result.nodes.push(make_symbol_node(&method_id, method_name, file_id, method_line));
            result.edges.push((
                class_id.to_string(),
                method_id,
                make_extracted_edge(EdgeKind::Contains, file_id),
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// Top-level functions — function_signature directly under source_file
// ---------------------------------------------------------------------------

/// Extract top-level function declarations.
///
/// In the Dart grammar a top-level function is represented in source_file as:
///   function_signature  function_body
/// Both are siblings directly under source_file (not wrapped in class_declaration).
fn extract_top_level_functions(
    result: &mut ParseResult,
    root: TsNode,
    source: &[u8],
    file_id: &str,
) {
    for sig in collect_nodes_of_kind(root, &["function_signature"]) {
        // Skip if this signature is inside a class_declaration — those are methods.
        if is_inside_class(sig) {
            continue;
        }
        let Some(name) = get_name(sig, source) else {
            continue;
        };
        let id = symbol_id(file_id, name);
        let line = sig.start_position().row + 1;
        result.nodes.push(make_symbol_node(&id, name, file_id, line));
        result.edges.push((
            file_id.to_string(),
            id,
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));
    }
}

/// Return true when `node` has a `class_declaration` ancestor.
fn is_inside_class(node: TsNode) -> bool {
    let mut current = node.parent();
    while let Some(parent) = current {
        if parent.kind() == "class_declaration" {
            return true;
        }
        current = parent.parent();
    }
    false
}

// ---------------------------------------------------------------------------
// Imports — import_or_export → library_import → import_specification → uri
// ---------------------------------------------------------------------------

fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["import_or_export"]) {
        // import_or_export wraps either library_import or library_export
        for lib_import in collect_nodes_of_kind(node, &["library_import"]) {
            for spec in collect_nodes_of_kind(lib_import, &["import_specification"]) {
                if let Some(uri_node) = spec.child_by_field_name("uri") {
                    // uri → string_literal (the raw text includes quotes)
                    let raw = node_text(uri_node, source)
                        .trim_matches(|c: char| c == '\'' || c == '"' || c.is_whitespace());
                    if raw.is_empty() {
                        continue;
                    }
                    // Normalise to a snake_case ID: "package:flutter/material.dart" → "package_flutter_material_dart"
                    let target_id = raw
                        .replace([':', '/', '.', '-'], "_")
                        .replace("__", "_")
                        .to_lowercase();
                    result.edges.push((
                        file_id.to_string(),
                        target_id,
                        make_extracted_edge(EdgeKind::Imports, file_id),
                    ));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::Parser;

    fn parse_dart(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_dart::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source.as_bytes(), None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_dart")
    }

    #[test]
    fn test_extract_class() {
        let src = "class Greeter { }";
        let result = parse_dart(src);
        assert!(
            result.nodes.iter().any(|n| n.label == "Greeter"),
            "expected class node 'Greeter', got: {:?}",
            result.nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_extract_function() {
        let src = "void main() { }";
        let result = parse_dart(src);
        assert!(
            result.nodes.iter().any(|n| n.label == "main"),
            "expected function node 'main', got: {:?}",
            result.nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_extract_method() {
        let src = "class Calc { int add(int a, int b) { return a + b; } }";
        let result = parse_dart(src);
        // Class node must be present
        assert!(result.nodes.iter().any(|n| n.label == "Calc"));
        // Method node must be present
        assert!(
            result.nodes.iter().any(|n| n.label == "add"),
            "expected method node 'add', got: {:?}",
            result.nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        );
        // Method is contained by the class, not the file
        let class_id = symbol_id("test_dart", "Calc");
        let method_id = symbol_id("test_dart", "Calc_add");
        assert!(
            result
                .edges
                .iter()
                .any(|(from, to, e)| from == &class_id && to == &method_id && e.kind == EdgeKind::Contains),
            "expected Contains edge from class to method"
        );
    }

    #[test]
    fn test_extract_import() {
        let src = "import 'package:flutter/material.dart';\nvoid main() {}";
        let result = parse_dart(src);
        assert!(
            result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports),
            "expected at least one Imports edge"
        );
    }

    #[test]
    fn test_extract_extends() {
        let src = "class Child extends Parent { }";
        let result = parse_dart(src);
        let child_id = symbol_id("test_dart", "Child");
        let parent_id = symbol_id("test_dart", "Parent");
        assert!(
            result
                .edges
                .iter()
                .any(|(from, to, e)| from == &child_id && to == &parent_id && e.kind == EdgeKind::Extends),
            "expected Extends edge from Child to Parent"
        );
    }
}
