//! C/C++ AST extractor — functions, #include, struct/class.

use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::EdgeKind;
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a C/C++ source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_functions(&mut result, root, source, file_id);
    extract_structs_and_classes(&mut result, root, source, file_id);
    extract_includes(&mut result, root, source, file_id);

    result
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["function_definition"]) {
        // C/C++ function_definition has a "declarator" field
        let name = node
            .child_by_field_name("declarator")
            .and_then(|d| {
                // Could be function_declarator → name child, or direct identifier
                d.child_by_field_name("declarator")
                    .map(|inner| node_text(inner, source))
                    .or_else(|| Some(node_text(d, source)))
            })
            .unwrap_or("");

        if name.is_empty() {
            continue;
        }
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
}

fn extract_structs_and_classes(
    result: &mut ParseResult,
    root: TsNode,
    source: &[u8],
    file_id: &str,
) {
    for node in collect_nodes_of_kind(root, &["struct_specifier", "class_specifier"]) {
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
}

fn extract_includes(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["preproc_include"]) {
        if let Some(path_node) = node.child_by_field_name("path") {
            let raw = node_text(path_node, source);
            // Strip <> or ""
            let header = raw
                .trim_matches(|c| c == '<' || c == '>' || c == '"')
                .trim();
            if !header.is_empty() {
                let target_id = header
                    .replace(['/', '.', '-'], "_")
                    .to_lowercase();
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

    fn parse_c(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_c::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_c")
    }

    #[test]
    fn test_extract_function() {
        let src = "int main() { return 0; }\nvoid helper() {}";
        let result = parse_c(src);
        assert!(result.nodes.iter().any(|n| n.label == "main"));
        assert!(result.nodes.iter().any(|n| n.label == "helper"));
    }

    #[test]
    fn test_extract_include() {
        let src = "#include <stdio.h>\n#include \"mylib.h\"\nint main() { return 0; }";
        let result = parse_c(src);
        let imports: Vec<_> = result
            .edges
            .iter()
            .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
            .collect();
        assert!(imports.len() >= 2);
    }

    #[test]
    fn test_extract_struct() {
        let src = "struct Point { int x; int y; };";
        let result = parse_c(src);
        assert!(result.nodes.iter().any(|n| n.label == "Point"));
    }
}
