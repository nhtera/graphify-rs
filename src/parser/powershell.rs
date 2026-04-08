//! PowerShell AST extractor — function, class, using.

use super::extractor::{collect_nodes_of_kind, has_ancestor_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::EdgeKind;
use tree_sitter::Node as TsNode;

/// PowerShell stores function names in a `function_name` child, not a `name` field.
fn get_function_name<'a>(node: TsNode<'a>, source: &'a [u8]) -> &'a str {
    for i in 0..node.child_count() as u32 {
        if let Some(child) = node.child(i) {
            if child.kind() == "function_name" {
                return node_text(child, source);
            }
        }
    }
    ""
}

/// Extract symbols and relationships from a PowerShell source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_functions(&mut result, root, source, file_id);
    extract_classes(&mut result, root, source, file_id);
    extract_usings(&mut result, root, source, file_id);

    result
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["function_statement"]) {
        if has_ancestor_of_kind(node, &["class_statement"]) {
            continue;
        }
        // PowerShell uses `function_name` child, not `name` field.
        let name = get_function_name(node, source);
        if name.is_empty() {
            continue;
        }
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
    for node in collect_nodes_of_kind(root, &["class_statement"]) {
        // Class name may be in `name` field or as a direct identifier child.
        let name = if let Some(n) = node.child_by_field_name("name") {
            node_text(n, source)
        } else {
            // Walk children for first identifier.
            let mut found = "";
            for i in 0..node.child_count() as u32 {
                if let Some(child) = node.child(i) {
                    if child.kind() == "identifier" || child.kind() == "bare_string" {
                        found = node_text(child, source);
                        break;
                    }
                }
            }
            found
        };
        if name.is_empty() {
            continue;
        }
        let class_id = symbol_id(file_id, name);
        let line = node.start_position().row + 1;
        result.nodes.push(make_symbol_node(&class_id, name, file_id, line));
        result.edges.push((
            file_id.to_string(),
            class_id.clone(),
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));

        // Methods inside the class.
        for method in collect_nodes_of_kind(node, &["function_statement"]) {
            let mname = get_function_name(method, source);
            if mname.is_empty() {
                continue;
            }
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

fn extract_usings(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["using_statement"]) {
        let text = node_text(node, source);
        let module = text
            .trim_start_matches("using ")
            .trim_start_matches("namespace ")
            .trim_start_matches("module ")
            .trim();
        if !module.is_empty() {
            let target_id = module.replace(['.', '\\'], "_").to_lowercase();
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

    fn parse_ps(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_powershell::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_ps1")
    }

    #[test]
    fn test_extract_function() {
        let result = parse_ps("function Get-Data {\n  return 42\n}");
        assert!(result.nodes.iter().any(|n| n.label == "Get-Data"));
    }

    #[test]
    fn test_no_panic_on_empty() {
        let result = parse_ps("");
        assert!(result.nodes.is_empty());
    }
}
