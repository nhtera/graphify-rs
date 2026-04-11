//! PHP AST extractor — function, class, namespace, use.

use super::extractor::{collect_nodes_of_kind, get_name, has_ancestor_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a PHP source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_namespaces(&mut result, root, source, file_id);
    extract_classes(&mut result, root, source, file_id);
    extract_functions(&mut result, root, source, file_id);
    extract_uses(&mut result, root, source, file_id);

    result
}

fn extract_namespaces(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["namespace_definition"]) {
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
        "interface_declaration",
        "trait_declaration",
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

        // Base class: class Foo extends Bar
        if let Some(base) = node.child_by_field_name("base_clause") {
            let base_name = node_text(base, source)
                .trim_start_matches("extends ")
                .trim();
            if !base_name.is_empty() {
                let base_id = symbol_id(file_id, base_name);
                // Placeholder node for unknown base class (dedup'd by add_node)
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

        // Methods inside the class.
        for method in collect_nodes_of_kind(node, &["method_declaration"]) {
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

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["function_definition"]) {
        if has_ancestor_of_kind(node, &[
            "class_declaration",
            "interface_declaration",
            "trait_declaration",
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

fn extract_uses(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["namespace_use_declaration"]) {
        let text = node_text(node, source);
        let path = text
            .trim_start_matches("use ")
            .trim_end_matches(';')
            .trim();
        if !path.is_empty() {
            let target_id = path.replace('\\', "_").to_lowercase();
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

    fn parse_php(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_php::LANGUAGE_PHP.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_php")
    }

    #[test]
    fn test_extract_function() {
        let result = parse_php("<?php\nfunction hello() {}");
        assert!(result.nodes.iter().any(|n| n.label == "hello"));
    }

    #[test]
    fn test_extract_class() {
        let result = parse_php("<?php\nclass Foo {\n  public function bar() {}\n}");
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
        assert!(result.nodes.iter().any(|n| n.label == "bar"));
    }

    #[test]
    fn test_extract_use() {
        let result = parse_php("<?php\nuse App\\Models\\User;");
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }
}
