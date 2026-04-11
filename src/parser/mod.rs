//! AST parsing via tree-sitter for multi-language symbol extraction.
//!
//! Extracts functions, classes, imports, and relationships from source code.
//! Supports 21 languages (30 extensions): Rust, Python, TypeScript/JS, Go, Java,
//! C/C++ (.c/.cpp/.cc/.cxx/.h/.hpp), Ruby, C#, Scala, PHP, Swift, Lua, Zig,
//! PowerShell, Elixir, Objective-C, Kotlin (.kt/.kts), Julia, HCL/Terraform, Dart.

pub mod c_cpp;
pub mod call_graph;
pub mod csharp;
pub mod dart;
pub mod elixir;
pub mod extractor;
pub mod go;
pub mod hcl;
pub mod java;
pub mod julia;
pub mod kotlin;
pub mod lua;
pub mod objc;
pub mod php;
pub mod powershell;
pub mod python;
pub mod ruby;
pub mod rust_lang;
pub mod scala;
pub mod swift;
pub mod tsconfig_paths;
pub mod typescript;
pub mod zig;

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
            ("cc", tree_sitter_cpp::LANGUAGE.into()),
            ("cxx", tree_sitter_cpp::LANGUAGE.into()),
            ("hpp", tree_sitter_cpp::LANGUAGE.into()),
            ("rb", tree_sitter_ruby::LANGUAGE.into()),
            ("cs", tree_sitter_c_sharp::LANGUAGE.into()),
            ("scala", tree_sitter_scala::LANGUAGE.into()),
            ("php", tree_sitter_php::LANGUAGE_PHP.into()),
            ("swift", tree_sitter_swift::LANGUAGE.into()),
            ("lua", tree_sitter_lua::LANGUAGE.into()),
            ("zig", tree_sitter_zig::LANGUAGE.into()),
            ("ps1", tree_sitter_powershell::LANGUAGE.into()),
            ("ex", tree_sitter_elixir::LANGUAGE.into()),
            ("exs", tree_sitter_elixir::LANGUAGE.into()),
            ("m", tree_sitter_objc::LANGUAGE.into()),
            ("mm", tree_sitter_objc::LANGUAGE.into()),
            ("kt", tree_sitter_kotlin_ng::LANGUAGE.into()),
            ("kts", tree_sitter_kotlin_ng::LANGUAGE.into()),
            ("jl", tree_sitter_julia::LANGUAGE.into()),
            ("tf", tree_sitter_hcl::LANGUAGE.into()),
            ("hcl", tree_sitter_hcl::LANGUAGE.into()),
            ("dart", tree_sitter_dart::LANGUAGE.into()),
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
    /// For TS/JS files, optionally resolves import path aliases via `aliases`.
    pub fn parse(
        &mut self,
        ext: &str,
        source: &[u8],
        file_id: &str,
        aliases: Option<&tsconfig_paths::PathAliasMap>,
    ) -> Option<ParseResult> {
        let (parser, _lang) = self.parsers.get_mut(ext)?;
        let tree = parser.parse(source, None)?;
        let root = tree.root_node();

        let result = match ext {
            "rs" => rust_lang::extract(root, source, file_id),
            "py" => python::extract(root, source, file_id),
            "ts" | "tsx" | "js" | "jsx" => typescript::extract(root, source, file_id, aliases),
            "go" => go::extract(root, source, file_id),
            "java" => java::extract(root, source, file_id),
            "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" => c_cpp::extract(root, source, file_id),
            "rb" => ruby::extract(root, source, file_id),
            "cs" => csharp::extract(root, source, file_id),
            "scala" => scala::extract(root, source, file_id),
            "php" => php::extract(root, source, file_id),
            "swift" => swift::extract(root, source, file_id),
            "lua" => lua::extract(root, source, file_id),
            "zig" => zig::extract(root, source, file_id),
            "ps1" => powershell::extract(root, source, file_id),
            "ex" | "exs" => elixir::extract(root, source, file_id),
            "m" | "mm" => objc::extract(root, source, file_id),
            "kt" | "kts" => kotlin::extract(root, source, file_id),
            "jl" => julia::extract(root, source, file_id),
            "tf" | "hcl" => hcl::extract(root, source, file_id),
            "dart" => dart::extract(root, source, file_id),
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
        weight: 1.0,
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
        // Original 7 languages (11 extensions)
        assert!(reg.supports("rs"));
        assert!(reg.supports("py"));
        assert!(reg.supports("ts"));
        assert!(reg.supports("go"));
        assert!(reg.supports("java"));
        assert!(reg.supports("c"));
        assert!(reg.supports("cpp"));
        // C++ aliases
        assert!(reg.supports("cc"));
        assert!(reg.supports("cxx"));
        assert!(reg.supports("hpp"));
        // New 10 languages (12 extensions)
        assert!(reg.supports("rb"));
        assert!(reg.supports("cs"));
        assert!(reg.supports("scala"));
        assert!(reg.supports("php"));
        assert!(reg.supports("swift"));
        assert!(reg.supports("lua"));
        assert!(reg.supports("zig"));
        assert!(reg.supports("ps1"));
        assert!(reg.supports("ex"));
        assert!(reg.supports("exs"));
        assert!(reg.supports("m"));
        assert!(reg.supports("mm"));
        assert!(reg.supports("kt"));
        assert!(reg.supports("kts"));
        assert!(reg.supports("jl"));
        // HCL/Terraform + Dart
        assert!(reg.supports("tf"));
        assert!(reg.supports("hcl"));
        assert!(reg.supports("dart"));
        // Not supported
        assert!(!reg.supports("haskell"));
    }

    #[test]
    fn test_unsupported_returns_none() {
        let mut reg = ParserRegistry::new();
        assert!(reg.parse("haskell", b"main = putStrLn \"hello\"", "file", None).is_none());
    }
}
