//! Objective-C AST extractor — @interface, method, #import.

use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from an Objective-C source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_classes(&mut result, root, source, file_id);
    extract_protocols(&mut result, root, source, file_id);
    extract_functions(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

    result
}

fn extract_classes(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &[
        "class_interface",
        "class_implementation",
        "category_interface",
        "category_implementation",
    ]) {
        // Obj-C class names are direct `identifier` children, not in a `name` field.
        // First identifier = class name, second (after `:`) = superclass.
        let mut identifiers: Vec<&str> = Vec::new();
        for i in 0..node.child_count() as u32 {
            if let Some(child) = node.child(i) {
                if child.kind() == "identifier" {
                    identifiers.push(node_text(child, source));
                }
            }
        }
        let Some(name) = identifiers.first().copied() else {
            continue;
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

        // Superclass: second identifier after `:` (e.g., @interface Foo : Bar)
        if identifiers.len() >= 2 {
            let base_name = identifiers[1];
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
        for method in collect_nodes_of_kind(node, &[
            "method_declaration",
            "class_method_declaration",
            "instance_method_declaration",
        ]) {
            // Method name is in an `identifier` child (the selector).
            let mut mname = "";
            for i in 0..method.child_count() as u32 {
                if let Some(child) = method.child(i) {
                    if child.kind() == "identifier" || child.kind() == "keyword_selector" {
                        mname = node_text(child, source);
                        break;
                    }
                }
            }
            if mname.is_empty() {
                // Fallback: try name field or selector field.
                if let Some(sel) = method.child_by_field_name("selector") {
                    mname = node_text(sel, source);
                } else if let Some(n) = method.child_by_field_name("name") {
                    mname = node_text(n, source);
                }
            }
            if !mname.is_empty() {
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
}

fn extract_protocols(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["protocol_declaration"]) {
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

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Top-level C functions in .m files.
    for node in collect_nodes_of_kind(root, &["function_definition", "function_declaration"]) {
        let Some(declarator) = node.child_by_field_name("declarator") else {
            continue;
        };
        // The function name may be nested in the declarator.
        let name = if let Some(n) = declarator.child_by_field_name("declarator") {
            node_text(n, source)
        } else {
            node_text(declarator, source)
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

fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // #import <Framework/Header.h> or #import "local.h"
    for node in collect_nodes_of_kind(root, &["preproc_import", "preproc_include"]) {
        let text = node_text(node, source);
        let path = text
            .trim_start_matches("#import")
            .trim_start_matches("#include")
            .trim()
            .trim_matches(|c: char| c == '<' || c == '>' || c == '"');
        if !path.is_empty() {
            let target_id = path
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

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::Parser;

    fn parse_objc(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_objc::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_m")
    }

    #[test]
    fn test_extract_class_interface() {
        let src = "@interface Foo : NSObject\n- (void)bar;\n@end";
        let result = parse_objc(src);
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
    }

    #[test]
    fn test_extract_import() {
        let result = parse_objc("#import <Foundation/Foundation.h>");
        assert!(result.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }

    #[test]
    fn test_no_panic_on_empty() {
        let result = parse_objc("");
        assert!(result.nodes.is_empty());
    }
}
