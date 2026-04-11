//! Ruby AST extractor — def, class, module, require.

use super::extractor::{collect_nodes_of_kind, get_name, has_ancestor_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Ruby source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_methods(&mut result, root, source, file_id);
    extract_classes(&mut result, root, source, file_id);
    extract_modules(&mut result, root, source, file_id);
    extract_requires(&mut result, root, source, file_id);

    result
}

fn extract_methods(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["method", "singleton_method"]) {
        // Skip methods inside class/module — handled by class/module extractor.
        if has_ancestor_of_kind(node, &["class", "module"]) {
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

fn extract_classes(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["class"]) {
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

        // Superclass: class Foo < Bar
        if let Some(superclass) = node.child_by_field_name("superclass") {
            let base_name = node_text(superclass, source);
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
        for method in collect_nodes_of_kind(node, &["method", "singleton_method"]) {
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

fn extract_modules(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["module"]) {
        let Some(name) = get_name(node, source) else {
            continue;
        };
        let mod_id = symbol_id(file_id, name);
        let line = node.start_position().row + 1;
        result.nodes.push(make_symbol_node(&mod_id, name, file_id, line));
        result.edges.push((
            file_id.to_string(),
            mod_id,
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));
    }
}

fn extract_requires(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // require "foo" / require_relative "bar" — represented as call nodes.
    for node in collect_nodes_of_kind(root, &["call"]) {
        let Some(method_node) = node.child_by_field_name("method") else {
            continue;
        };
        let method = node_text(method_node, source);
        if method != "require" && method != "require_relative" {
            continue;
        }
        // Arguments contain the string literal.
        if let Some(args) = node.child_by_field_name("arguments") {
            let arg_text = node_text(args, source)
                .trim_matches(|c: char| c == '(' || c == ')' || c == '"' || c == '\'' || c.is_whitespace());
            if !arg_text.is_empty() {
                let target_id = arg_text.replace(['/', '-'], "_").to_lowercase();
                result.edges.push((
                    file_id.to_string(),
                    target_id,
                    make_extracted_edge(EdgeKind::Imports, file_id),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::Parser;

    fn parse_ruby(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_rb")
    }

    #[test]
    fn test_extract_method() {
        let result = parse_ruby("def hello\n  puts 'hi'\nend");
        assert!(result.nodes.iter().any(|n| n.label == "hello"));
    }

    #[test]
    fn test_extract_class() {
        let result = parse_ruby("class Foo < Bar\n  def baz\n  end\nend");
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
        assert!(result.nodes.iter().any(|n| n.label == "baz"));
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Extends));
    }

    #[test]
    fn test_extract_require() {
        let result = parse_ruby("require 'json'\nrequire_relative 'helpers'");
        let imports: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Imports).collect();
        assert!(imports.len() >= 1);
    }
}
