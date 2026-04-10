# Contributing to graphify-rs

Thank you for your interest in contributing! This guide will help you set up your development environment and understand the workflow.

## Prerequisites

- **Rust:** Install from [rustup.rs](https://rustup.rs/) (minimum 1.70)
- **Git:** For cloning and version control
- **Optional:** 
  - `cargo-watch` for development (`cargo install cargo-watch`)
  - `cargo-criterion` for benchmarking
  - `yt-dlp` for video/audio feature (`pip install yt-dlp`)
  - `whisper` for transcription (`pip install openai-whisper` or `brew install openai-whisper`)

## Getting Started

### 1. Clone and Setup

```bash
git clone https://github.com/nhtera/graphify-rs.git
cd graphify-rs

# Install dependencies and build
cargo build

# Run tests to verify setup
cargo test
```

### 2. Understanding the Project

Before diving in, familiarize yourself with:
- **[README.md](../README.md)** — Quick overview and usage
- **[SPEC (v1.0).md](./SPEC%20(v1.0).md)** — Project vision and design principles
- **[system-architecture.md](./system-architecture.md)** — Architecture and pipeline details
- **[codebase-summary.md](./codebase-summary.md)** — Detailed module breakdown

### 3. Set Up Development Tools

```bash
# Format code before commits
cargo fmt

# Run linter
cargo clippy --release

# Watch for changes (run tests on save)
cargo watch -x test

# Run specific test with output
cargo test test_name -- --nocapture

# Build with video/audio support
cargo build --features video
```

### 4. Feature Flags

graphify-rs supports optional feature flags for extended functionality:

#### Video/Audio Transcription

Enable local video and audio file transcription:

```bash
# Build with video support
cargo build --features video

# Test with video feature enabled
cargo test --lib --features video
```

**Requirements:**
- `whisper` — Installed via `pip install openai-whisper` (required for transcription)
- `yt-dlp` — Installed via `pip install yt-dlp` (optional, for downloading remote videos)

**Configuration:**
- `GRAPHIFY_WHISPER_MODEL` — Model size: `tiny`, `base`, `small`, `medium`, `large` (default: `base`)
- `GRAPHIFY_WHISPER_PROMPT` — Optional domain-specific hint for transcription
- `GRAPHIFY_WHISPER_LANG` — Language code (default: `en`, e.g., `es`, `fr`, `de`)

**Usage:**
```bash
# Transcribe videos in a project (requires --features video)
GRAPHIFY_WHISPER_MODEL=small graphify-rs build . --features video
```

Without the binaries installed, the feature builds but videos are logged as skipped with helpful error messages.

## Development Workflow

### Finding Issues

Look for issues labeled:
- `good-first-issue` — Great for newcomers
- `help-wanted` — Community contributions welcome
- `enhancement` — Feature requests
- `bug` — Bug reports

### Making Changes

1. **Create a branch** from `main`:
   ```bash
   git checkout -b feature/your-feature-name
   ```

2. **Make your changes** following the code standards (see below)

3. **Test thoroughly**:
   ```bash
   # Run full test suite
   cargo test
   
   # Run specific module
   cargo test --test e2e_build
   
   # Run with logging
   RUST_LOG=debug cargo test -- --nocapture
   ```

4. **Format and lint**:
   ```bash
   cargo fmt
   cargo clippy --release
   ```

5. **Commit with clear message**:
   ```bash
   git commit -m "feat: add support for Haskell parsing"
   ```

   Use conventional commits:
   - `feat:` — New feature
   - `fix:` — Bug fix
   - `docs:` — Documentation
   - `refactor:` — Code restructuring
   - `test:` — Test additions/changes
   - `chore:` — Build, deps, tooling

### Submitting a Pull Request

1. **Push your branch**:
   ```bash
   git push origin feature/your-feature-name
   ```

2. **Open a PR** with:
   - Clear title: "Add Kotlin parser support"
   - Description of changes and why
   - Reference related issues: "Fixes #123"
   - Test results: "All tests passing (443/443)"

3. **Respond to review feedback** and update as needed

4. **Merge** once approved

## Code Standards

### Module Organization

- **Keep files under 200 lines** — Split into smaller, focused modules
- **Use kebab-case** for file names: `build-discovery.rs`, `llm-extraction.rs`
- **Organize by feature** — Related functionality in subdirectories

### Naming Conventions

```rust
// Types & structs: PascalCase
pub struct KnowledgeGraph { }
pub enum ExtractionMode { }

// Functions & variables: snake_case
pub fn build_graph(path: &str) -> Result<KnowledgeGraph> { }
let mut node_count = 0;

// Constants: UPPER_SNAKE_CASE
const DEFAULT_JOBS: usize = 4;
```

### Code Style

- Use `rustfmt` (via `cargo fmt`)
- Follow `clippy` recommendations (via `cargo clippy`)
- Prefer descriptive names over comments
- Add doc comments for public APIs:

```rust
/// Builds a knowledge graph from a directory.
///
/// # Arguments
/// * `path` — Root directory to analyze
/// * `config` — Configuration (jobs, output directory, etc.)
///
/// # Returns
/// A KnowledgeGraph with parsed entities and relationships.
///
/// # Errors
/// Returns GraphifyError if path is invalid or I/O fails.
pub fn build_graph(path: &str, config: &GlobalConfig) -> Result<KnowledgeGraph> {
    // ...
}
```

### Error Handling

- Use `thiserror` for application errors
- Use `anyhow` for internal error chains
- Always provide context with errors:

```rust
// Good
return Err(GraphifyError::ConfigNotFound(
    format!("Expected config at {}", path)
))?;

// Avoid
return Err("config not found".into())?;
```

### Testing

- **Unit tests** inline with code:
  ```rust
  #[cfg(test)]
  mod tests {
      use super::*;

      #[test]
      fn test_parse_rust_file() {
          let result = parse_rust("fn main() {}");
          assert!(result.is_ok());
      }
  }
  ```

- **E2E tests** in `tests/e2e_*.rs` with fixtures
- **Fixtures** in `tests/fixtures/` for sample projects
- **Coverage:** Target > 80% on new code
- **No mocks** — Use real data and actual I/O where possible

### Documentation

- **Update docs** when changing features
- **Add comments** for complex algorithms
- **Link to related code** with file paths
- **Keep README.md in sync** with CLI commands

## Performance Considerations

- **Memory:** Target < 150MB for 10k-node graphs
- **Speed:** Aim for < 30 seconds on 1000 files
- **Parallelism:** Use Rayon for file processing, keep clustering single-threaded
- **Caching:** Leverage incremental builds and content hashing

## Adding a New Language Parser

graphify-rs uses tree-sitter for AST parsing. Here's how to add a new language (e.g., Haskell):

1. **Add tree-sitter dependency** in `Cargo.toml`:
   ```toml
   tree-sitter-haskell = "0.23"
   ```

2. **Create parser module** at `src/parser/haskell.rs`:
   ```rust
   //! Haskell AST extractor — functions, types, imports.

   use super::extractor::{collect_nodes_of_kind, get_name, node_text, symbol_id};
   use super::{make_extracted_edge, make_symbol_node, ParseResult};
   use crate::graph::EdgeKind;
   use tree_sitter::Node as TsNode;

   pub fn extract(root: TsNode, source: &[u8], file_id: &str) -> ParseResult {
       let mut result = ParseResult::default();
       // Extract functions, types, imports...
       // See src/parser/julia.rs or src/parser/go.rs for patterns
       result
   }
   ```

3. **Register in `src/parser/mod.rs`**:
   ```rust
   pub mod haskell;  // Add module declaration
   
   // In ParserRegistry::new(), add to langs vec:
   ("hs", tree_sitter_haskell::LANGUAGE.into()),
   
   // In parse() match, add:
   "hs" => haskell::extract(root, source, file_id),
   ```

4. **Add file extension** to build discovery in `src/commands/build_discovery.rs`:
   ```rust
   "hs" => FileKind::Code,
   ```

5. **Add tests** — both unit tests in the module and E2E tests:
   ```rust
   #[cfg(test)]
   mod tests {
       use super::*;
       use tree_sitter::Parser;

       fn parse_haskell(source: &str) -> ParseResult {
           let mut parser = Parser::new();
           let lang: tree_sitter::Language = tree_sitter_haskell::LANGUAGE.into();
           parser.set_language(&lang).unwrap();
           let tree = parser.parse(source, None).unwrap();
           extract(tree.root_node(), source.as_bytes(), "test_hs")
       }

       #[test]
       fn test_extract_function() {
           let result = parse_haskell("greet name = putStrLn name");
           assert!(result.nodes.iter().any(|n| n.label == "greet"));
       }
   }
   ```

6. **Update language count** in `src/parser/mod.rs` doc comment and docs.

## Debugging Tips

### Enable Debug Logging

```bash
# All modules
RUST_LOG=debug cargo run -- build .

# Specific module
RUST_LOG=graphify_rs::parser=debug cargo run -- build .

# Verbose output
RUST_LOG=trace cargo test -- --nocapture
```

### Use Debug Assertions

```rust
// Only in debug builds
debug_assert_eq!(node_count, expected_count);

// Always checked
assert_eq!(node_count, expected_count);
```

### Test with Real Data

```bash
# Build graph from this repo
cargo run -- build . -o test-graph.json

# Query it
cargo run -- query search "function" -g test-graph.json

# Generate report
cargo run -- report -g test-graph.json
```

## Common Tasks

### Running a Specific Test

```bash
# By name
cargo test test_build_discovery

# By module
cargo test e2e_build::

# With output
cargo test test_name -- --nocapture --test-threads=1
```

### Profiling Memory Usage

```bash
# Build with debug info
cargo build

# Run with valgrind (Linux)
valgrind --leak-check=full ./target/debug/graphify-rs build .
```

### Benchmarking Performance

```bash
# Use cargo-criterion
cargo install cargo-criterion

# Run benchmarks
cargo criterion
```

## Getting Help

- **Questions?** Open a discussion or issue
- **Stuck?** Check existing issues and PRs
- **Found a bug?** Open an issue with reproduction steps
- **Have an idea?** Start a discussion before implementing

## Code Review Checklist

Before submitting a PR, ensure:

- [ ] All tests pass (`cargo test`)
- [ ] Code formatted (`cargo fmt`)
- [ ] No clippy warnings (`cargo clippy --release`)
- [ ] Documentation updated (README, comments, docs/)
- [ ] Commit messages follow conventions
- [ ] Changes follow code standards (naming, module size)
- [ ] No sensitive data committed (.env, API keys)
- [ ] Performance impact considered (memory, speed)

## License

By contributing, you agree that your contributions will be licensed under the same license as the project (MIT).

---

**Thank you for contributing! 🎉**
