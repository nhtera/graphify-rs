//! Lua AST extractor — function declarations, local assignments.

use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::EdgeKind;
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Lua source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_functions(&mut result, root, source, file_id);
    extract_requires(&mut result, root, source, file_id);

    result
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Global function declarations: function foo() end
    for node in collect_nodes_of_kind(root, &["function_declaration"]) {
        let Some(name_node) = node.child_by_field_name("name") else {
            continue;
        };
        let name = node_text(name_node, source);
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

    // Local function declarations: local function foo() end
    for node in collect_nodes_of_kind(root, &["local_function_declaration_statement"]) {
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

fn extract_requires(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // require("module") — represented as function_call with arguments.
    for node in collect_nodes_of_kind(root, &["function_call"]) {
        let Some(name_node) = node.child_by_field_name("name") else {
            continue;
        };
        let name = node_text(name_node, source);
        if name != "require" {
            continue;
        }
        if let Some(args) = node.child_by_field_name("arguments") {
            let arg_text = node_text(args, source)
                .trim_matches(|c: char| c == '(' || c == ')' || c == '"' || c == '\'' || c.is_whitespace());
            if !arg_text.is_empty() {
                let target_id = arg_text.replace(['.', '/'], "_").to_lowercase();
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

    fn parse_lua(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_lua::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_lua")
    }

    #[test]
    fn test_extract_function() {
        let result = parse_lua("function hello()\n  print('hi')\nend");
        assert!(result.nodes.iter().any(|n| n.label == "hello"));
    }

    #[test]
    fn test_extract_local_function() {
        let result = parse_lua("local function helper()\nend");
        assert!(result.nodes.iter().any(|n| n.label == "helper"));
    }

    #[test]
    fn test_extract_require() {
        let result = parse_lua("local json = require('cjson')");
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }
}
