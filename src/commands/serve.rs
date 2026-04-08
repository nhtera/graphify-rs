//! MCP server — stdio JSON-RPC server exposing graph query tools.
//!
//! Implements the Model Context Protocol over stdin/stdout with
//! Content-Length header framing (like LSP). Reads graph.json on
//! startup and responds to tool calls using existing query pipeline.

use crate::commands::serve_tools;
use crate::graph::KnowledgeGraph;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

/// Arguments for the `serve` subcommand.
#[derive(clap::Args, Debug)]
pub struct ServeArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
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

    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let stdout = io::stdout();
    let mut writer = stdout.lock();

    loop {
        match read_message(&mut reader) {
            Ok(Some(body)) => {
                let request: JsonRpcRequest = match serde_json::from_str(&body) {
                    Ok(r) => r,
                    Err(e) => {
                        write_response(&mut writer, &make_error(None, -32700, &format!("Parse error: {e}")))?;
                        continue;
                    }
                };

                // Notifications (no id) — don't send a response.
                if request.id.is_none() {
                    continue;
                }

                let response = dispatch(&graph, &request);
                write_response(&mut writer, &response)?;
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

/// Maximum MCP message size (10 MB) — prevents OOM from malicious Content-Length.
const MAX_MESSAGE_SIZE: usize = 10 * 1024 * 1024;

/// Read one MCP message: `Content-Length: N\r\n\r\n<body>`.
fn read_message(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut header_line = String::new();
    let n = reader.read_line(&mut header_line)?;
    if n == 0 {
        return Ok(None); // EOF
    }

    let content_length: usize = match header_line
        .trim()
        .strip_prefix("Content-Length: ")
        .and_then(|s| s.parse().ok())
    {
        Some(len) => len,
        None => {
            // Non-conforming input — skip and try next line.
            tracing::warn!("MCP: expected Content-Length header, got: {:?}", header_line.trim());
            return Ok(None);
        }
    };

    if content_length == 0 {
        return Ok(None);
    }
    if content_length > MAX_MESSAGE_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Content-Length {content_length} exceeds {} MB limit", MAX_MESSAGE_SIZE / (1024 * 1024)),
        ));
    }

    // Read the empty separator line.
    let mut sep = String::new();
    reader.read_line(&mut sep)?;

    // Read exactly content_length bytes.
    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body)?;

    String::from_utf8(body)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Write one MCP message with Content-Length header.
fn write_response(writer: &mut impl Write, response: &JsonRpcResponse) -> io::Result<()> {
    let body = serde_json::to_string(response).unwrap_or_default();
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()
}

/// Dispatch a JSON-RPC request to the appropriate handler.
fn dispatch(graph: &KnowledgeGraph, req: &JsonRpcRequest) -> JsonRpcResponse {
    match req.method.as_str() {
        "initialize" => make_result(
            req.id.clone(),
            serde_json::json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "graphify-rs",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        ),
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

    #[test]
    fn test_read_message_valid() {
        // {"test":"ok"} = 13 bytes
        let input = b"Content-Length: 13\r\n\r\n{\"test\":\"ok\"}";
        let mut cursor = io::Cursor::new(input.as_slice());
        let result = read_message(&mut cursor).unwrap();
        assert_eq!(result, Some("{\"test\":\"ok\"}".to_string()));
    }

    #[test]
    fn test_read_message_eof() {
        let input = b"";
        let mut cursor = io::Cursor::new(input);
        let result = read_message(&mut cursor).unwrap();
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
