//! Julia AST extractor — functions, structs, modules, using/import statements.
//!
//! Julia's tree-sitter grammar uses non-standard field names:
//! - `function_definition > signature > call_expression > identifier`
//! - `struct_definition > type_head > identifier`
//! - Short functions are `assignment` with a `call_expression` LHS.

use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::EdgeKind;
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Julia source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_functions(&mut result, root, source, file_id);
    extract_structs(&mut result, root, source, file_id);
    extract_modules(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

    result
}

/// Find the first direct child matching `kind`.
fn find_child_by_kind<'a>(node: TsNode<'a>, kind: &str) -> Option<TsNode<'a>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).find(|c| c.kind() == kind)
}

/// Get function name from Julia function_definition.
/// AST: `function_definition > signature > call_expression > identifier`
fn get_function_name<'a>(node: TsNode<'a>, source: &'a [u8]) -> Option<&'a str> {
    let signature = find_child_by_kind(node, "signature")?;
    let call_expr = find_child_by_kind(signature, "call_expression")?;
    let ident = find_child_by_kind(call_expr, "identifier")?;
    let text = node_text(ident, source);
    if text.is_empty() { None } else { Some(text) }
}

/// Get struct name from Julia struct_definition.
/// AST: `struct_definition > type_head > identifier`
fn get_struct_name<'a>(node: TsNode<'a>, source: &'a [u8]) -> Option<&'a str> {
    let type_head = find_child_by_kind(node, "type_head")?;
    let ident = find_child_by_kind(type_head, "identifier")?;
    let text = node_text(ident, source);
    if text.is_empty() { None } else { Some(text) }
}

/// Get function name from a Julia short-form assignment: `foo(x) = expr`.
/// AST: `assignment > call_expression > identifier`
fn get_short_function_name<'a>(node: TsNode<'a>, source: &'a [u8]) -> Option<&'a str> {
    let call_expr = find_child_by_kind(node, "call_expression")?;
    let ident = find_child_by_kind(call_expr, "identifier")?;
    let text = node_text(ident, source);
    if text.is_empty() { None } else { Some(text) }
}

/// Extract function definitions: `function foo() ... end` and short-form `foo(x) = expr`.
fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Long-form: `function foo(...) ... end`
    for node in collect_nodes_of_kind(root, &["function_definition"]) {
        let Some(name) = get_function_name(node, source) else {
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

    // Short-form: `foo(x) = x + 1` — parsed as `assignment` with call_expression LHS.
    for node in collect_nodes_of_kind(root, &["assignment"]) {
        let Some(name) = get_short_function_name(node, source) else {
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

/// Extract struct definitions: `struct Foo ... end` and `mutable struct Foo ... end`.
fn extract_structs(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["struct_definition"]) {
        let Some(name) = get_struct_name(node, source) else {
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

/// Extract module definitions: `module Foo ... end`.
fn extract_modules(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["module_definition"]) {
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

/// Extract `using` and `import` statements.
fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["using_statement", "import_statement"]) {
        let text = node_text(node, source);
        let trimmed = text
            .trim_start_matches("using ")
            .trim_start_matches("import ")
            .trim();
        for module_name in trimmed.split(',') {
            let module_name = module_name.split(':').next().unwrap_or("").trim();
            if !module_name.is_empty() {
                let target_id = module_name.replace('.', "_").to_lowercase();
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

    fn parse_julia(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_julia::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_jl")
    }

    #[test]
    fn test_extract_function() {
        let result = parse_julia("function greet(name)\n  println(\"Hello, $name\")\nend");
        assert!(result.nodes.iter().any(|n| n.label == "greet"));
    }

    #[test]
    fn test_extract_short_function() {
        let result = parse_julia("square(x) = x * x");
        assert!(result.nodes.iter().any(|n| n.label == "square"));
    }

    #[test]
    fn test_extract_struct() {
        let result = parse_julia("struct Point\n  x::Float64\n  y::Float64\nend");
        assert!(result.nodes.iter().any(|n| n.label == "Point"));
    }

    #[test]
    fn test_extract_module() {
        let result = parse_julia("module MyModule\nend");
        assert!(result.nodes.iter().any(|n| n.label == "MyModule"));
    }

    #[test]
    fn test_extract_using() {
        let result = parse_julia("using LinearAlgebra");
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }

    #[test]
    fn test_extract_import() {
        let result = parse_julia("import Base: show, display");
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }
}
