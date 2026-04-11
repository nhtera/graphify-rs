//! C# AST extractor — class, method, namespace, using.

use super::extractor::{collect_nodes_of_kind, get_name, has_ancestor_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a C# source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_namespaces(&mut result, root, source, file_id);
    extract_classes(&mut result, root, source, file_id);
    extract_methods(&mut result, root, source, file_id);
    extract_usings(&mut result, root, source, file_id);

    result
}

fn extract_namespaces(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["namespace_declaration"]) {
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

fn extract_classes(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &[
        "class_declaration",
        "struct_declaration",
        "interface_declaration",
        "enum_declaration",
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

        // Base types: class Foo : Bar, IBaz
        if let Some(base_list) = node.child_by_field_name("bases") {
            for i in 0..base_list.named_child_count() as u32 {
                if let Some(base) = base_list.named_child(i) {
                    let base_name = node_text(base, source);
                    if !base_name.is_empty() {
                        let base_id = symbol_id(file_id, base_name);
                        let kind = if base_name.starts_with('I') && base_name.len() > 1 {
                            EdgeKind::Implements
                        } else {
                            EdgeKind::Extends
                        };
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
                        result.edges.push((class_id.clone(), base_id, make_extracted_edge(kind, file_id)));
                    }
                }
            }
        }

        // Methods inside the class.
        for method in collect_nodes_of_kind(node, &["method_declaration", "constructor_declaration"]) {
            let Some(mname) = get_name(method, source) else {
                continue;
            };
            let mid = symbol_id(file_id, &format!("{name}_{mname}"));
            let mline = method.start_position().row + 1;
            result.nodes.push(make_symbol_node(&mid, mname, file_id, mline));
            result.edges.push((
                class_id.clone(),
                mid,
                make_extracted_edge(EdgeKind::Contains, file_id),
            ));
        }
    }
}

fn extract_methods(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Top-level methods (C# 9+ top-level statements are rare, but handle global methods).
    for node in collect_nodes_of_kind(root, &["method_declaration"]) {
        if has_ancestor_of_kind(node, &[
            "class_declaration",
            "struct_declaration",
            "interface_declaration",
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

fn extract_usings(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["using_directive"]) {
        let text = node_text(node, source);
        let import_path = text
            .trim_start_matches("using ")
            .trim_end_matches(';')
            .trim();
        if !import_path.is_empty() {
            let target_id = import_path.replace('.', "_").to_lowercase();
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

    fn parse_csharp(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_c_sharp::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_cs")
    }

    #[test]
    fn test_extract_class() {
        let result = parse_csharp("class Foo { void Bar() {} }");
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
        assert!(result.nodes.iter().any(|n| n.label == "Bar"));
    }

    #[test]
    fn test_extract_namespace() {
        let result = parse_csharp("namespace MyApp { class Foo {} }");
        assert!(result.nodes.iter().any(|n| n.label == "MyApp"));
    }

    #[test]
    fn test_extract_using() {
        let result = parse_csharp("using System.Collections;");
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }
}
