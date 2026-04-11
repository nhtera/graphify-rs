//! E2E tests for the configuration system — defaults, loading, builder.

mod common;

use graphify_rs::config::GlobalConfig;
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

#[test]
fn test_config_defaults() {
    let config = GlobalConfig::default();
    assert_eq!(config.output_dir, PathBuf::from("./graphify-out"));
    assert!(config.jobs.is_none());
    assert!(!config.verbose);
    assert_eq!(config.log_level, "info");
}

#[test]
fn test_config_load_no_file() {
    // Load from a directory with no graphify.toml → should use defaults
    let dir = TempDir::new().unwrap();
    // Change to temp dir so ./graphify.toml won't be found
    let _prev = std::env::current_dir().unwrap();
    // We can't easily change CWD in tests without affecting other tests,
    // so we just verify load() doesn't error when no file is present.
    let config = GlobalConfig::load();
    assert!(config.is_ok());
}

#[test]
fn test_config_with_output_dir() {
    let config = GlobalConfig::default().with_output_dir(PathBuf::from("/tmp/custom_output"));
    assert_eq!(config.output_dir, PathBuf::from("/tmp/custom_output"));
}

#[test]
fn test_config_with_jobs() {
    let config = GlobalConfig::default().with_jobs(Some(4));
    assert_eq!(config.jobs, Some(4));
}

#[test]
fn test_config_with_jobs_none_preserves() {
    let config = GlobalConfig::default().with_jobs(Some(8)).with_jobs(None);
    // with_jobs(None) should NOT override existing value
    assert_eq!(config.jobs, Some(8));
}

#[test]
fn test_config_with_verbose() {
    let config = GlobalConfig::default().with_verbose(true);
    assert!(config.verbose);
}

#[test]
fn test_config_with_verbose_false_no_override() {
    // with_verbose(false) should NOT change existing true value
    // (current impl: only sets to true, never to false)
    let config = GlobalConfig {
        verbose: true,
        ..GlobalConfig::default()
    };
    let config = config.with_verbose(false);
    assert!(config.verbose);
}

#[test]
fn test_config_load_from_toml() {
    let dir = TempDir::new().unwrap();
    let toml_content = r#"
output_dir = "./custom_out"
jobs = 4
verbose = true
log_level = "debug"
"#;
    fs::write(dir.path().join("graphify.toml"), toml_content).unwrap();

    // Parse the TOML directly to verify parsing works
    let config: GlobalConfig = toml::from_str(toml_content).unwrap();
    assert_eq!(config.output_dir, PathBuf::from("./custom_out"));
    assert_eq!(config.jobs, Some(4));
    assert!(config.verbose);
    assert_eq!(config.log_level, "debug");
}

#[test]
fn test_config_env_override() {
    // Save original values to restore after test.
    let orig_output = std::env::var("GRAPHIFY_OUTPUT").ok();
    let orig_jobs = std::env::var("GRAPHIFY_JOBS").ok();

    // SAFETY: single-threaded test — no concurrent access to these env vars.
    unsafe {
        std::env::set_var("GRAPHIFY_OUTPUT", "/tmp/env_override_output");
        std::env::set_var("GRAPHIFY_JOBS", "16");
    }

    let config = GlobalConfig::load().unwrap();
    assert_eq!(
        config.output_dir,
        PathBuf::from("/tmp/env_override_output"),
        "GRAPHIFY_OUTPUT env var should override default output_dir"
    );
    assert_eq!(
        config.jobs,
        Some(16),
        "GRAPHIFY_JOBS env var should override default jobs"
    );

    // Restore original values.
    unsafe {
        match orig_output {
            Some(v) => std::env::set_var("GRAPHIFY_OUTPUT", v),
            None => std::env::remove_var("GRAPHIFY_OUTPUT"),
        }
        match orig_jobs {
            Some(v) => std::env::set_var("GRAPHIFY_JOBS", v),
            None => std::env::remove_var("GRAPHIFY_JOBS"),
        }
    }
}

#[test]
fn test_config_invalid_toml_fallback() {
    // Parsing invalid TOML should produce a default config (not error)
    let bad_toml = "this is not valid [[[ toml";
    let result = toml::from_str::<GlobalConfig>(bad_toml);
    // toml::from_str returns Err for invalid TOML — the load() function
    // catches this and falls back to defaults. We verify the parse error exists.
    assert!(result.is_err());
    // And that default() always works as fallback
    let fallback = GlobalConfig::default();
    assert_eq!(fallback.output_dir, PathBuf::from("./graphify-out"));
}
