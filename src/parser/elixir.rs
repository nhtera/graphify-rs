//! Elixir AST extractor — def, defmodule, import/use/alias.

use super::extractor::{collect_nodes_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::EdgeKind;
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from an Elixir source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    // Elixir's tree-sitter grammar represents most constructs as `call` nodes.
    // defmodule Foo do ... end → call with target identifier "defmodule"
    // def bar do ... end → call with target identifier "def"
    // Note: Elixir grammar does NOT use field names for `arguments` — we find by child kind.
    extract_calls(&mut result, root, source, file_id);

    result
}

/// Find the first named child of a given kind.
fn find_child_by_kind<'a>(node: TsNode<'a>, kind: &str) -> Option<TsNode<'a>> {
    for i in 0..node.named_child_count() as u32 {
        if let Some(child) = node.named_child(i) {
            if child.kind() == kind {
                return Some(child);
            }
        }
    }
    None
}

/// Get the call target text (first `identifier` child).
fn call_target_text<'a>(node: TsNode<'a>, source: &'a [u8]) -> &'a str {
    // Try field first, then walk children.
    if let Some(target) = node.child_by_field_name("target") {
        return node_text(target, source);
    }
    for i in 0..node.child_count() as u32 {
        if let Some(child) = node.child(i) {
            if child.kind() == "identifier" {
                return node_text(child, source);
            }
        }
    }
    ""
}

fn extract_calls(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["call"]) {
        let target_text = call_target_text(node, source);

        match target_text {
            "defmodule" => extract_module(result, node, source, file_id),
            "def" | "defp" => {
                // Skip def/defp inside defmodule — handled by extract_module.
                if is_inside_defmodule(node, source) {
                    continue;
                }
                extract_function(result, node, source, file_id, None);
            }
            "import" | "use" | "alias" => extract_import(result, node, source, file_id),
            _ => {}
        }
    }
}

/// Check if a call node is nested inside a defmodule call.
fn is_inside_defmodule(node: TsNode, source: &[u8]) -> bool {
    let mut current = node.parent();
    while let Some(parent) = current {
        if parent.kind() == "call" {
            let target = call_target_text(parent, source);
            if target == "defmodule" {
                return true;
            }
        }
        current = parent.parent();
    }
    false
}

fn extract_module(result: &mut ParseResult, node: TsNode, source: &[u8], file_id: &str) {
    // defmodule ModuleName do ... end
    // Module name is in the `arguments` named child.
    let Some(args) = find_child_by_kind(node, "arguments") else {
        return;
    };
    let Some(first_arg) = args.named_child(0) else {
        return;
    };
    let name = node_text(first_arg, source);
    if name.is_empty() {
        return;
    }

    let mod_id = symbol_id(file_id, name);
    let line = node.start_position().row + 1;
    result.nodes.push(make_symbol_node(&mod_id, name, file_id, line));
    result.edges.push((
        file_id.to_string(),
        mod_id.clone(),
        make_extracted_edge(EdgeKind::Contains, file_id),
    ));

    // Extract nested def/defp calls inside the module's do block.
    for child in collect_nodes_of_kind(node, &["call"]) {
        let t = call_target_text(child, source);
        if t == "def" || t == "defp" {
            extract_function(result, child, source, file_id, Some(&mod_id));
        }
    }
}

fn extract_function(
    result: &mut ParseResult,
    node: TsNode,
    source: &[u8],
    file_id: &str,
    parent_id: Option<&str>,
) {
    // def function_name(args) do ... end
    // The function name is in the `arguments` child — either an identifier or a call.
    let Some(args) = find_child_by_kind(node, "arguments") else {
        return;
    };
    let Some(first_arg) = args.named_child(0) else {
        return;
    };

    // The function name could be a call (with params) or just an identifier.
    let name = if first_arg.kind() == "call" {
        call_target_text(first_arg, source)
    } else {
        node_text(first_arg, source)
    };

    if name.is_empty() {
        return;
    }

    let func_id = if let Some(pid) = parent_id {
        let base = pid.rsplit('_').next().unwrap_or(pid);
        symbol_id(file_id, &format!("{base}_{name}"))
    } else {
        symbol_id(file_id, name)
    };
    let line = node.start_position().row + 1;
    result.nodes.push(make_symbol_node(&func_id, name, file_id, line));

    let owner = parent_id.unwrap_or(file_id).to_string();
    result.edges.push((
        owner,
        func_id,
        make_extracted_edge(EdgeKind::Contains, file_id),
    ));
}

fn extract_import(result: &mut ParseResult, node: TsNode, source: &[u8], file_id: &str) {
    // import ModuleName / use ModuleName / alias ModuleName
    let Some(args) = find_child_by_kind(node, "arguments") else {
        return;
    };
    let Some(first_arg) = args.named_child(0) else {
        return;
    };
    let module = node_text(first_arg, source);
    if !module.is_empty() {
        let target_id = module.replace('.', "_").to_lowercase();
        result.edges.push((
            file_id.to_string(),
            target_id,
            make_extracted_edge(EdgeKind::Imports, file_id),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::Parser;

    fn parse_elixir(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_elixir::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_ex")
    }

    #[test]
    fn test_extract_module() {
        let src = "defmodule MyApp do\n  def hello do\n    :ok\n  end\nend";
        let result = parse_elixir(src);
        assert!(result.nodes.iter().any(|n| n.label == "MyApp"));
    }

    #[test]
    fn test_extract_import() {
        let result = parse_elixir("import Enum");
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }

    #[test]
    fn test_no_panic_on_empty() {
        let result = parse_elixir("");
        assert!(result.nodes.is_empty());
    }
}
