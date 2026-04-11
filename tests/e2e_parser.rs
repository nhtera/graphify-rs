//! E2E tests for AST parsing — validates tree-sitter extraction across languages.

mod common;

use graphify_rs::graph::{EdgeKind, KnowledgeGraph};
use graphify_rs::parser::ParserRegistry;

/// Helper: parse source code and return the parse result.
fn parse(ext: &str, source: &str, file_id: &str) -> graphify_rs::parser::ParseResult {
    let mut reg = ParserRegistry::new();
    reg.parse(ext, source.as_bytes(), file_id, None)
        .expect("should parse supported extension")
}

// --- Rust ---

#[test]
fn test_parse_rust_functions() {
    let source = r#"
use std::collections::HashMap;

struct Config {
    name: String,
}

trait Validator {
    fn validate(&self) -> bool;
}

impl Validator for Config {
    fn validate(&self) -> bool {
        !self.name.is_empty()
    }
}

fn parse_args() -> Config {
    Config { name: "test".to_string() }
}
"#;
    let result = parse("rs", source, "config_rs");

    // Should extract: Config (struct), Validator (trait), parse_args (fn), validate (impl method)
    assert!(result.nodes.iter().any(|n| n.label == "Config"), "expected Config struct");
    assert!(result.nodes.iter().any(|n| n.label == "Validator"), "expected Validator trait");
    assert!(result.nodes.iter().any(|n| n.label == "parse_args"), "expected parse_args fn");
    assert!(result.nodes.iter().any(|n| n.label == "validate"), "expected validate method");

    // Should have Contains edges (file→fn, file→struct, file→trait)
    let contains: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Contains).collect();
    assert!(!contains.is_empty(), "expected Contains edges");

    // Should have Imports edge from use statement
    let imports: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Imports).collect();
    assert!(!imports.is_empty(), "expected Imports edge from use");

    // Should have Implements edge (Config implements Validator)
    let impls: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Implements).collect();
    assert!(!impls.is_empty(), "expected Implements edge");
}

// --- Python ---

#[test]
fn test_parse_python_functions() {
    let source = r#"
import os
from collections import OrderedDict

class Animal:
    def speak(self):
        pass

class Dog(Animal):
    def speak(self):
        return "woof"

def main():
    d = Dog()
    d.speak()
"#;
    let result = parse("py", source, "animals_py");

    assert!(result.nodes.iter().any(|n| n.label == "Animal"), "expected Animal class");
    assert!(result.nodes.iter().any(|n| n.label == "Dog"), "expected Dog class");
    assert!(result.nodes.iter().any(|n| n.label == "main"), "expected main function");

    // Imports
    let imports: Vec<_> = result.edges.iter().filter(|(_, _, e)| {
        e.kind == EdgeKind::Imports || e.kind == EdgeKind::ImportsFrom
    }).collect();
    assert!(imports.len() >= 2, "expected >= 2 import edges");

    // Extends (Dog extends Animal)
    let extends: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Extends).collect();
    assert!(!extends.is_empty(), "expected Extends edge for Dog(Animal)");
}

// --- TypeScript ---

#[test]
fn test_parse_typescript_functions() {
    let source = r#"
import { Router } from 'express';

interface Handler {
    handle(): void;
}

class AppController {
    start() {
        console.log("started");
    }
}

function greet(name: string): string {
    return `Hello ${name}`;
}

const add = (a: number, b: number) => a + b;
"#;
    let result = parse("ts", source, "app_ts");

    assert!(result.nodes.iter().any(|n| n.label == "Handler"), "expected Handler interface");
    assert!(result.nodes.iter().any(|n| n.label == "AppController"), "expected AppController class");
    assert!(result.nodes.iter().any(|n| n.label == "greet"), "expected greet function");
    assert!(result.nodes.iter().any(|n| n.label == "add"), "expected add arrow function");

    // Import from express
    let imports: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Imports).collect();
    assert!(!imports.is_empty(), "expected import edge");
}

// --- Go ---

#[test]
fn test_parse_go_functions() {
    let source = r#"
package main

import "fmt"

type Server struct {
    port int
}

func NewServer() *Server {
    return &Server{port: 8080}
}

func (s *Server) Start() {
    fmt.Println("starting")
}
"#;
    let result = parse("go", source, "server_go");

    assert!(result.nodes.iter().any(|n| n.label == "Server"), "expected Server type");
    assert!(result.nodes.iter().any(|n| n.label == "NewServer"), "expected NewServer func");
    assert!(result.nodes.iter().any(|n| n.label == "Start"), "expected Start method");

    let imports: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Imports).collect();
    assert!(!imports.is_empty(), "expected import edge for fmt");
}

// --- Java ---

#[test]
fn test_parse_java_classes() {
    let source = r#"
import java.util.List;

public class UserService {
    public void createUser(String name) {
        System.out.println(name);
    }

    public List<String> getUsers() {
        return null;
    }
}
"#;
    let result = parse("java", source, "userservice_java");

    assert!(result.nodes.iter().any(|n| n.label == "UserService"), "expected UserService class");
    assert!(result.nodes.iter().any(|n| n.label == "createUser"), "expected createUser method");
    assert!(result.nodes.iter().any(|n| n.label == "getUsers"), "expected getUsers method");

    let imports: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Imports).collect();
    assert!(!imports.is_empty(), "expected import edge");
}

// --- Import extraction across languages ---

#[test]
fn test_parse_import_extraction() {
    // Rust use
    let rs = parse("rs", "use std::io::Read;", "file_rs");
    assert!(rs.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));

    // Python import
    let py = parse("py", "import os\nfrom sys import argv", "file_py");
    let py_imports: Vec<_> = py.edges.iter().filter(|(_, _, e)| {
        e.kind == EdgeKind::Imports || e.kind == EdgeKind::ImportsFrom
    }).collect();
    assert!(py_imports.len() >= 2);

    // Go import
    let go = parse("go", "package main\nimport \"fmt\"", "file_go");
    assert!(go.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));

    // C include
    let c = parse("c", "#include <stdio.h>\nint main() { return 0; }", "file_c");
    assert!(c.edges.iter().any(|(_, _, e)| e.kind == EdgeKind::Imports));
}

// --- Call graph (basic — intra-file call detection is future work) ---

#[test]
fn test_parse_call_graph() {
    // Call graph extraction is a future enhancement.
    // For now, verify that the parser doesn't crash on code with function calls.
    let source = "fn caller() { callee(); }\nfn callee() {}";
    let result = parse("rs", source, "calls_rs");
    // Both functions should be extracted as nodes
    assert!(result.nodes.iter().any(|n| n.label == "caller"));
    assert!(result.nodes.iter().any(|n| n.label == "callee"));
    // Call edges are future work — no assertion on Calls edges yet
}

// --- Docstring extraction (basic — future enhancement) ---

#[test]
fn test_parse_docstring_extraction() {
    // Docstring/comment extraction is future work.
    // Verify parser handles documented code without errors.
    let source = r#"
/// This is a documented function.
/// It does important things.
fn documented() {}
"#;
    let result = parse("rs", source, "doc_rs");
    assert!(result.nodes.iter().any(|n| n.label == "documented"));
}

// --- Kotlin ---

#[test]
fn test_parse_kotlin_classes_and_functions() {
    let source = r#"
package com.example

import kotlin.collections.mutableListOf

interface Greetable {
    fun greet(): String
}

open class Person(val name: String) : Greetable {
    override fun greet(): String = "Hello, $name"
}

class Developer(name: String, val language: String) : Person(name) {
    override fun greet(): String = "Hello, I'm $name and I code in $language"

    fun code() {
        println("Coding in $language...")
    }
}

object AppConfig {
    val version = "1.0"
    fun getVersion(): String = version
}

fun main() {
    val dev = Developer("Alice", "Kotlin")
    println(dev.greet())
}
"#;
    let result = parse("kt", source, "sample_kt");

    // Classes, interfaces, objects
    assert!(result.nodes.iter().any(|n| n.label == "Greetable"), "expected Greetable interface");
    assert!(result.nodes.iter().any(|n| n.label == "Person"), "expected Person class");
    assert!(result.nodes.iter().any(|n| n.label == "Developer"), "expected Developer class");
    assert!(result.nodes.iter().any(|n| n.label == "AppConfig"), "expected AppConfig object");

    // Functions
    assert!(result.nodes.iter().any(|n| n.label == "main"), "expected main function");
    assert!(result.nodes.iter().any(|n| n.label == "code"), "expected code method");
    assert!(result.nodes.iter().any(|n| n.label == "getVersion"), "expected getVersion method");

    // Imports
    let imports: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Imports).collect();
    assert!(!imports.is_empty(), "expected import edge");

    // Contains edges
    let contains: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Contains).collect();
    assert!(contains.len() >= 5, "expected Contains edges for all symbols");

    // Extends edges (Developer extends Person, Person extends Greetable)
    let extends: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Extends).collect();
    assert!(!extends.is_empty(), "expected Extends edges for inheritance");
}

#[test]
fn test_parse_kotlin_kts_extension() {
    let source = "fun build() { println(\"building\") }";
    let result = parse("kts", source, "build_kts");
    assert!(result.nodes.iter().any(|n| n.label == "build"), "expected build function from .kts");
}

// --- Cross-file import resolution ---

#[test]
fn test_cross_file_import_resolution() {
    use graphify_rs::parser::call_graph;

    let mut graph = KnowledgeGraph::new();

    // Simulate two parsed files: models.py with a class, and app.py importing from models
    let models_file = graphify_rs::graph::Node {
        id: "models_py".to_string(),
        label: "models.py".to_string(),
        kind: graphify_rs::graph::NodeKind::Code,
        source_file: Some("models.py".to_string()),
        source_location: None,
        community: None,
        metadata: std::collections::HashMap::new(),
    };
    graph.add_node(models_file);

    let user_class = graphify_rs::graph::Node {
        id: "models_py_user".to_string(),
        label: "User".to_string(),
        kind: graphify_rs::graph::NodeKind::Code,
        source_file: Some("models_py".to_string()),
        source_location: Some("L5".to_string()),
        community: None,
        metadata: std::collections::HashMap::new(),
    };
    graph.add_node(user_class);

    let app_file = graphify_rs::graph::Node {
        id: "app_py".to_string(),
        label: "app.py".to_string(),
        kind: graphify_rs::graph::NodeKind::Code,
        source_file: Some("app.py".to_string()),
        source_location: None,
        community: None,
        metadata: std::collections::HashMap::new(),
    };
    graph.add_node(app_file);

    // app.py imports from models (ImportsFrom edge)
    // The import target "models" needs a stub node so the edge can be added to the graph.
    let models_stub = graphify_rs::graph::Node {
        id: "models".to_string(),
        label: "models".to_string(),
        kind: graphify_rs::graph::NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: std::collections::HashMap::new(),
    };
    graph.add_node(models_stub);

    graph.add_edge(
        "app_py",
        "models",
        graphify_rs::graph::Edge {
            kind: EdgeKind::ImportsFrom,
            confidence: graphify_rs::graph::Confidence::Extracted,
            confidence_score: 1.0,
            weight: 1.0,
            source_file: Some("app_py".to_string()),
            source_location: None,
        },
    );

    let tmp = std::env::temp_dir();
    let edges_added = call_graph::resolve_cross_file_imports(&mut graph, &tmp, &[]);

    assert!(edges_added >= 1, "expected at least 1 cross-file edge, got {edges_added}");

    // Verify ImportsFrom edge was created from app_py → models_py
    let dep_edges: Vec<_> = graph
        .edges()
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::ImportsFrom)
        .map(|(s, t, _)| (s.to_string(), t.to_string()))
        .collect();
    assert!(
        dep_edges.iter().any(|(s, t)| s == "app_py" && t == "models_py"),
        "expected ImportsFrom edge from app_py to models_py, got: {dep_edges:?}"
    );
}

// --- JavaScript (.js) via TypeScript parser ---

#[test]
fn test_parse_javascript_via_typescript_parser() {
    let source = r#"
import { Router } from './router';
import { AuthService } from './auth';

// NOTE: Main application entry point
class App {
    constructor() {
        this.router = new Router();
        this.auth = new AuthService();
    }

    start(port) {
        console.log(`Server listening on port ${port}`);
    }

    handleRequest(req, res) {
        if (!this.auth.verify(req.token)) {
            return res.status(401).send('Unauthorized');
        }
        return this.router.dispatch(req, res);
    }
}

function createApp() {
    const app = new App();
    app.start(3000);
    return app;
}

export { App, createApp };
"#;
    let result = parse("js", source, "app_js");

    // Should extract class and functions
    assert!(result.nodes.iter().any(|n| n.label == "App"), "expected App class");
    assert!(result.nodes.iter().any(|n| n.label == "createApp"), "expected createApp function");

    // Should extract imports
    let imports: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Imports).collect();
    assert!(!imports.is_empty(), "expected import edges for .js file");

    // Should have Contains edges
    let contains: Vec<_> = result.edges.iter().filter(|(_, _, e)| e.kind == EdgeKind::Contains).collect();
    assert!(!contains.is_empty(), "expected Contains edges for .js file");
}

#[test]
fn test_js_extension_supported_in_registry() {
    let reg = ParserRegistry::new();
    assert!(reg.supports("js"), ".js extension must be supported");
    assert!(reg.supports("jsx"), ".jsx extension must be supported");
}

// --- Unsupported language ---

#[test]
fn test_parse_unsupported_language() {
    let mut reg = ParserRegistry::new();
    let result = reg.parse("haskell", b"main = putStrLn \"hello\"", "haskell_file", None);
    assert!(result.is_none(), "unsupported extension should return None");
}

// --- Empty file ---

#[test]
fn test_parse_empty_file() {
    let result = parse("rs", "", "empty_rs");
    assert!(result.nodes.is_empty(), "empty file should produce no nodes");
    assert!(result.edges.is_empty(), "empty file should produce no edges");
}

// --- Syntax error resilience ---

#[test]
fn test_parse_syntax_error_resilience() {
    // Malformed Rust code — tree-sitter is error-tolerant
    let source = "fn valid() {}\nfn broken( { invalid syntax }\nfn also_valid() {}";
    let result = parse("rs", source, "broken_rs");
    // Should still extract at least some valid functions (error recovery is best-effort)
    assert!(
        !result.nodes.is_empty(),
        "error-tolerant parser should produce partial results"
    );
    assert!(result.nodes.iter().any(|n| n.label == "valid"), "valid fn should be extracted");
    // Note: `also_valid` may or may not be recovered depending on grammar error recovery
}

// --- Full pipeline: parse → graph ---

#[test]
fn test_parse_produces_edges() {
    let mut graph = KnowledgeGraph::new();
    let mut reg = ParserRegistry::new();

    // Add file nodes
    let file_node = graphify_rs::graph::Node {
        id: "main_rs".to_string(),
        label: "main.rs".to_string(),
        kind: graphify_rs::graph::NodeKind::Code,
        source_file: Some("main.rs".to_string()),
        source_location: None,
        community: None,
        metadata: std::collections::HashMap::new(),
    };
    graph.add_node(file_node);

    // Parse and add to graph
    let source = "fn main() {}\nfn helper() {}";
    if let Some(parse_result) = reg.parse("rs", source.as_bytes(), "main_rs", None) {
        for node in parse_result.nodes {
            graph.add_node(node);
        }
        for (from, to, edge) in parse_result.edges {
            graph.add_edge(&from, &to, edge);
        }
    }

    // Graph should have file node + symbol nodes + edges
    assert!(graph.node_count() >= 3, "expected file + 2 functions");
    assert!(graph.edge_count() >= 2, "expected Contains edges");
}

// --- Rationale / docstring extraction ---

#[test]
fn test_python_docstring_produces_rationale_node() {
    let source = r#"def process(data):
    """Process data through validation pipeline."""
    pass
"#;
    let result = parse("py", source, "process_py");
    let rationale_nodes: Vec<_> = result
        .nodes
        .iter()
        .filter(|n| n.kind == graphify_rs::graph::NodeKind::Rationale)
        .collect();
    assert!(
        !rationale_nodes.is_empty(),
        "Python docstring should produce Rationale node"
    );
    assert!(
        rationale_nodes[0].label.contains("Process data"),
        "Rationale label should contain docstring text, got: {}",
        rationale_nodes[0].label
    );
}

#[test]
fn test_rationale_node_connects_via_rationale_for_edge() {
    let source = r#"def validate(input):
    """Validate input against the schema rules."""
    return True
"#;
    let result = parse("py", source, "validate_py");

    let rationale_edges: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == graphify_rs::graph::EdgeKind::RationaleFor)
        .collect();
    assert!(
        !rationale_edges.is_empty(),
        "Docstring should produce RationaleFor edge"
    );
    // Edge should connect rationale node to its parent function
    let (from, to, edge) = &rationale_edges[0];
    assert!(
        from.contains("doc") || to.contains("validate"),
        "RationaleFor edge should connect docstring to function"
    );
    assert_eq!(edge.confidence, graphify_rs::graph::Confidence::Extracted);
}

#[test]
fn test_rationale_node_kind_is_rationale() {
    let source = r#"class Config:
    """Configuration manager for the application."""
    pass
"#;
    let result = parse("py", source, "config_py");
    let rationale_nodes: Vec<_> = result
        .nodes
        .iter()
        .filter(|n| n.kind == graphify_rs::graph::NodeKind::Rationale)
        .collect();
    assert!(
        !rationale_nodes.is_empty(),
        "Class docstring should produce Rationale node"
    );
    assert_eq!(rationale_nodes[0].kind, graphify_rs::graph::NodeKind::Rationale);
}
