//! HCL/Terraform AST extractor — resource, data, variable, output, module blocks.
//!
//! AST exploration notes (tree-sitter-hcl 1.1):
//! - Root node:   `config_file` → contains a `body`
//! - `body`       → sequence of `block` and `attribute` nodes
//! - `block`      → children: `identifier` (block type), zero or more `string_lit`
//!                  (labels), `block_start`, `body`, `block_end`
//! - `string_lit` → children: `quoted_template_start`, `template_literal`,
//!                  `quoted_template_end`  (the bare text lives in `template_literal`)
//! - `attribute`  → children: `identifier` (key), `=`, `expression`
//!
//! Example block shape for `resource "aws_s3_bucket" "main" { ... }`:
//!   block
//!     identifier: "resource"
//!     string_lit: "aws_s3_bucket"
//!     string_lit: "main"
//!     block_start / body / block_end

use super::extractor::{collect_nodes_of_kind, node_text, symbol_id};
use super::{make_extracted_edge, make_symbol_node, ParseResult};
use crate::graph::EdgeKind;
use tree_sitter::Node as TsNode;

/// Extract symbols and relationships from an HCL/Terraform source file AST.
pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
    let mut result = ParseResult::default();
    extract_blocks(&mut result, root, source, file_id);
    result
}

// ── Block extraction ──────────────────────────────────────────────────────────

/// Walk every top-level `block` node and dispatch by block type identifier.
fn extract_blocks(result: &mut ParseResult, root: TsNode, source: &[u8], file_id: &str) {
    for block in collect_nodes_of_kind(root, &["block"]) {
        // Skip nested blocks (e.g. lifecycle {}, connection {}); we only want
        // direct children of the top-level body.
        if !is_top_level_block(block) {
            continue;
        }

        let block_type = match first_identifier(block, source) {
            Some(t) => t,
            None => continue,
        };

        match block_type {
            "resource" => handle_resource(result, block, source, file_id),
            "data" => handle_data(result, block, source, file_id),
            "variable" => handle_variable(result, block, source, file_id),
            "output" => handle_output(result, block, source, file_id),
            "module" => handle_module(result, block, source, file_id),
            _ => {} // terraform, locals, provider, etc. — skip for now
        }
    }
}

/// Returns true when the block's parent chain is: block → body → config_file
/// (i.e. a block that lives directly inside the top-level body).
fn is_top_level_block(block: TsNode) -> bool {
    // block → body → config_file
    let Some(parent) = block.parent() else { return false };
    let Some(grandparent) = parent.parent() else { return false };
    grandparent.kind() == "config_file"
}

// ── Per-type handlers ─────────────────────────────────────────────────────────

/// `resource "TYPE" "NAME" { … }` → label "TYPE.NAME"
fn handle_resource(result: &mut ParseResult, block: TsNode, source: &[u8], file_id: &str) {
    let labels = string_lit_values(block, source);
    if labels.len() < 2 {
        return;
    }
    let label = format!("{}.{}", labels[0], labels[1]);
    push_block_node(result, block, source, file_id, &label);
}

/// `data "TYPE" "NAME" { … }` → label "data.TYPE.NAME"
fn handle_data(result: &mut ParseResult, block: TsNode, source: &[u8], file_id: &str) {
    let labels = string_lit_values(block, source);
    if labels.len() < 2 {
        return;
    }
    let label = format!("data.{}.{}", labels[0], labels[1]);
    push_block_node(result, block, source, file_id, &label);
}

/// `variable "NAME" { … }` → label "var.NAME"
fn handle_variable(result: &mut ParseResult, block: TsNode, source: &[u8], file_id: &str) {
    let labels = string_lit_values(block, source);
    if labels.is_empty() {
        return;
    }
    let label = format!("var.{}", labels[0]);
    push_block_node(result, block, source, file_id, &label);
}

/// `output "NAME" { … }` → label "output.NAME"
fn handle_output(result: &mut ParseResult, block: TsNode, source: &[u8], file_id: &str) {
    let labels = string_lit_values(block, source);
    if labels.is_empty() {
        return;
    }
    let label = format!("output.{}", labels[0]);
    push_block_node(result, block, source, file_id, &label);
}

/// `module "NAME" { source = "PATH" }` → label "module.NAME" + Imports edge to
/// the `source` attribute value (if present).
fn handle_module(result: &mut ParseResult, block: TsNode, source: &[u8], file_id: &str) {
    let labels = string_lit_values(block, source);
    if labels.is_empty() {
        return;
    }
    let label = format!("module.{}", labels[0]);
    let node_id = push_block_node(result, block, source, file_id, &label);

    // Look for a `source = "..."` attribute inside the block body.
    if let Some(src_val) = find_attribute_value(block, source, "source") {
        if !src_val.is_empty() {
            let target_id = src_val
                .replace(['/', '.', '-'], "_")
                .replace("..", "__")
                .to_lowercase();
            result.edges.push((
                node_id,
                target_id,
                make_extracted_edge(EdgeKind::Imports, file_id),
            ));
        }
    }
}

// ── Shared helpers ────────────────────────────────────────────────────────────

/// Add a symbol node for the block and a Contains edge from the file node.
/// Returns the node id so callers can attach further edges.
fn push_block_node(
    result: &mut ParseResult,
    block: TsNode,
    _source: &[u8],
    file_id: &str,
    label: &str,
) -> String {
    let id = symbol_id(file_id, label);
    let line = block.start_position().row + 1;
    result.nodes.push(make_symbol_node(&id, label, file_id, line));
    result.edges.push((
        file_id.to_string(),
        id.clone(),
        make_extracted_edge(EdgeKind::Contains, file_id),
    ));
    id
}

/// Return the text of the first `identifier` child of `node`.
fn first_identifier<'a>(node: TsNode<'a>, source: &'a [u8]) -> Option<&'a str> {
    for i in 0..node.child_count() as u32 {
        if let Some(child) = node.child(i) {
            if child.kind() == "identifier" {
                let text = node_text(child, source);
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    None
}

/// Collect the bare string values (contents of `template_literal`) from every
/// `string_lit` child of `node`, in document order.
fn string_lit_values<'a>(node: TsNode<'a>, source: &'a [u8]) -> Vec<&'a str> {
    let mut values = Vec::new();
    for i in 0..node.child_count() as u32 {
        if let Some(child) = node.child(i) {
            if child.kind() == "string_lit" {
                if let Some(text) = extract_string_lit(child, source) {
                    values.push(text);
                }
            }
        }
    }
    values
}

/// Extract the inner text of a `string_lit` node by finding its
/// `template_literal` descendant (the actual string content, no quotes).
fn extract_string_lit<'a>(string_lit: TsNode<'a>, source: &'a [u8]) -> Option<&'a str> {
    for i in 0..string_lit.child_count() as u32 {
        if let Some(child) = string_lit.child(i) {
            if child.kind() == "template_literal" {
                let text = node_text(child, source);
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    None
}

/// Search the body of `block_node` for an `attribute` whose key matches `key`.
/// Returns the string value of that attribute if found and if it's a string literal.
fn find_attribute_value<'a>(
    block_node: TsNode<'a>,
    source: &'a [u8],
    key: &str,
) -> Option<&'a str> {
    // Find the body child of the block.
    let body = find_child_of_kind(block_node, "body")?;

    // Walk body's attribute children.
    for i in 0..body.child_count() as u32 {
        let Some(child) = body.child(i) else { continue };
        if child.kind() != "attribute" {
            continue;
        }
        // attribute → identifier (key) + expression
        let attr_key = find_child_of_kind(child, "identifier")
            .map(|n| node_text(n, source))
            .unwrap_or("");

        if attr_key != key {
            continue;
        }

        // expression → template_expr → quoted_template → template_literal
        // (for simple string assignments like `source = "./modules/vpc"`)
        return find_template_literal(child, source);
    }
    None
}

/// Return the first child of `node` that has the given `kind`.
fn find_child_of_kind<'a>(node: TsNode<'a>, kind: &str) -> Option<TsNode<'a>> {
    for i in 0..node.child_count() as u32 {
        if let Some(child) = node.child(i) {
            if child.kind() == kind {
                return Some(child);
            }
        }
    }
    None
}

/// Recursively search for the first `template_literal` node under `node` and
/// return its text (the unquoted string content).
fn find_template_literal<'a>(node: TsNode<'a>, source: &'a [u8]) -> Option<&'a str> {
    if node.kind() == "template_literal" {
        let text = node_text(node, source);
        if !text.is_empty() {
            return Some(text);
        }
    }
    for i in 0..node.child_count() as u32 {
        if let Some(child) = node.child(i) {
            if let Some(text) = find_template_literal(child, source) {
                return Some(text);
            }
        }
    }
    None
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::Parser;

    fn parse_hcl(source: &str) -> ParseResult {
        let mut parser = Parser::new();
        let lang: tree_sitter::Language = tree_sitter_hcl::LANGUAGE.into();
        parser.set_language(&lang).unwrap();
        let tree = parser.parse(source, None).unwrap();
        extract(tree.root_node(), source.as_bytes(), "test_hcl")
    }

    #[test]
    fn test_extract_resource() {
        let src = r#"
resource "aws_s3_bucket" "main" {
  bucket = "my-bucket"
}
"#;
        let result = parse_hcl(src);
        assert!(
            result.nodes.iter().any(|n| n.label == "aws_s3_bucket.main"),
            "expected node with label 'aws_s3_bucket.main', got: {:?}",
            result.nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        );
        assert!(
            result
                .edges
                .iter()
                .any(|(_, _, e)| e.kind == EdgeKind::Contains),
            "expected Contains edge from file to resource node"
        );
    }

    #[test]
    fn test_extract_variable() {
        let src = r#"
variable "region" {
  type    = string
  default = "us-east-1"
}
"#;
        let result = parse_hcl(src);
        assert!(
            result.nodes.iter().any(|n| n.label == "var.region"),
            "expected node with label 'var.region', got: {:?}",
            result.nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_extract_output() {
        let src = r#"
output "bucket_id" {
  value = aws_s3_bucket.main.id
}
"#;
        let result = parse_hcl(src);
        assert!(
            result.nodes.iter().any(|n| n.label == "output.bucket_id"),
            "expected node with label 'output.bucket_id', got: {:?}",
            result.nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_extract_module_with_import() {
        let src = r#"
module "vpc" {
  source = "./modules/vpc"
}
"#;
        let result = parse_hcl(src);
        assert!(
            result.nodes.iter().any(|n| n.label == "module.vpc"),
            "expected node with label 'module.vpc', got: {:?}",
            result.nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        );
        assert!(
            result
                .edges
                .iter()
                .any(|(_, _, e)| e.kind == EdgeKind::Imports),
            "expected Imports edge from module node to source path"
        );
    }

    #[test]
    fn test_extract_data_block() {
        let src = r#"
data "aws_ami" "latest" {
  most_recent = true
}
"#;
        let result = parse_hcl(src);
        assert!(
            result.nodes.iter().any(|n| n.label == "data.aws_ami.latest"),
            "expected node with label 'data.aws_ami.latest', got: {:?}",
            result.nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_no_panic_on_empty() {
        let result = parse_hcl("");
        assert!(result.nodes.is_empty());
        assert!(result.edges.is_empty());
    }
}
