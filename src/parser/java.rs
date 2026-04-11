//! Java AST extractor — class, method, import, interface, extends/implements.

use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Java source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_classes(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

    result
}

fn extract_classes(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["class_declaration", "interface_declaration"]) {
        let Some(name) = get_name(node, source) else {
            continue;
        };
        let class_id = symbol_id(file_id, name);
        let line = node.start_position().row + 1;
        result
            .nodes
            .push(make_symbol_node(&class_id, name, file_id, line));
        result.edges.push((
            file_id.to_string(),
            class_id.clone(),
            make_extracted_edge(EdgeKind::Contains, file_id),
        ));

        // Superclass (extends)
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

        // Interfaces (implements)
        if let Some(interfaces) = node.child_by_field_name("interfaces") {
            for i in 0..interfaces.named_child_count() as u32 {
                if let Some(iface) = interfaces.named_child(i) {
                    let iface_name = node_text(iface, source);
                    if !iface_name.is_empty() {
                        let iface_id = symbol_id(file_id, iface_name);
                        // Placeholder node for unknown interface (dedup'd by add_node)
                        result.nodes.push(Node {
                            id: iface_id.clone(),
                            label: iface_name.to_string(),
                            kind: NodeKind::Code,
                            source_file: None,
                            source_location: None,
                            community: None,
                            metadata: std::collections::HashMap::new(),
                        });
                        result.edges.push((
                            class_id.clone(),
                            iface_id,
                            make_extracted_edge(EdgeKind::Implements, file_id),
                        ));
                    }
                }
            }
        }

        // Methods inside the class
        let methods = collect_nodes_of_kind(node, &["method_declaration", "constructor_declaration"]);
        for method in methods {
            let Some(method_name) = get_name(method, source) else {
                continue;
            };
            let method_id = symbol_id(file_id, &format!("{name}_{method_name}"));
            let method_line = method.start_position().row + 1;
            result.nodes.push(make_symbol_node(
                &method_id,
                method_name,
                file_id,
                method_line,
            ));
            result.edges.push((
                class_id.clone(),
                method_id,
                make_extracted_edge(EdgeKind::Contains, file_id),
            ));
        }
    }
}

fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["import_declaration"]) {
        let text = node_text(node, source);
        // "import java.util.List;" → "java.util.List"
        let module = text
            .trim_start_matches("import ")
            .trim_start_matches("static ")
            .trim_end_matches(';')
            .trim();
        if !module.is_empty() {
            let target_id = module.replace('.', "_").to_lowercase();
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

    fn parse_java(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_java::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_java")
    }

    #[test]
    fn test_extract_class_and_method() {
        let src = "public class Foo { public void bar() {} }";
        let result = parse_java(src);
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
        assert!(result.nodes.iter().any(|n| n.label == "bar"));
    }

    #[test]
    fn test_extract_import() {
        let src = "import java.util.List;\npublic class X {}";
        let result = parse_java(src);
        assert!(result
            .edges
            .iter()
            .any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }
}
