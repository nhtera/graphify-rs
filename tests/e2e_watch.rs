//! E2E tests for the Watch command — file watching with debounce + incremental rebuild.
//!
//! Tests spawn the watcher as a child process, modify files, read stdout via a
//! background reader thread, and assert correct behavior. Uses short debounce for speed.

mod common;

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Build a minimal project in a non-hidden subdirectory of the temp dir.
/// Uses a named subdirectory to avoid macOS tempdir dot-prefix issues with
/// hidden-directory filtering in both build discovery and watch events.
fn setup_project(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let root = dir.path().join("project");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("main.rs"),
        "pub fn greet() -> &'static str { \"hello\" }\n",
    )
    .unwrap();
    root
}

/// Spawn the watcher process with short debounce.
/// Unsets LLM API keys so tests always hit the no-LLM code path.
fn spawn_watcher(
    root: &std::path::Path,
    output: &std::path::Path,
    debounce_ms: u64,
) -> std::process::Child {
    Command::new(assert_cmd::cargo::cargo_bin(common::bin_name()))
        .arg("watch")
        .arg(root)
        .arg("-o")
        .arg(output)
        .arg("--debounce-ms")
        .arg(debounce_ms.to_string())
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
        .env_remove("OPENAI_API_KEY")
        .env_remove("LLM_PROVIDER")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn watcher")
}

/// Shared output collector — a background thread reads lines from stdout.
struct OutputCollector {
    lines: Arc<Mutex<Vec<String>>>,
    _handle: std::thread::JoinHandle<()>,
}

impl OutputCollector {
    fn new(stdout: std::process::ChildStdout) -> Self {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let lines_clone = Arc::clone(&lines);

        let handle = std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        lines_clone.lock().unwrap().push(l);
                    }
                    Err(_) => break,
                }
            }
        });

        Self {
            lines,
            _handle: handle,
        }
    }

    /// Wait until a line containing `needle` appears, or timeout.
    fn wait_for(&self, needle: &str, timeout: Duration) -> bool {
        let start = std::time::Instant::now();
        loop {
            if start.elapsed() > timeout {
                return false;
            }
            {
                let lines = self.lines.lock().unwrap();
                if lines.iter().any(|l| l.contains(needle)) {
                    return true;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Get all collected lines as a single string.
    fn output(&self) -> String {
        self.lines.lock().unwrap().join("\n")
    }

    /// Count occurrences of a substring across all lines.
    fn count_occurrences(&self, needle: &str) -> usize {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.contains(needle))
            .count()
    }
}

#[test]
fn test_watch_starts_without_error() {
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    let output = dir.path().join("graph_out");

    let mut child = spawn_watcher(&root, &output, 100);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    let found = collector.wait_for("Watching", Duration::from_secs(5));
    child.kill().ok();
    child.wait().ok();

    assert!(found, "Watcher should print 'Watching' message");
}

#[test]
fn test_watch_detects_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    let output = dir.path().join("graph_out");

    let mut child = spawn_watcher(&root, &output, 100);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    assert!(
        collector.wait_for("Watching", Duration::from_secs(5)),
        "Watcher should start"
    );

    // Create a new file (sleep allows FSEvents to fully register watcher).
    std::thread::sleep(Duration::from_secs(1));
    std::fs::write(root.join("helper.py"), "def helper(): pass\n").unwrap();

    let found = collector.wait_for("Rebuilt graph", Duration::from_secs(10));
    child.kill().ok();
    child.wait().ok();

    assert!(found, "Should detect new file and rebuild");
    let out = collector.output();
    assert!(out.contains("Detected:"), "Should print detection message");
}

#[test]
fn test_watch_detects_modified_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    let output = dir.path().join("graph_out");

    // Build graph first so watcher knows about existing files.
    let build_output = Command::new(assert_cmd::cargo::cargo_bin(common::bin_name()))
        .arg("build")
        .arg(&root)
        .arg("-o")
        .arg(&output)
        .output()
        .expect("build should succeed");
    assert!(
        build_output.status.success(),
        "Build failed: {}",
        String::from_utf8_lossy(&build_output.stderr)
    );
    assert!(
        output.join("graph.json").exists(),
        "graph.json should exist after build"
    );

    let mut child = spawn_watcher(&root, &output, 100);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    assert!(collector.wait_for("Watching", Duration::from_secs(5)));

    // Modify existing file.
    std::thread::sleep(Duration::from_secs(1));
    std::fs::write(
        root.join("main.rs"),
        "pub fn greet() -> &'static str { \"hi\" }\npub fn farewell() {}\n",
    )
    .unwrap();

    let found = collector.wait_for("Rebuilt graph", Duration::from_secs(10));
    child.kill().ok();
    child.wait().ok();

    assert!(found, "Should detect modified file and rebuild");
    let out = collector.output();
    assert!(
        out.contains("Detected:") && out.contains("modified"),
        "Should print 'Detected: modified', got:\n{out}"
    );
}

#[test]
fn test_watch_detects_deleted_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    // Add a second file to delete.
    std::fs::write(root.join("extra.py"), "x = 1\n").unwrap();
    let output = dir.path().join("graph_out");

    // Build graph first so watcher knows about existing files.
    let build_output = Command::new(assert_cmd::cargo::cargo_bin(common::bin_name()))
        .arg("build")
        .arg(&root)
        .arg("-o")
        .arg(&output)
        .output()
        .expect("build should succeed");
    assert!(
        build_output.status.success(),
        "Build failed: {}",
        String::from_utf8_lossy(&build_output.stderr)
    );
    assert!(
        output.join("graph.json").exists(),
        "graph.json should exist after build"
    );

    let mut child = spawn_watcher(&root, &output, 100);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    assert!(collector.wait_for("Watching", Duration::from_secs(5)));

    // Delete the extra file.
    std::thread::sleep(Duration::from_secs(1));
    std::fs::remove_file(root.join("extra.py")).unwrap();

    let found = collector.wait_for("Rebuilt graph", Duration::from_secs(10));
    child.kill().ok();
    child.wait().ok();

    assert!(found, "Should detect deleted file and rebuild");
    let out = collector.output();
    assert!(
        out.contains("Detected:") && out.contains("deleted"),
        "Should print 'Detected: deleted', got:\n{out}"
    );
}

#[test]
fn test_watch_debounce() {
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    let output = dir.path().join("graph_out");

    // Use longer debounce to ensure batching.
    let mut child = spawn_watcher(&root, &output, 500);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    assert!(collector.wait_for("Watching", Duration::from_secs(5)));

    // Rapid writes within debounce window.
    std::thread::sleep(Duration::from_secs(1));
    for i in 0..5 {
        std::fs::write(root.join("main.rs"), format!("pub fn v{i}() {{}}\n")).unwrap();
        std::thread::sleep(Duration::from_millis(30));
    }

    // Wait for rebuild to complete.
    assert!(
        collector.wait_for("Rebuilt graph", Duration::from_secs(10)),
        "Should trigger at least one rebuild"
    );

    // Brief extra wait to ensure no additional spurious rebuilds.
    std::thread::sleep(Duration::from_millis(1000));

    child.kill().ok();
    child.wait().ok();

    // Debounce means rapid writes should produce few rebuilds (ideally 1).
    let rebuild_count = collector.count_occurrences("Rebuilt graph");
    assert!(
        rebuild_count <= 2,
        "Debounce should batch rapid writes (got {rebuild_count} rebuilds)"
    );
}

#[test]
fn test_watch_code_only_fast_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    let output = dir.path().join("graph_out");

    let mut child = spawn_watcher(&root, &output, 100);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    assert!(collector.wait_for("Watching", Duration::from_secs(5)));

    // Create a non-code file (markdown).
    std::thread::sleep(Duration::from_secs(1));
    std::fs::write(root.join("notes.md"), "# Notes\nSome notes here.\n").unwrap();

    let found = collector.wait_for("Non-code change", Duration::from_secs(10));
    child.kill().ok();
    child.wait().ok();

    assert!(found, "Should print non-code change advisory");

    // Verify needs_update flag was written.
    let flag_path = output.join("needs_update");
    assert!(
        flag_path.exists(),
        "needs_update flag should exist after non-code change"
    );
}

#[test]
fn test_watch_code_change_triggers_rebuild() {
    // Code change should trigger full rebuild (graph saved) without needs_update flag.
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    let output = dir.path().join("graph_out");

    let mut child = spawn_watcher(&root, &output, 100);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    assert!(collector.wait_for("Watching", Duration::from_secs(5)));

    // Create a code file.
    std::thread::sleep(Duration::from_secs(1));
    std::fs::write(root.join("util.py"), "def util(): pass\n").unwrap();

    let found = collector.wait_for("Rebuilt graph", Duration::from_secs(10));
    child.kill().ok();
    child.wait().ok();

    assert!(found, "Code change should trigger rebuild");
    assert!(
        output.join("graph.json").exists(),
        "graph.json should exist after code-triggered rebuild"
    );
}

#[test]
fn test_watch_non_code_only_skips_rebuild() {
    // Non-code-only changes should NOT print "Rebuilt graph", just the advisory.
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    let output = dir.path().join("graph_out");

    let mut child = spawn_watcher(&root, &output, 100);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    assert!(collector.wait_for("Watching", Duration::from_secs(5)));

    // Create only non-code files.
    std::thread::sleep(Duration::from_secs(1));
    std::fs::write(root.join("readme.md"), "# Readme\n").unwrap();

    let found = collector.wait_for("Non-code change", Duration::from_secs(10));
    // Give brief time for any potential rebuild message.
    std::thread::sleep(Duration::from_millis(500));

    child.kill().ok();
    child.wait().ok();

    assert!(found, "Should print non-code advisory");
    // Non-code-only batch should NOT rebuild.
    let out = collector.output();
    assert!(
        !out.contains("Rebuilt graph"),
        "Non-code-only changes should NOT trigger rebuild, got:\n{out}"
    );
}

#[test]
fn test_watch_custom_debounce_ms() {
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    let output = dir.path().join("graph_out");

    // Use custom debounce of 200ms.
    let mut child = spawn_watcher(&root, &output, 200);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    // Should start successfully with custom debounce.
    let found = collector.wait_for("Watching", Duration::from_secs(5));
    child.kill().ok();
    child.wait().ok();

    assert!(found, "Watcher should start with custom debounce-ms");
}

#[test]
fn test_watch_ignores_output_dir() {
    let dir = tempfile::tempdir().unwrap();
    let root = setup_project(&dir);
    let output = root.join("graphify-out");
    std::fs::create_dir_all(&output).unwrap();

    let mut child = spawn_watcher(&root, &output, 100);
    let stdout = child.stdout.take().unwrap();
    let collector = OutputCollector::new(stdout);

    assert!(collector.wait_for("Watching", Duration::from_secs(5)));

    // Write a file inside the output directory — should be ignored.
    std::thread::sleep(Duration::from_secs(1));
    std::fs::write(output.join("test.json"), "{}\n").unwrap();

    // Wait briefly — should NOT trigger rebuild for output dir file.
    std::thread::sleep(Duration::from_secs(2));

    // Now write a real file to trigger a rebuild (proves watcher is alive).
    std::fs::write(root.join("new_file.py"), "x = 1\n").unwrap();
    let found = collector.wait_for("Rebuilt graph", Duration::from_secs(10));
    child.kill().ok();
    child.wait().ok();

    assert!(found, "Watcher should detect real changes outside output dir");
    let out = collector.output();
    assert!(
        !out.contains("test.json"),
        "Should NOT detect changes in output directory"
    );
}
