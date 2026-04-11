//! Scala AST extractor — def, class, object, trait, import.

use super::extractor::{collect_nodes_of_kind, get_name, has_ancestor_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Scala source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_classes_and_objects(&mut result, root, source, file_id);
    extract_functions(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

    result
}

fn extract_classes_and_objects(
    result: &mut ParseResult,
    root: TsNode,
    source: &[u8],
    file_id: &str,
) {
    for node in collect_nodes_of_kind(root, &[
        "class_definition",
        "object_definition",
        "trait_definition",
    ]) {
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

        // Extends clause: class Foo extends Bar with Baz
        if let Some(extends) = node.child_by_field_name("extend") {
            let base_name = node_text(extends, source).trim().to_string();
            if !base_name.is_empty() {
                let base_id = symbol_id(file_id, &base_name);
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

        // Methods inside the class/object/trait.
        for func in collect_nodes_of_kind(node, &["function_definition"]) {
            let Some(fname) = get_name(func, source) else {
                continue;
            };
            let fid = symbol_id(file_id, &format!("{name}_{fname}"));
            let fline = func.start_position().row + 1;
            result.nodes.push(make_symbol_node(&fid, fname, file_id, fline));
            result.edges.push((
                class_id.clone(),
                fid,
                make_extracted_edge(EdgeKind::Contains, file_id),
            ));
        }
    }
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["function_definition"]) {
        if has_ancestor_of_kind(node, &[
            "class_definition",
            "object_definition",
            "trait_definition",
        ]) {
            continue;
        }
        let Some(name) = get_name(node, source) else {
            continue;
        };
        let id = symbol_id(file_id, name);
        let line = node.start_position().row + 1;
        result.nodes.push(make_symbol_node(&id, name, file_id, line));
        result.edges.push((
            file_id.to_string(),
            id,
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));
    }
}

fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["import_declaration"]) {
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

    fn parse_scala(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_scala::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_scala")
    }

    #[test]
    fn test_extract_class() {
        let result = parse_scala("class Foo { def bar(): Unit = {} }");
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
        assert!(result.nodes.iter().any(|n| n.label == "bar"));
    }

    #[test]
    fn test_extract_object() {
        let result = parse_scala("object Main { def run(): Unit = {} }");
        assert!(result.nodes.iter().any(|n| n.label == "Main"));
    }

    #[test]
    fn test_extract_import() {
        let result = parse_scala("import scala.collection.mutable");
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }
}
