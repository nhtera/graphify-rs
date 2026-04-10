//! Video/audio transcription via external CLI tools (yt-dlp + whisper).
//!
//! Requires `yt-dlp` and `whisper` binaries on PATH.
//! Enabled via `--features video` cargo feature flag.
//! Transcripts are cached — re-runs skip already transcribed files.

use crate::report::god_nodes::GodNode;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Video/audio file extensions supported for transcription.
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "webm", "mkv", "avi", "m4v", // Video
    "mp3", "wav", "m4a", "ogg", // Audio
];

/// Check if a string looks like a URL (http/https).
pub fn is_url(path: &str) -> bool {
    path.starts_with("http://") || path.starts_with("https://")
}

/// Check if a file extension is a video/audio format.
pub fn is_video_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| VIDEO_EXTENSIONS.contains(&ext))
}

/// Download audio from a URL using yt-dlp.
///
/// Caches by SHA1 prefix of the URL. Returns path to downloaded audio file.
/// Requires `yt-dlp` binary on PATH.
pub fn download_audio(url: &str, output_dir: &Path) -> anyhow::Result<PathBuf> {
    // Check yt-dlp availability.
    if !is_command_available("yt-dlp") {
        anyhow::bail!(
            "yt-dlp not found on PATH. Install it: https://github.com/yt-dlp/yt-dlp"
        );
    }

    std::fs::create_dir_all(output_dir)?;

    // Cache key: SHA1 prefix of URL.
    let hash = sha256_short(url);
    let output_template = output_dir.join(format!("{hash}.%(ext)s"));

    // Check if already downloaded (any file starting with the hash).
    if let Some(existing) = find_cached_file(output_dir, &hash) {
        tracing::info!("Using cached audio: {}", existing.display());
        return Ok(existing);
    }

    tracing::info!("Downloading audio from: {url}");
    let status = Command::new("yt-dlp")
        .args([
            "-x",                    // Extract audio only
            "--audio-format", "wav", // Convert to WAV for whisper
            "-o",
            &output_template.to_string_lossy(),
            url,
        ])
        .status()?;

    if !status.success() {
        anyhow::bail!("yt-dlp failed with exit code: {:?}", status.code());
    }

    // Find the output file (yt-dlp fills in the extension).
    find_cached_file(output_dir, &hash)
        .ok_or_else(|| anyhow::anyhow!("yt-dlp completed but output file not found"))
}

/// Transcribe a video/audio file using whisper CLI.
///
/// Returns path to the generated .txt transcript.
/// Skips if transcript already exists (caching).
pub fn transcribe(
    audio_path: &Path,
    output_dir: &Path,
    model: &str,
    prompt: Option<&str>,
    language: Option<&str>,
) -> anyhow::Result<PathBuf> {
    // Check whisper availability.
    if !is_command_available("whisper") {
        anyhow::bail!(
            "whisper not found on PATH. Install it: pip install openai-whisper"
        );
    }

    std::fs::create_dir_all(output_dir)?;

    // Output filename: same stem as input + .txt
    let stem = audio_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("transcript");
    let transcript_path = output_dir.join(format!("{stem}.txt"));

    // Cache: skip if transcript already exists.
    if transcript_path.exists() {
        let content = std::fs::read_to_string(&transcript_path).unwrap_or_default();
        if !content.trim().is_empty() {
            tracing::info!("Using cached transcript: {}", transcript_path.display());
            return Ok(transcript_path);
        }
    }

    tracing::info!(
        "Transcribing: {} (model: {model})",
        audio_path.display()
    );

    let mut args = vec![
        audio_path.to_string_lossy().to_string(),
        "--model".to_string(),
        model.to_string(),
        "--output_format".to_string(),
        "txt".to_string(),
        "--output_dir".to_string(),
        output_dir.to_string_lossy().to_string(),
    ];

    if let Some(p) = prompt {
        args.push("--initial_prompt".to_string());
        args.push(p.to_string());
    }

    if let Some(lang) = language {
        args.push("--language".to_string());
        args.push(lang.to_string());
    }

    let output = Command::new("whisper")
        .args(&args)
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("whisper failed: {stderr}");
    }

    if !transcript_path.exists() {
        anyhow::bail!(
            "whisper completed but transcript not found at {}",
            transcript_path.display()
        );
    }

    tracing::info!("Transcript saved: {}", transcript_path.display());
    Ok(transcript_path)
}

/// Transcribe all video/audio files in batch.
///
/// Returns list of transcript paths (successfully transcribed files only).
pub fn transcribe_all(
    files: &[PathBuf],
    output_dir: &Path,
    model: &str,
    prompt: Option<&str>,
    language: Option<&str>,
) -> Vec<PathBuf> {
    let transcript_dir = output_dir.join("transcripts");
    let mut transcripts = Vec::new();

    for path in files {
        match transcribe(path, &transcript_dir, model, prompt, language) {
            Ok(transcript) => transcripts.push(transcript),
            Err(e) => {
                tracing::warn!("Failed to transcribe {}: {e}", path.display());
                eprintln!("warning: skipping {}: {e}", path.display());
            }
        }
    }

    transcripts
}

/// Build a domain-aware Whisper prompt from god node labels.
///
/// Provides Whisper with domain vocabulary hints so it can better recognize
/// technical terms mentioned in video/audio content.
pub fn build_whisper_prompt(god_nodes: &[GodNode]) -> String {
    if god_nodes.is_empty() {
        return String::new();
    }

    let labels: Vec<&str> = god_nodes
        .iter()
        .take(10)
        .map(|gn| gn.label.as_str())
        .collect();

    format!(
        "This content discusses: {}.",
        labels.join(", ")
    )
}

/// Check if a command is available on PATH (cross-platform).
fn is_command_available(cmd: &str) -> bool {
    #[cfg(unix)]
    {
        Command::new("which")
            .arg(cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(windows)]
    {
        Command::new("where")
            .arg(cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(any(unix, windows)))]
    {
        // Fallback: try running the command with --version.
        Command::new(cmd)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

/// Short SHA256 hash of a string (first 12 hex chars).
fn sha256_short(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let result = hasher.finalize();
    result[..6]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect() // 6 bytes = 12 hex chars
}

/// Find a cached file in a directory by hash prefix.
fn find_cached_file(dir: &Path, hash_prefix: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.find_map(|entry| {
        let entry = entry.ok()?;
        let name = entry.file_name();
        let name_str = name.to_str()?;
        if name_str.starts_with(hash_prefix) {
            Some(entry.path())
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_url() {
        assert!(is_url("https://youtube.com/watch?v=abc"));
        assert!(is_url("http://example.com/video.mp4"));
        assert!(!is_url("video.mp4"));
        assert!(!is_url("/path/to/file.wav"));
    }

    #[test]
    fn test_is_video_file() {
        assert!(is_video_file(Path::new("lecture.mp4")));
        assert!(is_video_file(Path::new("podcast.mp3")));
        assert!(is_video_file(Path::new("recording.wav")));
        assert!(is_video_file(Path::new("talk.webm")));
        assert!(is_video_file(Path::new("demo.m4a")));
        assert!(!is_video_file(Path::new("code.rs")));
        assert!(!is_video_file(Path::new("doc.pdf")));
    }

    #[test]
    fn test_sha256_short() {
        let hash = sha256_short("https://youtube.com/watch?v=abc");
        assert_eq!(hash.len(), 12);
        // Deterministic.
        assert_eq!(hash, sha256_short("https://youtube.com/watch?v=abc"));
        // Different input → different hash.
        assert_ne!(hash, sha256_short("https://youtube.com/watch?v=xyz"));
    }

    #[test]
    fn test_build_whisper_prompt_empty() {
        assert_eq!(build_whisper_prompt(&[]), "");
    }

    #[test]
    fn test_build_whisper_prompt_with_nodes() {
        let nodes = vec![
            GodNode {
                id: "a".into(),
                label: "KnowledgeGraph".into(),
                degree: 10,
                betweenness: 5.0,
                score: 0.9,
                community: None,
            },
            GodNode {
                id: "b".into(),
                label: "Parser".into(),
                degree: 8,
                betweenness: 3.0,
                score: 0.7,
                community: None,
            },
        ];
        let prompt = build_whisper_prompt(&nodes);
        assert!(prompt.contains("KnowledgeGraph"));
        assert!(prompt.contains("Parser"));
        assert!(prompt.starts_with("This content discusses:"));
    }
}
