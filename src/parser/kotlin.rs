//! Kotlin AST extractor — class, interface, object, fun, import.

use super::extractor::{collect_nodes_of_kind, get_name, has_ancestor_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Kotlin source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_classes_and_objects(&mut result, root, source, file_id);
    extract_functions(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

    result
}

/// Extract class, interface, and object declarations (+ nested methods).
fn extract_classes_and_objects(
    result: &mut ParseResult,
    root: TsNode,
    source: &[u8],
    file_id: &str,
) {
    for node in collect_nodes_of_kind(root, &[
        "class_declaration",
        "interface_declaration",
        "object_declaration",
    ]) {
        let Some(name) = get_name(node, source) else {
            continue;
        };
        let class_id = symbol_id(file_id, name);
        let line = node.start_position().row + 1;
        result
            .nodes
            .push(make_symbol_node(&class_id, name, file_id, line));
        result.edges.push((
            file_id.to_string(),
            class_id.clone(),
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));

        // Delegation/super types: extract from delegation_specifier children.
        // Kotlin grammar: class Foo : Bar(), Baz { ... }
        for spec in collect_nodes_of_kind(node, &["delegation_specifier"]) {
            // The first child of delegation_specifier is typically user_type or
            // constructor_invocation containing the base type name.
            let base_text = node_text(spec, source).trim().to_string();
            // Strip constructor args: "Bar()" → "Bar"
            let base_name = base_text.split('(').next().unwrap_or("").trim();
            if !base_name.is_empty() {
                let base_id = symbol_id(file_id, base_name);
                // Placeholder node for unknown base type (dedup'd by add_node)
                result.nodes.push(Node {
                    id: base_id.clone(),
                    label: base_name.to_string(),
                    kind: NodeKind::Code,
                    source_file: None,
                    source_location: None,
                    community: None,
                    metadata: std::collections::HashMap::new(),
                });
                result.edges.push((
                    class_id.clone(),
                    base_id,
                    make_extracted_edge(EdgeKind::Extends, file_id),
                ));
            }
        }

        // Methods inside the class/interface/object.
        for func in collect_nodes_of_kind(node, &["function_declaration"]) {
            let Some(fname) = get_name(func, source) else {
                continue;
            };
            let fid = symbol_id(file_id, &format!("{name}_{fname}"));
            let fline = func.start_position().row + 1;
            result
                .nodes
                .push(make_symbol_node(&fid, fname, file_id, fline));
            result.edges.push((
                class_id.clone(),
                fid,
                make_extracted_edge(EdgeKind::Contains, file_id),
            ));
        }
    }
}

/// Extract top-level function declarations (not nested in a class/object/interface).
fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["function_declaration"]) {
        if has_ancestor_of_kind(node, &[
            "class_declaration",
            "interface_declaration",
            "object_declaration",
        ]) {
            continue;
        }
        let Some(name) = get_name(node, source) else {
            continue;
        };
        let id = symbol_id(file_id, name);
        let line = node.start_position().row + 1;
        result
            .nodes
            .push(make_symbol_node(&id, name, file_id, line));
        result.edges.push((
            file_id.to_string(),
            id,
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));
    }
}

/// Extract import statements.
fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Kotlin grammar uses "import" node with "qualified_identifier" child.
    for node in collect_nodes_of_kind(root, &["import"]) {
        let text = node_text(node, source);
        let path = text.trim_start_matches("import ").trim();
        if !path.is_empty() {
            let target_id = path.replace('.', "_").to_lowercase();
            result.edges.push((
                file_id.to_string(),
                target_id,
                make_extracted_edge(EdgeKind::Imports, file_id),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::Parser;

    fn parse_kotlin(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_kotlin_ng::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_kotlin")
    }

    #[test]
    fn test_extract_class() {
        let result = parse_kotlin("class Foo { fun bar() {} }");
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
        assert!(result.nodes.iter().any(|n| n.label == "bar"));
    }

    #[test]
    fn test_extract_interface() {
        let result = parse_kotlin("interface Greetable { fun greet(): String }");
        assert!(result.nodes.iter().any(|n| n.label == "Greetable"));
        assert!(result.nodes.iter().any(|n| n.label == "greet"));
    }

    #[test]
    fn test_extract_object() {
        let result = parse_kotlin("object Singleton { fun instance() {} }");
        assert!(result.nodes.iter().any(|n| n.label == "Singleton"));
        assert!(result.nodes.iter().any(|n| n.label == "instance"));
    }

    #[test]
    fn test_extract_top_level_function() {
        let result = parse_kotlin("fun main() { println(\"hello\") }");
        assert!(result.nodes.iter().any(|n| n.label == "main"));
        // Should not be nested — only one node for the function
        let contains: Vec<_> = result
            .edges
            .iter()
            .filter(|(_, _, e)| e.kind == EdgeKind::Contains)
            .collect();
        assert_eq!(contains.len(), 1);
    }

    #[test]
    fn test_extract_import() {
        let result = parse_kotlin("import kotlin.collections.mutableListOf");
        assert!(result
            .edges
            .iter()
            .any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }

    #[test]
    fn test_extract_inheritance() {
        let result = parse_kotlin("open class Base\nclass Derived : Base()");
        let extends: Vec<_> = result
            .edges
            .iter()
            .filter(|(_, _, e)| e.kind == EdgeKind::Extends)
            .collect();
        assert!(!extends.is_empty(), "expected Extends edge for Derived : Base()");
    }
}
