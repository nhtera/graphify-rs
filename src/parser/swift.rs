//! Swift AST extractor — func, class, struct, protocol, import.

use super::extractor::{collect_nodes_of_kind, get_name, has_ancestor_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Swift source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_types(&mut result, root, source, file_id);
    extract_functions(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

    result
}

fn extract_types(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &[
        "class_declaration",
        "struct_declaration",
        "protocol_declaration",
        "enum_declaration",
    ]) {
        let Some(name) = get_name(node, source) else {
            continue;
        };
        let type_id = symbol_id(file_id, name);
        let line = node.start_position().row + 1;
        result.nodes.push(make_symbol_node(&type_id, name, file_id, line));
        result.edges.push((
            file_id.to_string(),
            type_id.clone(),
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));

        // Inheritance: class Foo: Bar, Baz
        if let Some(inheritance) = node.child_by_field_name("inheritance") {
            for i in 0..inheritance.named_child_count() as u32 {
                if let Some(base) = inheritance.named_child(i) {
                    let base_name = node_text(base, source);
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
                            type_id.clone(),
                            base_id,
                            make_extracted_edge(EdgeKind::Extends, file_id),
                        ));
                    }
                }
            }
        }

        // Methods inside the type.
        for func in collect_nodes_of_kind(node, &["function_declaration"]) {
            let Some(fname) = get_name(func, source) else {
                continue;
            };
            let fid = symbol_id(file_id, &format!("{name}_{fname}"));
            let fline = func.start_position().row + 1;
            result.nodes.push(make_symbol_node(&fid, fname, file_id, fline));
            result.edges.push((
                type_id.clone(),
                fid,
                make_extracted_edge(EdgeKind::Contains, file_id),
            ));
        }
    }
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["function_declaration"]) {
        if has_ancestor_of_kind(node, &[
            "class_declaration",
            "struct_declaration",
            "protocol_declaration",
            "enum_declaration",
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
        let module = text.trim_start_matches("import ").trim();
        if !module.is_empty() {
            let target_id = module.replace('.', "_").to_lowercase();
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

    fn parse_swift(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_swift::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_swift")
    }

    #[test]
    fn test_extract_function() {
        let result = parse_swift("func hello() {}");
        assert!(result.nodes.iter().any(|n| n.label == "hello"));
    }

    #[test]
    fn test_extract_class() {
        let result = parse_swift("class Foo {\n  func bar() {}\n}");
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
        assert!(result.nodes.iter().any(|n| n.label == "bar"));
    }

    #[test]
    fn test_extract_import() {
        let result = parse_swift("import Foundation");
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }
}
