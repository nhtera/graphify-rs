//! MCP server — stdio JSON-RPC server exposing graph query tools.
//!
//! Implements the Model Context Protocol over stdin/stdout with
//! Content-Length header framing (like LSP). Reads graph.json on
//! startup and responds to tool calls using existing query pipeline.
//! Uses tokio async IO so the server properly blocks on stdin when
//! spawned as a child process by Claude Code or other MCP hosts.

use crate::commands::serve_tools;
use crate::graph::KnowledgeGraph;
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// Arguments for the `serve` subcommand.
#[derive(clap::Args, Debug)]
pub struct ServeArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,
}

/// JSON-RPC 2.0 request.
#[derive(serde::Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: String,
    id: Option<serde_json::Value>,
    method: String,
    params: Option<serde_json::Value>,
}

/// JSON-RPC 2.0 response.
#[derive(serde::Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(serde::Serialize)]
struct JsonRpcError {
    code: i64,
    message: String,
}

/// Maximum MCP message size (10 MB) — prevents OOM from malicious Content-Length.
const MAX_MESSAGE_SIZE: usize = 10 * 1024 * 1024;

pub async fn run(args: ServeArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;
    tracing::info!("MCP server started ({} nodes, {} edges)", graph.node_count(), graph.edge_count());

    let stdin = tokio::io::stdin();
    let mut reader = BufReader::new(stdin);
    let mut stdout = tokio::io::stdout();

    loop {
        match read_message(&mut reader).await {
            Ok(Some(body)) => {
                let request: JsonRpcRequest = match serde_json::from_str(&body) {
                    Ok(r) => r,
                    Err(e) => {
                        tracing::debug!("MCP: JSON parse error: {e}");
                        continue;
                    }
                };

                // Notifications (no id) — don't send a response.
                if request.id.is_none() {
                    continue;
                }

                let response = dispatch(&graph, &request);
                write_response(&mut stdout, &response).await?;
            }
            Ok(None) => break, // EOF
            Err(e) => {
                tracing::warn!("Read error: {e}");
                break;
            }
        }
    }

    Ok(())
}

/// Read one MCP message: `Content-Length: N\r\n\r\n<body>`.
/// Skips blank lines and non-header lines until a valid Content-Length
/// header is found, then reads the separator and body.
async fn read_message(reader: &mut (impl AsyncBufReadExt + Unpin)) -> std::io::Result<Option<String>> {
    // Keep reading lines until we find a Content-Length header or hit EOF.
    let content_length: usize = loop {
        let mut header_line = String::new();
        let n = reader.read_line(&mut header_line).await?;
        if n == 0 {
            return Ok(None); // EOF
        }

        let trimmed = header_line.trim();

        // Skip blank lines (header separators, trailing newlines).
        if trimmed.is_empty() {
            continue;
        }

        // Try to parse Content-Length header.
        if let Some(len_str) = trimmed.strip_prefix("Content-Length:").or_else(|| trimmed.strip_prefix("content-length:")) {
            if let Ok(len) = len_str.trim().parse::<usize>() {
                break len;
            }
        }

        // Unknown header line — skip it silently.
        tracing::debug!("MCP: skipping non-header line: {:?}", trimmed);
    };

    if content_length == 0 {
        return Ok(None);
    }
    if content_length > MAX_MESSAGE_SIZE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Content-Length {content_length} exceeds {} MB limit", MAX_MESSAGE_SIZE / (1024 * 1024)),
        ));
    }

    // Read the blank separator line between headers and body.
    let mut sep = String::new();
    reader.read_line(&mut sep).await?;

    // Read exactly content_length bytes of the JSON body.
    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body).await?;

    String::from_utf8(body)
        .map(Some)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// Write one MCP message with Content-Length header.
async fn write_response(writer: &mut (impl AsyncWriteExt + Unpin), response: &JsonRpcResponse) -> std::io::Result<()> {
    let body = serde_json::to_string(response).unwrap_or_default();
    let msg = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
    writer.write_all(msg.as_bytes()).await?;
    writer.flush().await
}

/// Dispatch a JSON-RPC request to the appropriate handler.
fn dispatch(graph: &KnowledgeGraph, req: &JsonRpcRequest) -> JsonRpcResponse {
    match req.method.as_str() {
        "initialize" => {
            // Echo back the client's protocol version for compatibility.
            let client_version = req.params.as_ref()
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|v| v.as_str())
                .unwrap_or("2024-11-05");
            make_result(
                req.id.clone(),
                serde_json::json!({
                    "protocolVersion": client_version,
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "graphify-rs",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            )
        }
        "tools/list" => make_result(
            req.id.clone(),
            serde_json::json!({ "tools": serve_tools::tool_definitions() }),
        ),
        "tools/call" => {
            let params = req.params.as_ref();
            let tool_name = params
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let tool_args = params
                .and_then(|p| p.get("arguments"))
                .cloned()
                .unwrap_or(serde_json::json!({}));

            match serve_tools::dispatch_tool(graph, tool_name, &tool_args) {
                Ok(text) => make_result(
                    req.id.clone(),
                    serde_json::json!({
                        "content": [{ "type": "text", "text": text }]
                    }),
                ),
                Err(msg) => make_error(req.id.clone(), -32602, &msg),
            }
        }
        _ => make_error(req.id.clone(), -32601, &format!("Method not found: {}", req.method)),
    }
}

fn make_result(id: Option<serde_json::Value>, result: serde_json::Value) -> JsonRpcResponse {
    JsonRpcResponse { jsonrpc: "2.0", id, result: Some(result), error: None }
}

fn make_error(id: Option<serde_json::Value>, code: i64, message: &str) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(JsonRpcError { code, message: message.to_string() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_read_message_valid() {
        // {"test":"ok"} = 13 bytes
        let input = b"Content-Length: 13\r\n\r\n{\"test\":\"ok\"}";
        let mut cursor = std::io::Cursor::new(input.as_slice());
        let result = read_message(&mut cursor).await.unwrap();
        assert_eq!(result, Some("{\"test\":\"ok\"}".to_string()));
    }

    #[tokio::test]
    async fn test_read_message_eof() {
        let input = b"";
        let mut cursor = std::io::Cursor::new(input.as_slice());
        let result = read_message(&mut cursor).await.unwrap();
        assert_eq!(result, None);
    }

    #[test]
    fn test_dispatch_initialize() {
        let graph = KnowledgeGraph::new();
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(serde_json::json!(1)),
            method: "initialize".to_string(),
            params: None,
        };
        let resp = dispatch(&graph, &req);
        assert!(resp.result.is_some());
        assert!(resp.error.is_none());
        let result = resp.result.unwrap();
        assert_eq!(result["protocolVersion"], "2024-11-05");
    }

    #[test]
    fn test_dispatch_unknown_method() {
        let graph = KnowledgeGraph::new();
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(serde_json::json!(2)),
            method: "nonexistent".to_string(),
            params: None,
        };
        let resp = dispatch(&graph, &req);
        assert!(resp.error.is_some());
        assert_eq!(resp.error.unwrap().code, -32601);
    }
}
