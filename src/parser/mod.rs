//! AST parsing via tree-sitter for multi-language symbol extraction.
//!
//! Extracts functions, classes, imports, and relationships from source code.
//! Supports Rust, Python, TypeScript/JS, Go, Java, C/C++.

pub mod c_cpp;
pub mod extractor;
pub mod go;
pub mod java;
pub mod python;
pub mod rust_lang;
pub mod typescript;

use crate::graph::{Confidence, Edge, EdgeKind, Node, NodeKind};
use std::collections::HashMap;
use tree_sitter::{Language, Parser};

/// Result of parsing a single source file — extracted symbols and relationships.
#[derive(Debug, Default)]
pub struct ParseResult {
    /// Symbol nodes extracted from the AST (functions, classes, etc.).
    pub nodes: Vec<Node>,
    /// Relationships found: (from_id, to_id, edge).
    pub edges: Vec<(String, String, Edge)>,
}

/// Registry of tree-sitter parsers, one per supported language.
/// Create once and reuse; each parser owns its language grammar.
pub struct ParserRegistry {
    parsers: HashMap<&'static str, (Parser, Language)>,
}

impl Default for ParserRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ParserRegistry {
    /// Initialize parsers for all supported languages.
    pub fn new() -> Self {
        let mut parsers = HashMap::new();

        let langs: Vec<(&str, Language)> = vec![
            ("rs", tree_sitter_rust::LANGUAGE.into()),
            ("py", tree_sitter_python::LANGUAGE.into()),
            ("ts", tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
            ("tsx", tree_sitter_typescript::LANGUAGE_TSX.into()),
            ("js", tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
            ("jsx", tree_sitter_typescript::LANGUAGE_TSX.into()),
            ("go", tree_sitter_go::LANGUAGE.into()),
            ("java", tree_sitter_java::LANGUAGE.into()),
            ("c", tree_sitter_c::LANGUAGE.into()),
            ("h", tree_sitter_c::LANGUAGE.into()),
            ("cpp", tree_sitter_cpp::LANGUAGE.into()),
        ];

        for (ext, lang) in langs {
            let mut parser = Parser::new();
            parser
                .set_language(&lang)
                .expect("tree-sitter language version mismatch");
            parsers.insert(ext, (parser, lang));
        }

        Self { parsers }
    }

    /// Parse source code and extract symbols + edges.
    /// Returns `None` for unsupported file extensions.
    pub fn parse(&mut self, ext: &str, source: &[u8], file_id: &str) -> Option<ParseResult> {
        let (parser, _lang) = self.parsers.get_mut(ext)?;
        let tree = parser.parse(source, None)?;
        let root = tree.root_node();

        let result = match ext {
            "rs" => rust_lang::extract(root, source, file_id),
            "py" => python::extract(root, source, file_id),
            "ts" | "tsx" | "js" | "jsx" => typescript::extract(root, source, file_id),
            "go" => go::extract(root, source, file_id),
            "java" => java::extract(root, source, file_id),
            "c" | "h" | "cpp" => c_cpp::extract(root, source, file_id),
            _ => return None,
        };

        Some(result)
    }

    /// Check if a file extension is supported for parsing.
    pub fn supports(&self, ext: &str) -> bool {
        self.parsers.contains_key(ext)
    }
}

/// Helper: create a Code node for an extracted symbol.
pub fn make_symbol_node(id: &str, label: &str, source_file: &str, line: usize) -> Node {
    Node {
        id: id.to_string(),
        label: label.to_string(),
        kind: NodeKind::Code,
        source_file: Some(source_file.to_string()),
        source_location: Some(format!("L{line}")),
        community: None,
        metadata: HashMap::new(),
    }
}

/// Helper: create an Extracted-confidence edge.
pub fn make_extracted_edge(kind: EdgeKind, source_file: &str) -> Edge {
    Edge {
        kind,
        confidence: Confidence::Extracted,
        confidence_score: 1.0,
        source_file: Some(source_file.to_string()),
        source_location: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_registry_creation() {
        let reg = ParserRegistry::new();
        assert!(reg.supports("rs"));
        assert!(reg.supports("py"));
        assert!(reg.supports("ts"));
        assert!(reg.supports("go"));
        assert!(reg.supports("java"));
        assert!(reg.supports("c"));
        assert!(reg.supports("cpp"));
        assert!(!reg.supports("rb"));
    }

    #[test]
    fn test_unsupported_returns_none() {
        let mut reg = ParserRegistry::new();
        assert!(reg.parse("rb", b"def foo; end", "file").is_none());
    }
}
