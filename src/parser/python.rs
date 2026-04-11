//! Python AST extractor — def, class, import, from...import, docstrings.

use super::extractor::{collect_nodes_of_kind, get_name, has_ancestor_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{Edge, EdgeKind, Node, NodeKind, Confidence};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a Python source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_functions(&mut result, root, source, file_id);
    extract_classes(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);
    extract_docstrings(&mut result, root, source, file_id);

    result
}

fn extract_functions(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["function_definition"]) {
        // Skip methods inside class definitions — handled by extract_classes
        if has_ancestor_of_kind(node, &["class_definition"]) {
            continue;
        }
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

fn extract_classes(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for node in collect_nodes_of_kind(root, &["class_definition"]) {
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

        // Extract superclasses from argument_list
        if let Some(args) = node.child_by_field_name("superclasses") {
            for i in 0..args.named_child_count() as u32 {
                if let Some(arg) = args.named_child(i) {
                    let base_name = node_text(arg, source);
                    if !base_name.is_empty() {
                        let base_id = symbol_id(file_id, base_name);
                        // Create placeholder node for unknown base classes
                        // (add_node deduplicates if already exists)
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
            }
        }

        // Extract methods inside the class
        let methods = collect_nodes_of_kind(node, &["function_definition"]);
        for method in methods {
            let Some(method_name) = get_name(method, source) else {
                continue;
            };
            let method_id = symbol_id(file_id, &format!("{name}_{method_name}"));
            let method_line = method.start_position().row + 1;
            result
                .nodes
                .push(make_symbol_node(&method_id, method_name, file_id, method_line));
            result.edges.push((
                class_id.clone(),
                method_id,
                make_extracted_edge(EdgeKind::Contains, file_id),
            ));
        }
    }
}

fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // import x, import x.y
    for node in collect_nodes_of_kind(root, &["import_statement"]) {
        let text = node_text(node, source);
        let module = text.trim_start_matches("import ").trim();
        if !module.is_empty() {
            let target_id = module.replace('.', "_").to_lowercase();
            result.edges.push((
                file_id.to_string(),
                target_id,
                make_extracted_edge(EdgeKind::Imports, file_id),
            ));
        }
    }

    // from x import y, z — create ImportsFrom edge to module AND Uses edges
    // for each imported name (resolved later in resolve_cross_file_imports).
    for node in collect_nodes_of_kind(root, &["import_from_statement"]) {
        if let Some(module_node) = node.child_by_field_name("module_name") {
            let module = node_text(module_node, source);
            if !module.is_empty() {
                let target_id = module.replace('.', "_").to_lowercase();
                result.edges.push((
                    file_id.to_string(),
                    target_id.clone(),
                    make_extracted_edge(EdgeKind::ImportsFrom, file_id),
                ));

                // Extract specific imported names for symbol-level resolution.
                // Store as metadata on ImportedNames edges: file → module::name
                for i in 0..node.named_child_count() as u32 {
                    if let Some(child) = node.named_child(i) {
                        if child.kind() == "dotted_name" && child.id() != module_node.id() {
                            let name = node_text(child, source);
                            if !name.is_empty() {
                                // Create a Uses edge targeting module_name for later resolution
                                let symbol_target = format!("{target_id}_{}", name.to_lowercase());
                                result.edges.push((
                                    file_id.to_string(),
                                    symbol_target,
                                    Edge {
                                        kind: EdgeKind::Uses,
                                        confidence: Confidence::Inferred,
                                        confidence_score: 0.5,
                                        weight: 0.5,
                                        source_file: Some(file_id.to_string()),
                                        source_location: Some(format!(
                                            "L{}",
                                            node.start_position().row + 1
                                        )),
                                    },
                                ));
                            }
                        } else if child.kind() == "aliased_import" {
                            // from X import Y as Z — use Y
                            if let Some(name_node) = child.child_by_field_name("name") {
                                let name = node_text(name_node, source);
                                if !name.is_empty() {
                                    let symbol_target =
                                        format!("{target_id}_{}", name.to_lowercase());
                                    result.edges.push((
                                        file_id.to_string(),
                                        symbol_target,
                                        Edge {
                                            kind: EdgeKind::Uses,
                                            confidence: Confidence::Inferred,
                                            confidence_score: 0.5,
                                            weight: 0.5,
                                            source_file: Some(file_id.to_string()),
                                            source_location: Some(format!(
                                                "L{}",
                                                node.start_position().row + 1
                                            )),
                                        },
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Extract the module-level docstring (first string at root scope).
/// Links it to the file node via RationaleFor edge.
fn extract_module_docstring(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Walk root's direct children for the first expression_statement > string
    for i in 0..root.named_child_count() as u32 {
        let Some(child) = root.named_child(i) else {
            continue;
        };
        // Skip non-expression statements (imports, function defs, etc.)
        if child.kind() != "expression_statement" {
            continue;
        }
        let Some(string_node) = child.named_child(0) else {
            break;
        };
        if string_node.kind() != "string" && string_node.kind() != "concatenated_string" {
            break;
        }

        let docstring = node_text(string_node, source);
        let content = docstring
            .trim_start_matches("\"\"\"")
            .trim_start_matches("'''")
            .trim_end_matches("\"\"\"")
            .trim_end_matches("'''")
            .trim_start_matches('"')
            .trim_start_matches('\'')
            .trim_end_matches('"')
            .trim_end_matches('\'')
            .trim();

        if content.len() < 20 {
            break;
        }

        let doc_id = symbol_id(file_id, "module_docstring");
        let line = string_node.start_position().row + 1;

        result.nodes.push(Node {
            id: doc_id.clone(),
            label: content.to_string(),
            kind: NodeKind::Rationale,
            source_file: Some(file_id.to_string()),
            source_location: Some(format!("L{line}")),
            community: None,
            metadata: std::collections::HashMap::new(),
        });

        result.edges.push((
            doc_id,
            file_id.to_string(),
            Edge {
                kind: EdgeKind::RationaleFor,
                confidence: Confidence::Extracted,
                confidence_score: 1.0,
                weight: 1.0,
                source_file: Some(file_id.to_string()),
                source_location: Some(format!("L{line}")),
            },
        ));
        break; // Only first docstring
    }
}

/// Extract docstrings from module, function, and class definitions.
/// Python docstrings are the first `expression_statement > string` in a body block.
fn extract_docstrings(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    // Module-level docstring: first expression_statement > string at root level
    extract_module_docstring(result, root, source, file_id);

    let defs = collect_nodes_of_kind(root, &["function_definition", "class_definition"]);

    for def in defs {
        let Some(name) = get_name(def, source) else {
            continue;
        };

        // Find body block
        let Some(body) = def.child_by_field_name("body") else {
            continue;
        };

        // First named child should be expression_statement containing a string
        let Some(first_stmt) = body.named_child(0) else {
            continue;
        };
        if first_stmt.kind() != "expression_statement" {
            continue;
        }

        let Some(string_node) = first_stmt.named_child(0) else {
            continue;
        };
        if string_node.kind() != "string" {
            continue;
        }

        let docstring = node_text(string_node, source);
        // Strip quotes and whitespace
        let content = docstring
            .trim_start_matches("\"\"\"")
            .trim_start_matches("'''")
            .trim_end_matches("\"\"\"")
            .trim_end_matches("'''")
            .trim_start_matches('"')
            .trim_start_matches('\'')
            .trim_end_matches('"')
            .trim_end_matches('\'')
            .trim();

        // Skip trivially short docstrings
        if content.len() < 20 {
            continue;
        }

        let parent_symbol_id = if has_ancestor_of_kind(def, &["class_definition"]) {
            // Method inside a class — find class name
            let mut parent = def.parent();
            let mut class_name = "";
            while let Some(p) = parent {
                if p.kind() == "class_definition" {
                    if let Some(cn) = get_name(p, source) {
                        class_name = cn;
                    }
                    break;
                }
                parent = p.parent();
            }
            if class_name.is_empty() {
                symbol_id(file_id, name)
            } else {
                symbol_id(file_id, &format!("{class_name}_{name}"))
            }
        } else {
            symbol_id(file_id, name)
        };

        let doc_id = symbol_id(file_id, &format!("{name}_docstring"));
        let line = string_node.start_position().row + 1;

        result.nodes.push(Node {
            id: doc_id.clone(),
            label: content.to_string(),
            kind: NodeKind::Rationale,
            source_file: Some(file_id.to_string()),
            source_location: Some(format!("L{line}")),
            community: None,
            metadata: std::collections::HashMap::new(),
        });

        result.edges.push((
            doc_id,
            parent_symbol_id,
            Edge {
                kind: EdgeKind::RationaleFor,
                confidence: Confidence::Extracted,
                confidence_score: 1.0,
                weight: 1.0,
                source_file: Some(file_id.to_string()),
                source_location: Some(format!("L{line}")),
            },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::Parser;

    fn parse_python(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_python::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_py")
    }

    #[test]
    fn test_extract_function() {
        let result = parse_python("def hello():\n    pass\n\ndef world():\n    pass");
        assert_eq!(result.nodes.len(), 2);
        assert!(result.nodes.iter().any(|n| n.label == "hello"));
    }

    #[test]
    fn test_extract_class() {
        let result = parse_python("class Foo:\n    def bar(self):\n        pass");
        // Class + scoped method (bar not duplicated as standalone)
        assert!(result.nodes.iter().any(|n| n.label == "Foo"));
        assert!(result.nodes.iter().any(|n| n.label == "bar"));
        // bar should only appear once (as scoped method, not standalone)
        let bar_count = result.nodes.iter().filter(|n| n.label == "bar").count();
        assert_eq!(bar_count, 1, "bar should not be duplicated");
    }

    #[test]
    fn test_extract_import() {
        let result = parse_python("import os\nfrom collections import OrderedDict");
        let import_edges: Vec<_> = result
            .edges
            .iter()
            .filter(|(_, _, e)| e.kind == EdgeKind::Imports || e.kind == EdgeKind::ImportsFrom)
            .collect();
        assert!(import_edges.len() >= 2);
    }

    #[test]
    fn test_extract_docstring() {
        let result = parse_python(
            "def parse(data):\n    \"\"\"Parse incoming data and validate the schema thoroughly.\"\"\"\n    pass",
        );
        let rationale_nodes: Vec<_> = result
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Rationale)
            .collect();
        assert_eq!(rationale_nodes.len(), 1);
        assert!(rationale_nodes[0].label.contains("Parse incoming data"));

        let rationale_edges: Vec<_> = result
            .edges
            .iter()
            .filter(|(_, _, e)| e.kind == EdgeKind::RationaleFor)
            .collect();
        assert_eq!(rationale_edges.len(), 1);
    }

    #[test]
    fn test_extract_short_docstring_skipped() {
        let result = parse_python("def foo():\n    \"\"\"Short.\"\"\"\n    pass");
        let rationale_nodes: Vec<_> = result
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Rationale)
            .collect();
        assert_eq!(rationale_nodes.len(), 0, "Docstrings < 20 chars should be skipped");
    }
}
