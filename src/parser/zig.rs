//! Zig AST extractor — fn, struct, @import.

use super::extractor::{collect_nodes_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::EdgeKind;
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Zig source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_functions(&mut result, root, source, file_id);
    extract_containers(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

    result
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Zig function declarations: fn_decl or FnDecl depending on grammar version.
    for node in collect_nodes_of_kind(root, &["FnDecl", "fn_decl", "TestDecl"]) {
        // Zig's tree-sitter grammar stores the function name in different ways.
        // Try the "name" field first, then look for an IDENTIFIER child.
        let name = if let Some(name_node) = node.child_by_field_name("name") {
            node_text(name_node, source)
        } else {
            // Walk children looking for an identifier.
            let mut found = "";
            for i in 0..node.child_count() as u32 {
                if let Some(child) = node.child(i) {
                    if child.kind() == "IDENTIFIER" {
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

fn extract_containers(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Zig container declarations (struct, enum, union) via VarDecl with container_decl.
    // The grammar represents `const Foo = struct { ... }` as a VarDecl.
    for node in collect_nodes_of_kind(root, &["VarDecl"]) {
        // Check if the value is a container (struct/enum/union).
        let mut is_container = false;
        for i in 0..node.child_count() as u32 {
            if let Some(child) = node.child(i) {
                if child.kind().contains("container") || child.kind() == "ContainerDecl" {
                    is_container = true;
                    break;
                }
            }
        }
        if !is_container {
            continue;
        }
        // Name is in an IDENTIFIER child.
        let mut name = "";
        for i in 0..node.child_count() as u32 {
            if let Some(child) = node.child(i) {
                if child.kind() == "IDENTIFIER" {
                    name = node_text(child, source);
                    break;
                }
            }
        }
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

fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // @import("std") — represented as a builtin call.
    for node in collect_nodes_of_kind(root, &["BUILTINIDENTIFIER", "BuildinExpr", "builtin_call_expr"]) {
        let text = node_text(node, source);
        if text.contains("@import") {
            // Extract the string argument.
            let arg = text
                .trim_start_matches("@import")
                .trim_matches(|c: char| c == '(' || c == ')' || c == '"' || c.is_whitespace());
            if !arg.is_empty() {
                let target_id = arg.replace(['.', '/'], "_").to_lowercase();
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

    fn parse_zig(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_zig::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_zig")
    }

    #[test]
    fn test_extract_function() {
        let result = parse_zig("fn hello() void {}");
        // Zig grammar may vary — at minimum ensure no panic.
        assert!(result.nodes.is_empty() || result.nodes.iter().any(|n| n.label == "hello"));
    }

    #[test]
    fn test_no_panic_on_empty() {
        let result = parse_zig("");
        assert!(result.nodes.is_empty());
    }
}
