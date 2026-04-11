//! Rust AST extractor — functions, structs, traits, impls, use statements.

use super::extractor::{collect_nodes_of_kind, get_name, has_ancestor_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Rust source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    // Functions (standalone + methods)
    extract_functions(&mut result, root, source, file_id);
    // Structs and traits
    extract_structs_and_traits(&mut result, root, source, file_id);
    // Use (import) statements
    extract_use_statements(&mut result, root, source, file_id);

    result
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    let fns = collect_nodes_of_kind(root, &["function_item"]);
    for func in fns {
        // Skip methods inside impl blocks — handled by extract_impl_block
        if has_ancestor_of_kind(func, &["impl_item"]) {
            continue;
        }
        let Some(name) = get_name(func, source) else {
            continue;
        };
        let id = symbol_id(file_id, name);
        let line = func.start_position().row + 1;
        result
            .nodes
            .push(make_symbol_node(&id, name, file_id, line));
        // File contains function
        result.edges.push((
            file_id.to_string(),
            id,
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));
    }
}

fn extract_structs_and_traits(
    result: &mut ParseResult,
    root: TsNode,
    source: &[u8],
    file_id: &str,
) {
    // Structs
    for node in collect_nodes_of_kind(root, &["struct_item"]) {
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

    // Traits
    for node in collect_nodes_of_kind(root, &["trait_item"]) {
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

    // Impl blocks → Implements edges
    for node in collect_nodes_of_kind(root, &["impl_item"]) {
        extract_impl_block(result, node, source, file_id);
    }
}

fn extract_impl_block(result: &mut ParseResult, node: TsNode, source: &[u8], file_id: &str) {
    // impl Type { ... } or impl Trait for Type { ... }
    let type_node = node.child_by_field_name("type");
    let trait_node = node.child_by_field_name("trait");

    if let Some(type_n) = type_node {
        let type_name = node_text(type_n, source);
        let type_id = symbol_id(file_id, type_name);

        // If `impl Trait for Type`, add Implements edge
        if let Some(trait_n) = trait_node {
            let trait_name = node_text(trait_n, source);
            let trait_id = symbol_id(file_id, trait_name);
            // Placeholder node for unknown trait (dedup'd by add_node)
            result.nodes.push(Node {
                id: trait_id.clone(),
                label: trait_name.to_string(),
                kind: NodeKind::Code,
                source_file: None,
                source_location: None,
                community: None,
                metadata: std::collections::HashMap::new(),
            });
            result.edges.push((
                type_id.clone(),
                trait_id,
                make_extracted_edge(EdgeKind::Implements, file_id),
            ));
        }

        // Extract methods inside the impl block
        let methods = collect_nodes_of_kind(node, &["function_item"]);
        for method in methods {
            let Some(name) = get_name(method, source) else {
                continue;
            };
            let method_id = symbol_id(file_id, &format!("{type_name}_{name}"));
            let line = method.start_position().row + 1;
            result
                .nodes
                .push(make_symbol_node(&method_id, name, file_id, line));
            result.edges.push((
                type_id.clone(),
                method_id,
                make_extracted_edge(EdgeKind::Contains, file_id),
            ));
        }
    }
}

fn extract_use_statements(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["use_declaration"]) {
        let text = node_text(node, source);
        // Extract the module path (simplified: use the full text as import target)
        let import_path = text
            .trim_start_matches("use ")
            .trim_end_matches(';')
            .trim();
        if !import_path.is_empty() {
            let target_id = import_path.replace("::", "_").to_lowercase();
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

    fn parse_rust(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_rust::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_rs")
    }

    #[test]
    fn test_extract_function() {
        let result = parse_rust("fn hello() {}\nfn world() {}");
        assert_eq!(result.nodes.len(), 2);
        assert!(result.nodes.iter().any(|n| n.label == "hello"));
        assert!(result.nodes.iter().any(|n| n.label == "world"));
    }

    #[test]
    fn test_extract_struct() {
        let result = parse_rust("struct Foo {}\nstruct Bar;");
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
        assert!(result.nodes.iter().any(|n| n.label == "Bar"));
    }

    #[test]
    fn test_extract_use() {
        let result = parse_rust("use std::collections::HashMap;");
        assert!(result
            .edges
            .iter()
            .any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }
}
