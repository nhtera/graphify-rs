//! Shared test helpers and fixture paths for E2E tests.

use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Path to the fixtures directory.
pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Path to sample_project fixture.
pub fn sample_project_dir() -> PathBuf {
    fixtures_dir().join("sample_project")
}

/// Path to pre-built sample graph JSON.
pub fn sample_graph_path() -> PathBuf {
    fixtures_dir().join("sample_graph.json")
}

/// Path to test config TOML.
pub fn sample_config_path() -> PathBuf {
    fixtures_dir().join("graphify.toml")
}

/// Create a temp dir with a minimal project structure for build tests.
/// Returns the root path of the created project.
pub fn create_temp_project(dir: &TempDir) -> PathBuf {
    let root = dir.path().to_path_buf();
    fs::write(root.join("main.py"), "def hello():\n    print('hi')\n").unwrap();
    fs::write(
        root.join("lib.rs"),
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n",
    )
    .unwrap();
    fs::write(root.join("README.md"), "# Test Project\n").unwrap();
    root
}

/// Create a temp project with sensitive files to verify filtering.
pub fn create_temp_project_with_sensitive(dir: &TempDir) -> PathBuf {
    let root = create_temp_project(dir);
    fs::write(root.join(".env"), "SECRET_KEY=abc123\n").unwrap();
    fs::write(
        root.join("id_rsa"),
        "-----BEGIN RSA PRIVATE KEY-----\n",
    )
    .unwrap();
    fs::write(root.join("server.pem"), "cert\n").unwrap();
    root
}

/// Name of the binary under test.
pub fn bin_name() -> &'static str {
    "graphify-rs"
}
