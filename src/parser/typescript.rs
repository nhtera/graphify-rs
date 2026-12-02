//! TypeScript/JavaScript AST extractor — functions, classes, interfaces, imports, exports.

use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::{EdgeKind, Node, NodeKind};
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from a TypeScript/JavaScript source file AST.
/// Import specifiers are emitted raw (see [`JS_MODULE_PREFIX`]).
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();

    extract_functions(&mut result, root, source, file_id);
    extract_classes(&mut result, root, source, file_id);
    extract_interfaces(&mut result, root, source, file_id);
    extract_imports(&mut result, root, source, file_id);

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

/// Prefix marking an import target as a raw JS/TS module specifier.
/// Resolution to a file happens later in
/// [`super::module_resolution::JsModuleResolver`], which knows the importer's
/// path, the repo's file list, tsconfig `paths`/`baseUrl` and workspace packages.
pub const JS_MODULE_PREFIX: &str = "jsmod:";

/// Collect module specifiers from `import … from`, `export … from`,
/// `import x = require(…)`, dynamic `import(…)` and `require(…)`, and emit
/// one `Imports` edge per specifier: `file_id → "jsmod:<specifier>"`.
fn extract_imports(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    let mut push = |spec_node: TsNode| {
        let Some(spec) = string_literal(spec_node, source) else {
            return;
        };
        let mut edge = make_extracted_edge(EdgeKind::Imports, file_id);
        edge.source_location = Some(format!("L{}", spec_node.start_position().row + 1));
        result
            .edges
            .push((file_id.to_string(), format!("{JS_MODULE_PREFIX}{spec}"), edge));
    };

    let kinds = [
        "import_statement",
        "export_statement",
        "import_require_clause",
        "call_expression",
    ];
    for node in collect_nodes_of_kind(root, &kinds) {
        match node.kind() {
            "import_statement" | "export_statement" | "import_require_clause" => {
                if let Some(src) = node.child_by_field_name("source") {
                    push(src);
                }
            }
            _ => {
                // Dynamic import('x') or require('x') with a literal argument.
                let Some(func) = node.child_by_field_name("function") else {
                    continue;
                };
                let is_import = func.kind() == "import";
                let is_require =
                    func.kind() == "identifier" && node_text(func, source) == "require";
                if !(is_import || is_require) {
                    continue;
                }
                if let Some(first) = node
                    .child_by_field_name("arguments")
                    .and_then(|args| args.named_child(0))
                {
                    push(first);
                }
            }
        }
    }
}

/// Text of a string literal node without quotes. Template strings are
/// accepted only without `${…}` substitutions.
fn string_literal(node: TsNode, source: &[u8]) -> Option<String> {
    match node.kind() {
        "string" => {}
        // Template text is a named `string_fragment` child; only `${…}`
        // substitutions make the specifier dynamic.
        "template_string"
            if !(0..node.named_child_count())
                .filter_map(|i| node.named_child(i as u32))
                .any(|c| c.kind() == "template_substitution") => {}
        _ => return None,
    }
    let raw = node_text(node, source);
    let spec = raw.trim_matches(|c| c == '\'' || c == '"' || c == '`');
    (!spec.is_empty()).then(|| spec.to_string())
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
        extract(tree.root_node(), source.as_bytes(), "test_ts")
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

    fn import_targets(source: &str) -> Vec<String> {
        parse_ts(source)
            .edges
            .into_iter()
            .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
            .map(|(_, t, _)| t)
            .collect()
    }

    #[test]
    fn test_extract_import() {
        assert_eq!(import_targets("import { foo } from './bar';"), vec!["jsmod:./bar"]);
    }

    #[test]
    fn test_extract_import_keeps_raw_specifier() {
        // Aliases and packages are resolved later, not mangled here.
        assert_eq!(
            import_targets("import { Button } from '@/components/Button';\nimport React from 'react';"),
            vec!["jsmod:@/components/Button", "jsmod:react"]
        );
    }

    #[test]
    fn test_extract_reexports_dynamic_and_require() {
        let src = r#"
export * from './x';
export { a } from "../b/c.js";
export const local = 1;
async function f() { await import('./y'); }
const z = require('./z');
import fs = require('fs');
const notStatic = require(name);
"#;
        let mut targets = import_targets(src);
        targets.sort();
        assert_eq!(
            targets,
            vec!["jsmod:../b/c.js", "jsmod:./x", "jsmod:./y", "jsmod:./z", "jsmod:fs"]
        );
    }

    #[test]
    fn test_template_literal_specifiers() {
        let src = "async function f() {\n  await import(`./t1`);\n  require(`./t2`);\n  await import(`./t/${name}`);\n}\n";
        let mut targets = import_targets(src);
        targets.sort();
        assert_eq!(targets, vec!["jsmod:./t1", "jsmod:./t2"]);
    }

    #[test]
    fn test_import_edge_has_line() {
        let result = parse_ts("\n\nimport a from './a';");
        let (_, _, edge) = result
            .edges
            .iter()
            .find(|(_, _, e)| e.kind == EdgeKind::Imports)
            .unwrap();
        assert_eq!(edge.source_location.as_deref(), Some("L3"));
    }
}
