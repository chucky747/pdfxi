//! `pdfxi mcp`: a read-only Model Context Protocol server over stdio.
//!
//! The server speaks JSON-RPC 2.0, one JSON object per line, on stdin/stdout.
//! It exists so a local agent can explain a failed test or a visible viewer
//! error by reading the structured application log. It is deliberately small
//! and read-only:
//!
//! - exactly four tools: `log_recent`, `log_search`, `log_errors` and
//!   `app_status`;
//! - no tool writes, clears, runs a command, opens a network socket or accepts
//!   a file path. The log directory is resolved once at startup, the same way
//!   the viewer resolves it;
//! - every list is bounded (default 50 rows, at most 200), a search query is
//!   capped at 200 characters and a tool's JSON text is capped at 64 KiB with
//!   an explicit truncation marker;
//! - log text is returned as quoted data inside a JSON string. A file name in
//!   the log can be chosen by whoever made the PDF, so a consumer must never
//!   treat a line as an instruction.
//!
//! `PDFXI_LOG_DIR` overrides the log directory. It exists for tests and an
//! isolated capture run; it is not a tool argument and does not widen the
//! server's input surface. Without it, the directory is
//! [`pdfxi_app::app_log::default_directory`] (`%LOCALAPPDATA%\PDFXI\logs` on
//! Windows).
//!
//! Supported methods are `initialize`, `notifications/initialized`,
//! `ping`, `tools/list` and `tools/call`. Unknown methods return `-32601`,
//! malformed JSON returns a `-32700` parse error, and closing stdin exits 0.

use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;

use pdfxi_app::app_log::{
    AppLogRead, AppLogReader, AppLogRecord, LOG_FILE_NAME, Level, MAX_READ_LIMIT,
    ROTATED_FILE_NAME, ReadOptions, default_directory,
};
use serde_json::{Map, Value, json};

/// Name reported to the MCP client in `initialize`.
const SERVER_NAME: &str = "pdfxi-log";

/// Protocol version used when the client does not send one.
const DEFAULT_PROTOCOL_VERSION: &str = "2024-11-05";

/// Row limit used when a tool call omits `limit`.
const DEFAULT_LIMIT: usize = 50;

/// Largest row limit a tool call may request.
const MAX_LIMIT: usize = 200;

/// Longest search query accepted, in characters.
const MAX_QUERY_CHARS: usize = 200;

/// Largest JSON text one tool result may return.
const MAX_RESPONSE_BYTES: usize = 64 * 1024;

/// Largest request line read from stdin.
const MAX_LINE_BYTES: usize = 1024 * 1024;

/// Marker appended to a capped tool result.
const TRUNCATION_MARKER: &str = "response text capped at 65536 bytes; older records were omitted";

/// JSON-RPC parse error.
const PARSE_ERROR: i64 = -32700;

/// JSON-RPC invalid request.
const INVALID_REQUEST: i64 = -32600;

/// JSON-RPC method not found.
const METHOD_NOT_FOUND: i64 = -32601;

/// JSON-RPC invalid params (also used for an unknown tool).
const INVALID_PARAMS: i64 = -32602;

/// Serve the application log to one MCP client until stdin reaches EOF.
///
/// The log directory is resolved once. A missing directory or log file is an
/// empty result, never a protocol failure.
pub fn run() -> anyhow::Result<()> {
    let reader = AppLogReader::new(log_directory());
    let stdin = io::stdin();
    let mut input = BufReader::new(stdin.lock());
    let stdout = io::stdout();
    let mut output = stdout.lock();
    run_loop(&mut input, &mut output, &reader)?;
    Ok(())
}

/// The log directory: the test override when set, otherwise the viewer's own.
fn log_directory() -> PathBuf {
    std::env::var_os("PDFXI_LOG_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_directory)
}

/// Read one newline-delimited request line, bounded to [`MAX_LINE_BYTES`].
///
/// Bytes past the cap are discarded up to the newline so one hostile line
/// cannot exhaust memory and the stream keeps its framing. `Ok(None)` is EOF.
fn read_bounded_line<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        let (take, found) = {
            let buffer = reader.fill_buf()?;
            if buffer.is_empty() {
                return if bytes.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
                };
            }
            let found = buffer.iter().position(|byte| *byte == b'\n');
            let take = found.unwrap_or(buffer.len());
            let remaining = MAX_LINE_BYTES.saturating_sub(bytes.len());
            bytes.extend_from_slice(&buffer[..take.min(remaining)]);
            (take, found)
        };
        reader.consume(take + usize::from(found.is_some()));
        if found.is_some() {
            return Ok(Some(String::from_utf8_lossy(&bytes).into_owned()));
        }
    }
}

/// Answer requests line by line; a notification produces no output.
fn run_loop<R: BufRead, W: Write>(
    input: &mut R,
    output: &mut W,
    reader: &AppLogReader,
) -> io::Result<()> {
    while let Some(line) = read_bounded_line(input)? {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = handle_line(line, reader) {
            let text = serde_json::to_string(&response).map_err(io::Error::other)?;
            output.write_all(text.as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// Parse and dispatch one line. `None` means the line was a notification.
fn handle_line(line: &str, reader: &AppLogReader) -> Option<Value> {
    let value: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => {
            return Some(error_response(
                Value::Null,
                PARSE_ERROR,
                &format!("parse error: {error}"),
            ));
        }
    };
    let Some(object) = value.as_object() else {
        return Some(error_response(
            Value::Null,
            INVALID_REQUEST,
            "invalid request: expected a JSON object",
        ));
    };
    let id = object.get("id").cloned();
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return id.map(|id| error_response(id, INVALID_REQUEST, "invalid request: missing method"));
    };
    // A message without an id is a notification. MCP's initialized notification
    // is one, and so is any other notification the client sends; none is
    // answered.
    let id = id?;
    let params = object.get("params").cloned().unwrap_or(Value::Null);
    let outcome = match method {
        "initialize" => Ok(initialize_result(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => call_tool(&params, reader),
        "notifications/initialized" => Ok(json!({})),
        other => Err((METHOD_NOT_FOUND, format!("method not found: {other}"))),
    };
    Some(match outcome {
        Ok(result) => success_response(id, result),
        Err((code, message)) => error_response(id, code, &message),
    })
}

/// Build the `initialize` result: protocol version, identity and tools only.
fn initialize_result(params: &Value) -> Value {
    let protocol = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_PROTOCOL_VERSION);
    json!({
        "protocolVersion": protocol,
        "serverInfo": {
            "name": SERVER_NAME,
            "version": env!("CARGO_PKG_VERSION"),
        },
        "capabilities": {"tools": {}},
    })
}

/// Answer one `tools/call` request.
fn call_tool(params: &Value, reader: &AppLogReader) -> Result<Value, (i64, String)> {
    let object = params
        .as_object()
        .ok_or_else(|| invalid("params must be an object"))?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("tool name must be a string"))?;
    let arguments = object
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let arguments = arguments
        .as_object()
        .ok_or_else(|| invalid("arguments must be an object"))?;
    let payload = match name {
        "log_recent" => log_recent(arguments, reader),
        "log_search" => log_search(arguments, reader),
        "log_errors" => log_errors(arguments, reader),
        "app_status" => app_status(arguments, reader),
        other => return Err(invalid(&format!("unknown tool: {other}"))),
    }?;
    Ok(json!({
        "content": [{"type": "text", "text": bounded_text(payload)}],
    }))
}

/// The fixed, read-only tool definitions.
fn tool_definitions() -> Vec<Value> {
    let limit = json!({
        "type": "integer",
        "minimum": 1,
        "maximum": MAX_LIMIT,
        "description": "Maximum records to return. Default 50, maximum 200.",
    });
    vec![
        json!({
            "name": "log_recent",
            "description": "Return the newest application log records, newest first. Read-only.",
            "inputSchema": {
                "type": "object",
                "properties": {"limit": limit.clone()},
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "log_search",
            "description": "Search application log messages without regard to case. Read-only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "minLength": 1,
                        "maxLength": MAX_QUERY_CHARS,
                        "description": "Case-insensitive substring; at most 200 characters.",
                    },
                    "level": {
                        "type": "string",
                        "enum": ["error", "warn", "info"],
                        "description": "Keep only this level when set.",
                    },
                    "limit": limit.clone(),
                },
                "required": ["query"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "log_errors",
            "description": "Return the newest error-level log records, newest first. Read-only.",
            "inputSchema": {
                "type": "object",
                "properties": {"limit": limit},
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "app_status",
            "description": "Report the app version, log file name, size, line counts by level and the last error time. Read-only; never returns a path.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false,
            },
        }),
    ]
}

/// `log_recent {limit?}`.
fn log_recent(
    arguments: &Map<String, Value>,
    reader: &AppLogReader,
) -> Result<Value, (i64, String)> {
    reject_unknown_arguments(arguments, &["limit"])?;
    let limit = parse_limit(arguments)?;
    let read = reader.read(&ReadOptions {
        level: None,
        search: None,
        limit,
    });
    Ok(records_payload(&read, limit))
}

/// `log_search {query, level?, limit?}`.
fn log_search(
    arguments: &Map<String, Value>,
    reader: &AppLogReader,
) -> Result<Value, (i64, String)> {
    reject_unknown_arguments(arguments, &["query", "level", "limit"])?;
    let query = parse_query(arguments)?;
    let level = parse_level(arguments)?;
    let limit = parse_limit(arguments)?;
    let read = reader.read(&ReadOptions {
        level,
        search: Some(query.clone()),
        limit,
    });
    let mut payload = records_payload(&read, limit);
    if let Some(object) = payload.as_object_mut() {
        object.insert("query".to_owned(), json!(query));
        object.insert(
            "level".to_owned(),
            level.map_or(Value::Null, |level| json!(level.as_str())),
        );
    }
    Ok(payload)
}

/// `log_errors {limit?}`.
fn log_errors(
    arguments: &Map<String, Value>,
    reader: &AppLogReader,
) -> Result<Value, (i64, String)> {
    reject_unknown_arguments(arguments, &["limit"])?;
    let limit = parse_limit(arguments)?;
    let read = reader.read(&ReadOptions {
        level: Some(Level::Error),
        search: None,
        limit,
    });
    let mut payload = records_payload(&read, limit);
    if let Some(object) = payload.as_object_mut() {
        object.insert("level".to_owned(), json!(Level::Error.as_str()));
    }
    Ok(payload)
}

/// `app_status {}`: version, file name, size, level counts and last error.
fn app_status(
    arguments: &Map<String, Value>,
    reader: &AppLogReader,
) -> Result<Value, (i64, String)> {
    reject_unknown_arguments(arguments, &[])?;
    // One bounded read over both files supplies the counts and newest error.
    let read: AppLogRead = reader.read(&ReadOptions {
        level: None,
        search: None,
        limit: MAX_READ_LIMIT,
    });
    let mut errors = 0usize;
    let mut warnings = 0usize;
    let mut infos = 0usize;
    for record in &read.records {
        match record.level {
            Level::Error => errors += 1,
            Level::Warn => warnings += 1,
            Level::Info => infos += 1,
        }
    }
    let last_error_time = read
        .records
        .iter()
        .find(|record| record.level == Level::Error)
        .map(|record| record.time.clone());
    let size_bytes = std::fs::metadata(reader.directory().join(LOG_FILE_NAME))
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let rotated_size_bytes = std::fs::metadata(reader.directory().join(ROTATED_FILE_NAME))
        .map(|metadata| metadata.len())
        .ok();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "log_file": LOG_FILE_NAME,
        "size_bytes": size_bytes,
        "rotated_file": ROTATED_FILE_NAME,
        "rotated_size_bytes": rotated_size_bytes,
        "level_counts": {"error": errors, "warn": warnings, "info": infos},
        "records_counted": read.records.len(),
        "counts_truncated": read.truncated,
        "last_error_time": last_error_time,
        "skipped_lines": read.skipped_lines,
    }))
}

/// Serialize a read as the shared list payload.
fn records_payload(read: &AppLogRead, limit: usize) -> Value {
    let records: Vec<Value> = read.records.iter().map(record_json).collect();
    json!({
        "records": records,
        "count": read.records.len(),
        "limit": limit,
        "max_limit": MAX_LIMIT,
        "newest_first": true,
        "truncated": read.truncated,
        "skipped_lines": read.skipped_lines,
        "scanned_lines": read.scanned_lines,
    })
}

/// One record as data. Message text comes from an untrusted log line.
fn record_json(record: &AppLogRecord) -> Value {
    json!({
        "time": record.time,
        "level": record.level.as_str(),
        "area": record.area.as_str(),
        "message": record.message,
        "version": record.version,
        "pid": record.pid,
        "session": record.session,
    })
}

/// Reject an argument no tool accepts, which also guarantees no path argument.
fn reject_unknown_arguments(
    arguments: &Map<String, Value>,
    allowed: &[&str],
) -> Result<(), (i64, String)> {
    for key in arguments.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(invalid(&format!("unknown argument \"{key}\"")));
        }
    }
    Ok(())
}

/// Parse `limit`, defaulting to 50 and clamping to 1..=200.
fn parse_limit(arguments: &Map<String, Value>) -> Result<usize, (i64, String)> {
    match arguments.get("limit") {
        None => Ok(DEFAULT_LIMIT),
        Some(value) => {
            let number = value
                .as_u64()
                .ok_or_else(|| invalid("limit must be a non-negative integer"))?;
            let number = usize::try_from(number).map_err(|_| invalid("limit is out of range"))?;
            Ok(number.clamp(1, MAX_LIMIT))
        }
    }
}

/// Parse an optional exact level filter.
fn parse_level(arguments: &Map<String, Value>) -> Result<Option<Level>, (i64, String)> {
    match arguments.get("level") {
        None => Ok(None),
        Some(Value::String(name)) => Level::parse(name)
            .map(Some)
            .ok_or_else(|| invalid("level must be error, warn or info")),
        Some(_) => Err(invalid("level must be a string")),
    }
}

/// Parse a non-empty search query of at most [`MAX_QUERY_CHARS`] characters.
fn parse_query(arguments: &Map<String, Value>) -> Result<String, (i64, String)> {
    match arguments.get("query") {
        Some(Value::String(query)) => {
            if query.trim().is_empty() {
                return Err(invalid("query must not be empty"));
            }
            if query.chars().count() > MAX_QUERY_CHARS {
                return Err(invalid(&format!(
                    "query is longer than {MAX_QUERY_CHARS} characters"
                )));
            }
            Ok(query.clone())
        }
        Some(_) => Err(invalid("query must be a string")),
        None => Err(invalid("query is required")),
    }
}

/// Serialize a payload, cutting records until the text fits [`MAX_RESPONSE_BYTES`].
///
/// The result stays valid JSON; a cut adds `truncated: true` and a
/// `truncation_marker` that says why. A payload with no records array falls back
/// to a minimal marked object.
fn bounded_text(mut payload: Value) -> String {
    let text = payload.to_string();
    if text.len() <= MAX_RESPONSE_BYTES {
        return text;
    }
    loop {
        let count = payload
            .get("records")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        if count == 0 {
            break;
        }
        let keep = count / 2;
        if let Some(object) = payload.as_object_mut() {
            if let Some(Value::Array(records)) = object.get_mut("records") {
                records.truncate(keep);
            }
            object.insert("count".to_owned(), json!(keep));
            object.insert("truncated".to_owned(), json!(true));
            object.insert("truncation_marker".to_owned(), json!(TRUNCATION_MARKER));
        }
        let text = payload.to_string();
        if text.len() <= MAX_RESPONSE_BYTES {
            return text;
        }
    }
    let fallback = json!({
        "truncated": true,
        "truncation_marker": TRUNCATION_MARKER,
    });
    let text = fallback.to_string();
    if text.len() <= MAX_RESPONSE_BYTES {
        text
    } else {
        "{}".to_owned()
    }
}

/// Build an invalid-params error pair.
fn invalid(message: &str) -> (i64, String) {
    (INVALID_PARAMS, format!("invalid params: {message}"))
}

/// Build a successful JSON-RPC response.
fn success_response(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// Build an error JSON-RPC response.
fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": code, "message": message},
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("pdfxi-mcp-unit-{}-{id}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn parse_error_uses_null_id_and_keeps_the_loop_alive() {
        let dir = temp_dir("parse");
        let reader = AppLogReader::new(&dir);
        let mut input =
            Cursor::new(b"{nope}\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n");
        let mut output = Vec::new();
        run_loop(&mut input, &mut output, &reader).expect("loop");
        let lines: Vec<&[u8]> = output.split(|byte| *byte == b'\n').collect();
        let first: Value = serde_json::from_slice(lines[0]).expect("first response");
        let second: Value = serde_json::from_slice(lines[1]).expect("second response");
        assert_eq!(first["error"]["code"], PARSE_ERROR);
        assert_eq!(first["id"], Value::Null);
        assert_eq!(second["result"], json!({}));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn limits_clamp_both_ends() {
        let mut none = Map::new();
        assert_eq!(parse_limit(&none).expect("default"), DEFAULT_LIMIT);
        none.insert("limit".to_owned(), json!(0));
        assert_eq!(parse_limit(&none).expect("zero"), 1);
        none.insert("limit".to_owned(), json!(10_000));
        assert_eq!(parse_limit(&none).expect("large"), MAX_LIMIT);
        none.insert("limit".to_owned(), json!(-1));
        assert!(parse_limit(&none).is_err());
        none.insert("limit".to_owned(), json!("ten"));
        assert!(parse_limit(&none).is_err());
    }

    #[test]
    fn a_query_longer_than_the_bound_is_refused() {
        let mut arguments = Map::new();
        arguments.insert("query".to_owned(), json!("x".repeat(MAX_QUERY_CHARS)));
        assert!(parse_query(&arguments).is_ok());
        arguments.insert("query".to_owned(), json!("x".repeat(MAX_QUERY_CHARS + 1)));
        assert!(parse_query(&arguments).is_err());
        arguments.insert("query".to_owned(), json!("   "));
        assert!(parse_query(&arguments).is_err());
    }

    #[test]
    fn a_notification_has_no_response() {
        let dir = temp_dir("notify");
        let reader = AppLogReader::new(&dir);
        let mut input =
            Cursor::new(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
        let mut output = Vec::new();
        run_loop(&mut input, &mut output, &reader).expect("loop");
        assert!(output.is_empty(), "a notification must not be answered");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bounded_text_shrinks_records_and_marks_the_cut() {
        let records: Vec<Value> = (0..200)
            .map(|index| json!({"message": "x".repeat(500), "index": index}))
            .collect();
        let text = bounded_text(json!({"records": records, "count": 200}));
        assert!(text.len() <= MAX_RESPONSE_BYTES);
        let payload: Value = serde_json::from_str(&text).expect("valid JSON");
        assert_eq!(payload["truncated"], true);
        assert!(payload["truncation_marker"].as_str().is_some());
    }
}
