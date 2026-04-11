//! TypeScript/JavaScript AST extractor — functions, classes, interfaces, imports, exports.

use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
use super::tsconfig_paths::PathAliasMap;
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a TypeScript/JavaScript source file AST.
/// Optionally resolves import path aliases via tsconfig.json paths.
pub fn extract(
    root: TsNode,
    source: &[u8],
    file_id: &str,
    aliases: Option<&PathAliasMap>,
) -> ParseResult {
    let mut result = ParseResult::default();

    extract_functions(&mut result, root, source, file_id);
    extract_classes(&mut result, root, source, file_id);
    extract_interfaces(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id, aliases);

    result
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Named function declarations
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

    // Arrow functions assigned to variables: const foo = () => {}
    for node in collect_nodes_of_kind(root, &["lexical_declaration"]) {
        for i in 0..node.named_child_count() as u32 {
            if let Some(declarator) = node.named_child(i)
                && declarator.kind() == "variable_declarator"
                    && let Some(value) = declarator.child_by_field_name("value")
                        && value.kind() == "arrow_function"
                            && let Some(name_node) = declarator.child_by_field_name("name") {
                                let name = node_text(name_node, source);
                                if !name.is_empty() {
                                    let id = symbol_id(file_id, name);
                                    let line = node.start_position().row + 1;
                                    result.nodes.push(make_symbol_node(
                                        &id, name, file_id, line,
                                    ));
                                    result.edges.push((
                                        file_id.to_string(),
                                        id,
                                        make_extracted_edge(EdgeKind::Contains, file_id),
                                    ));
                                }
                            }
        }
    }
}

fn extract_classes(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["class_declaration"]) {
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

        // Extract heritage (extends)
        if let Some(heritage) = node.child_by_field_name("heritage") {
            // heritage clause text like "extends Base"
            let text = node_text(heritage, source);
            let base = text.trim_start_matches("extends ").trim();
            if !base.is_empty() && base != text {
                let base_id = symbol_id(file_id, base);
                // Placeholder node for unknown base class (dedup'd by add_node)
                result.nodes.push(Node {
                    id: base_id.clone(),
                    label: base.to_string(),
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

        // Extract methods
        let methods = collect_nodes_of_kind(node, &["method_definition"]);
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

fn extract_interfaces(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["interface_declaration"]) {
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

fn extract_imports(
    result: &mut ParseResult,
    root: TsNode,
    source: &[u8],
    file_id: &str,
    aliases: Option<&PathAliasMap>,
) {
    for node in collect_nodes_of_kind(root, &["import_statement"]) {
        if let Some(source_node) = node.child_by_field_name("source") {
            let raw = node_text(source_node, source);
            // Strip quotes: 'module' or "module"
            let raw_module = raw.trim_matches(|c| c == '\'' || c == '"');
            if !raw_module.is_empty() {
                // Resolve path alias if available (e.g., @/utils → src/utils)
                let module = if let Some(aliases) = aliases {
                    super::tsconfig_paths::resolve_alias(raw_module, aliases)
                        .unwrap_or_else(|| raw_module.to_string())
                } else {
                    raw_module.to_string()
                };
                let target_id = module
                    .replace(['/', '.', '@', '-'], "_")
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

    fn parse_ts(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_ts", None)
    }

    #[test]
    fn test_extract_function() {
        let result = parse_ts("function greet(name: string) { return name; }");
        assert!(result.nodes.iter().any(|n| n.label == "greet"));
    }

    #[test]
    fn test_extract_arrow_function() {
        let result = parse_ts("const add = (a: number, b: number) => a + b;");
        assert!(result.nodes.iter().any(|n| n.label == "add"));
    }

    #[test]
    fn test_extract_class() {
        let result = parse_ts("class Foo { bar() {} }");
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
    }

    #[test]
    fn test_extract_import() {
        let result = parse_ts("import { foo } from './bar';");
        assert!(result
            .edges
            .iter()
            .any(|(_, _, e)| e.kind == EdgeKind::Imports));
    }

    #[test]
    fn test_extract_import_with_alias() {
        let mut aliases = PathAliasMap::new();
        aliases.insert("@/".to_string(), vec!["src/".to_string()]);

        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into();
        parser.set_language(&lang).unwrap();
        let source = "import { Button } from '@/components/Button';";
        let tree = parser.parse(source, None).unwrap();
        let result = extract(tree.root_node(), source.as_bytes(), "test_ts", Some(&aliases));

        // Should resolve @/components/Button → src/components/Button → src_components_button
        let import_edge = result
            .edges
            .iter()
            .find(|(_, _, e)| e.kind == EdgeKind::Imports);
        assert!(import_edge.is_some());
        let (_, target_id, _) = import_edge.unwrap();
        assert_eq!(target_id, "src_components_button");
    }

    #[test]
    fn test_extract_import_no_alias_match() {
        let mut aliases = PathAliasMap::new();
        aliases.insert("@/".to_string(), vec!["src/".to_string()]);

        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into();
        parser.set_language(&lang).unwrap();
        let source = "import React from 'react';";
        let tree = parser.parse(source, None).unwrap();
        let result = extract(tree.root_node(), source.as_bytes(), "test_ts", Some(&aliases));

        // 'react' has no alias match — stays as 'react'
        let import_edge = result
            .edges
            .iter()
            .find(|(_, _, e)| e.kind == EdgeKind::Imports);
        assert!(import_edge.is_some());
        let (_, target_id, _) = import_edge.unwrap();
        assert_eq!(target_id, "react");
    }
}
