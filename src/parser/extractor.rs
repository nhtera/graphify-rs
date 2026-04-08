//! Generic tree-sitter AST walking utilities shared by language extractors.

use tree_sitter::Node as TsNode;

/// Get the text content of a tree-sitter node from source bytes.
pub fn node_text<'a>(node: TsNode<'a>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// Find the first named child with a specific field name.
pub fn child_by_field<'a>(node: TsNode<'a>, field: &str) -> Option<TsNode<'a>> {
    node.child_by_field_name(field)
}

/// Get the name of a node from its "name" field child.
pub fn get_name<'a>(node: TsNode<'a>, source: &'a [u8]) -> Option<&'a str> {
    let name_node = child_by_field(node, "name")?;
    let text = node_text(name_node, source);
    if text.is_empty() { None } else { Some(text) }
}

/// Build a symbol ID: `{file_id}_{symbol_name}` (lowercase, sanitized).
pub fn symbol_id(file_id: &str, name: &str) -> String {
    format!(
        "{}_{}",
        file_id,
        name.replace([':', '<', '>', ' '], "_").to_lowercase()
    )
}

/// Check if a node has an ancestor of any of the given kinds (excluding the root).
/// Used to skip nested functions that are already handled by their parent extractor.
pub fn has_ancestor_of_kind(node: TsNode, ancestor_kinds: &[&str]) -> bool {
    let mut current = node.parent();
    while let Some(parent) = current {
        if ancestor_kinds.contains(&parent.kind()) {
            return true;
        }
        current = parent.parent();
    }
    false
}

/// Recursively collect all descendant nodes matching given kinds.
pub fn collect_nodes_of_kind<'a>(
    root: TsNode<'a>,
    kinds: &[&str],
) -> Vec<TsNode<'a>> {
    let mut result = Vec::new();
    let mut cursor = root.walk();
    collect_recursive(&mut cursor, kinds, &mut result);
    result
}

fn collect_recursive<'a>(
    cursor: &mut tree_sitter::TreeCursor<'a>,
    kinds: &[&str],
    result: &mut Vec<TsNode<'a>>,
) {
    let node = cursor.node();
    if kinds.contains(&node.kind()) {
        result.push(node);
    }
    if cursor.goto_first_child() {
        loop {
            collect_recursive(cursor, kinds, result);
            if !cursor.goto_next_sibling() {
                break;
            }
        }
        cursor.goto_parent();
    }
}
