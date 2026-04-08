//! Go AST extractor — func, type, interface, import.

use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::EdgeKind;
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Go source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_functions(&mut result, root, source, file_id);
    extract_types(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

    result
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Standalone functions
    for node in collect_nodes_of_kind(root, &["function_declaration"]) {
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

    // Methods (with receiver)
    for node in collect_nodes_of_kind(root, &["method_declaration"]) {
        let Some(name) = get_name(node, source) else {
            continue;
        };
        // Include receiver type in ID if available
        let receiver_name = node
            .child_by_field_name("receiver")
            .and_then(|r| r.named_child(0))
            .and_then(|p| p.child_by_field_name("type"))
            .map(|t| node_text(t, source))
            .unwrap_or("");

        let id = if receiver_name.is_empty() {
            symbol_id(file_id, name)
        } else {
            symbol_id(file_id, &format!("{receiver_name}_{name}"))
        };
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

fn extract_types(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["type_declaration"]) {
        for i in 0..node.named_child_count() as u32 {
            if let Some(spec) = node.named_child(i)
                && spec.kind() == "type_spec"
                    && let Some(name) = get_name(spec, source) {
                        let id = symbol_id(file_id, name);
                        let line = spec.start_position().row + 1;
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
    }
}

fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["import_declaration"]) {
        // Single import or import block
        let specs = collect_nodes_of_kind(node, &["import_spec"]);
        for spec in specs {
            if let Some(path_node) = spec.child_by_field_name("path") {
                let raw = node_text(path_node, source);
                let module = raw.trim_matches('"');
                if !module.is_empty() {
                    let target_id = module.replace('/', "_").to_lowercase();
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

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::Parser;

    fn parse_go(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_go::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_go")
    }

    #[test]
    fn test_extract_function() {
        let src = "package main\n\nfunc Hello() {}\nfunc World() {}";
        let result = parse_go(src);
        assert!(result.nodes.iter().any(|n| n.label == "Hello"));
        assert!(result.nodes.iter().any(|n| n.label == "World"));
    }

    #[test]
    fn test_extract_type() {
        let src = "package main\n\ntype Foo struct {}";
        let result = parse_go(src);
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
    }

    #[test]
    fn test_extract_import() {
        let src = "package main\n\nimport \"fmt\"";
        let result = parse_go(src);
        assert!(result
            .edges
            .iter()
            .any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }
}
