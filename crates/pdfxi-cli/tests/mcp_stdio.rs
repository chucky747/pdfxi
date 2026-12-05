//! End-to-end tests for `pdfxi mcp`, a read-only MCP server over real stdio.
//!
//! Every test writes a real `app.jsonl` through the `pdfxi_app::app_log` writer
//! API into a unique directory, spawns the actual `pdfxi` binary compiled for
//! this test run (`CARGO_BIN_EXE_pdfxi`) with `PDFXI_LOG_DIR` pointing at that
//! directory, and speaks JSON-RPC 2.0 over its stdin/stdout. No mock transport
//! and no in-process protocol handler is used, so framing, flushing and the
//! exit path are exercised exactly as an MCP client would.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use pdfxi_app::app_log::{AppLog, Area, Level};
use serde_json::{Value, json};

/// A unique directory that removes itself when the test finishes.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("pdfxi-mcp-{}-{id}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create the temporary log directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Write records through the real app-log writer, then wait until they are on
/// disk before the server process starts.
fn write_log(dir: &Path, entries: &[(Level, Area, &str)]) {
    let log = AppLog::with_directory(dir);
    for (level, area, message) in entries {
        log.log(*level, *area, message);
    }
    log.flush();
}

/// A live `pdfxi mcp` child process with newline-framed JSON-RPC stdio.
struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl Server {
    fn spawn(log_dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_pdfxi"))
            .arg("mcp")
            .env("PDFXI_LOG_DIR", log_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn pdfxi mcp");
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        Self {
            child,
            stdin: Some(stdin),
            stdout,
        }
    }

    fn send_value(&mut self, value: &Value) {
        let line = serde_json::to_string(value).expect("serialize a request");
        self.send_raw(&line);
    }

    fn send_raw(&mut self, text: &str) {
        let stdin = self.stdin.as_mut().expect("stdin is still open");
        stdin.write_all(text.as_bytes()).expect("write a request");
        stdin.write_all(b"\n").expect("write the frame newline");
        stdin.flush().expect("flush the request");
    }

    fn recv(&mut self) -> Value {
        let mut line = String::new();
        let read = self
            .stdout
            .read_line(&mut line)
            .expect("read a response line");
        assert!(read > 0, "the server closed stdout without a response");
        serde_json::from_str(&line)
            .unwrap_or_else(|error| panic!("response is not JSON: {error}: {line:?}"))
    }

    fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send_value(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }));
        self.recv()
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send_value(&json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }));
    }

    fn close_stdin(&mut self) {
        self.stdin.take();
    }

    fn wait(mut self) -> ExitStatus {
        self.close_stdin();
        drop(self.stdout);
        self.child.wait().expect("wait for pdfxi mcp")
    }
}

/// Complete the initialize handshake every MCP client performs.
fn initialize(server: &mut Server) {
    let reply = server.request(
        1,
        "initialize",
        json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "mcp-stdio-test", "version": "0.0.0"},
        }),
    );
    assert_eq!(reply["jsonrpc"], "2.0", "reply: {reply}");
    assert_eq!(reply["id"], 1);
    assert_eq!(
        reply["result"]["protocolVersion"], "2024-11-05",
        "the server echoes a supported protocol version"
    );
    assert_eq!(reply["result"]["serverInfo"]["name"], "pdfxi-log");
    assert!(reply["result"]["capabilities"]["tools"].is_object());
    server.notify("notifications/initialized", json!({}));
}

/// Parse the JSON text a tool returned inside `result.content[0].text`.
fn tool_text(response: &Value) -> Value {
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("tool result has no text content: {response}"));
    serde_json::from_str(text)
        .unwrap_or_else(|error| panic!("tool text is not JSON: {error}: {text:?}"))
}

fn call_tool(server: &mut Server, id: u64, name: &str, arguments: Value) -> Value {
    server.request(
        id,
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    )
}

#[test]
fn initialize_handshake_and_ping_round_trip() {
    let dir = TempDir::new("handshake");
    write_log(dir.path(), &[(Level::Info, Area::App, "Started")]);
    let mut server = Server::spawn(dir.path());

    let reply = server.request(
        1,
        "initialize",
        json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "mcp-stdio-test", "version": "0.0.0"},
        }),
    );
    assert_eq!(reply["jsonrpc"], "2.0");
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(reply["result"]["serverInfo"]["name"], "pdfxi-log");
    assert!(
        !reply["result"]["serverInfo"]["version"]
            .as_str()
            .unwrap_or_default()
            .is_empty(),
        "the server reports a version"
    );
    assert!(reply["result"]["capabilities"]["tools"].is_object());
    assert_eq!(
        reply["result"]["capabilities"]
            .as_object()
            .expect("capabilities")
            .len(),
        1,
        "capabilities advertise tools only"
    );

    // A notification is answered with nothing. If the server wrote a reply, the
    // next response read below would carry no id and the assertions would fail.
    server.notify("notifications/initialized", json!({}));
    let ping = server.request(2, "ping", json!({}));
    assert_eq!(ping["jsonrpc"], "2.0");
    assert_eq!(ping["id"], 2);
    assert_eq!(ping["result"], json!({}));

    assert!(server.wait().success(), "clean EOF exit");
}

#[test]
fn tools_list_is_exactly_four_read_only_tools() {
    let dir = TempDir::new("list");
    write_log(dir.path(), &[(Level::Info, Area::App, "Started")]);
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    let reply = server.request(2, "tools/list", json!({}));
    let tools = reply["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("tools is not an array: {reply}"));
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name"))
        .collect();
    assert_eq!(
        names,
        ["log_recent", "log_search", "log_errors", "app_status"],
        "the read-only tool set is fixed"
    );
    for tool in tools {
        assert!(
            tool["description"]
                .as_str()
                .is_some_and(|text| !text.is_empty()),
            "every tool has a description"
        );
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert_eq!(
            tool["inputSchema"]["additionalProperties"], false,
            "unknown arguments are refused, so no tool can take a path-like extra"
        );
    }

    assert!(server.wait().success());
}

#[test]
fn log_recent_returns_newest_first_records() {
    let dir = TempDir::new("recent");
    write_log(
        dir.path(),
        &[
            (Level::Info, Area::Open, "Open finished for report.pdf"),
            (Level::Warn, Area::Save, "Save was refused for report.pdf"),
            (Level::Error, Area::Save, "Could not save report.pdf"),
        ],
    );
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    let response = call_tool(&mut server, 2, "log_recent", json!({"limit": 10}));
    let payload = tool_text(&response);
    let records = payload["records"].as_array().expect("records array");
    assert_eq!(records.len(), 3);
    assert_eq!(records[0]["level"], "error");
    assert_eq!(records[0]["message"], "Could not save report.pdf");
    assert_eq!(records[1]["level"], "warn");
    assert_eq!(records[2]["level"], "info");
    assert_eq!(payload["count"], 3);
    assert_eq!(payload["truncated"], false);
    assert_eq!(payload["newest_first"], true);
    for record in records {
        assert!(record["time"].as_str().is_some_and(|t| t.ends_with('Z')));
        assert!(record["area"].as_str().is_some());
        assert!(record["version"].as_str().is_some());
        assert!(record["pid"].as_u64().is_some());
        assert!(record["session"].as_str().is_some());
    }

    assert!(server.wait().success());
}

#[test]
fn log_search_filters_text_and_level() {
    let dir = TempDir::new("search");
    write_log(
        dir.path(),
        &[
            (Level::Info, Area::Open, "Open finished for report.pdf"),
            (Level::Warn, Area::Save, "Save was refused for report.pdf"),
            (Level::Error, Area::Save, "Could not save report.pdf"),
        ],
    );
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    let response = call_tool(
        &mut server,
        2,
        "log_search",
        json!({"query": "SAVE", "limit": 10}),
    );
    let payload = tool_text(&response);
    assert_eq!(payload["query"], "SAVE");
    assert_eq!(payload["level"], Value::Null);
    assert_eq!(payload["records"].as_array().expect("records").len(), 2);

    let response = call_tool(
        &mut server,
        3,
        "log_search",
        json!({"query": "report", "level": "error", "limit": 10}),
    );
    let payload = tool_text(&response);
    assert_eq!(payload["level"], "error");
    let records = payload["records"].as_array().expect("records");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["level"], "error");

    let response = call_tool(
        &mut server,
        4,
        "log_search",
        json!({"query": "nothing-matches-this", "limit": 10}),
    );
    let payload = tool_text(&response);
    assert_eq!(payload["count"], 0);
    assert_eq!(payload["records"], json!([]));

    assert!(server.wait().success());
}

#[test]
fn log_errors_returns_only_errors() {
    let dir = TempDir::new("errors");
    write_log(
        dir.path(),
        &[
            (Level::Info, Area::Open, "Open finished"),
            (Level::Warn, Area::Search, "Search was refused"),
            (Level::Error, Area::Forms, "Fill text failed for report.pdf"),
            (Level::Error, Area::Print, "Print job failed"),
        ],
    );
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    let response = call_tool(&mut server, 2, "log_errors", json!({"limit": 10}));
    let payload = tool_text(&response);
    let records = payload["records"].as_array().expect("records");
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record["level"] == "error"));
    assert_eq!(records[0]["message"], "Print job failed");
    assert_eq!(payload["level"], "error");

    assert!(server.wait().success());
}

#[test]
fn app_status_reports_version_size_counts_and_last_error_without_a_path() {
    let dir = TempDir::new("status");
    write_log(
        dir.path(),
        &[
            (Level::Info, Area::App, "Started"),
            (Level::Warn, Area::Search, "Search was refused"),
            (Level::Error, Area::Forms, "Fill text failed for report.pdf"),
        ],
    );
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    let response = call_tool(&mut server, 2, "app_status", json!({}));
    let payload = tool_text(&response);
    assert!(
        payload["version"]
            .as_str()
            .is_some_and(|version| !version.is_empty()),
        "a version is reported"
    );
    assert_eq!(payload["log_file"], "app.jsonl");
    assert!(
        payload["size_bytes"].as_u64().unwrap_or(0) > 0,
        "the log file has a size"
    );
    assert_eq!(payload["level_counts"]["error"], 1);
    assert_eq!(payload["level_counts"]["warn"], 1);
    assert_eq!(payload["level_counts"]["info"], 1);
    assert!(
        payload["last_error_time"]
            .as_str()
            .is_some_and(|time| time.ends_with('Z')),
        "the newest error time is reported"
    );
    assert_eq!(payload["counts_truncated"], false);
    assert_eq!(payload["skipped_lines"], 0);
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    assert!(
        !text.contains(&dir.path().to_string_lossy().to_string()),
        "app_status never returns the log directory: {text}"
    );
    for key in ["path", "directory", "dir", "folder"] {
        assert!(
            payload.get(key).is_none(),
            "app_status must not expose {key}: {payload}"
        );
    }

    assert!(server.wait().success());
}

#[test]
fn limits_default_to_fifty_and_clamp_to_two_hundred() {
    let dir = TempDir::new("limits");
    let messages: Vec<String> = (0..250)
        .map(|index| format!("Record number {index}"))
        .collect();
    let entries: Vec<(Level, Area, &str)> = messages
        .iter()
        .map(|message| (Level::Info, Area::App, message.as_str()))
        .collect();
    write_log(dir.path(), &entries);
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    let default = tool_text(&call_tool(&mut server, 2, "log_recent", json!({})));
    assert_eq!(default["count"], 50, "the default limit is 50");
    assert_eq!(default["limit"], 50);
    assert_eq!(default["truncated"], true);

    let capped = tool_text(&call_tool(
        &mut server,
        3,
        "log_recent",
        json!({"limit": 1000}),
    ));
    assert_eq!(capped["count"], 200, "the limit is capped at 200");
    assert_eq!(capped["limit"], 200);

    let zero = tool_text(&call_tool(
        &mut server,
        4,
        "log_recent",
        json!({"limit": 0}),
    ));
    assert_eq!(zero["count"], 1, "a zero limit is clamped to one");

    assert!(server.wait().success());
}

#[test]
fn malformed_json_returns_a_parse_error_and_the_server_keeps_running() {
    let dir = TempDir::new("malformed");
    write_log(dir.path(), &[(Level::Info, Area::App, "Started")]);
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    server.send_raw("{this is not json");
    let reply = server.recv();
    assert_eq!(reply["jsonrpc"], "2.0");
    assert_eq!(reply["id"], Value::Null);
    assert_eq!(reply["error"]["code"], -32700);
    assert!(
        reply["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains("parse"))
    );

    // Still alive and framed correctly after the bad line.
    let ping = server.request(2, "ping", json!({}));
    assert_eq!(ping["result"], json!({}));

    assert!(server.wait().success());
}

#[test]
fn unknown_method_and_unknown_tool_are_errors() {
    let dir = TempDir::new("unknown");
    write_log(dir.path(), &[(Level::Info, Area::App, "Started")]);
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    let reply = server.request(2, "does/not/exist", json!({}));
    assert_eq!(reply["error"]["code"], -32601);
    assert!(
        reply["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains("does/not/exist"))
    );

    let reply = call_tool(&mut server, 3, "wipe_the_log", json!({}));
    assert_eq!(reply["error"]["code"], -32602);
    assert!(
        reply["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains("unknown tool"))
    );

    // Missing required query and an unknown argument are both invalid params.
    let reply = call_tool(&mut server, 4, "log_search", json!({"limit": 5}));
    assert_eq!(reply["error"]["code"], -32602);
    let reply = call_tool(&mut server, 5, "log_recent", json!({"path": "C:\\secret"}));
    assert_eq!(reply["error"]["code"], -32602);

    assert!(server.wait().success());
}

#[test]
fn no_tool_exposes_or_accepts_a_path() {
    let dir = TempDir::new("nopath");
    write_log(dir.path(), &[(Level::Info, Area::App, "Started")]);
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    let response = server.request(2, "tools/list", json!({}));
    let tools = response["result"]["tools"].as_array().expect("tools");
    for tool in tools {
        let properties = tool["inputSchema"]["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("tool without properties: {tool}"));
        for forbidden in ["path", "paths", "directory", "dir", "folder", "file"] {
            assert!(
                !properties.contains_key(forbidden),
                "tool {} declares a {forbidden} argument",
                tool["name"]
            );
        }
    }

    // Extra arguments are refused rather than silently accepted.
    for (index, tool) in ["log_recent", "log_search", "log_errors", "app_status"]
        .into_iter()
        .enumerate()
    {
        let arguments = if tool == "log_search" {
            json!({"query": "started", "path": "C:\\secret\\app.jsonl"})
        } else {
            json!({"path": "C:\\secret\\app.jsonl"})
        };
        let reply = call_tool(&mut server, index as u64 + 10, tool, arguments);
        assert_eq!(
            reply["error"]["code"], -32602,
            "{tool} accepted a path argument: {reply}"
        );
    }

    assert!(server.wait().success());
}

#[test]
fn an_oversized_result_is_capped_and_marked() {
    let dir = TempDir::new("cap");
    let long = "x".repeat(500);
    let messages: Vec<String> = (0..200).map(|index| format!("{index} {long}")).collect();
    let entries: Vec<(Level, Area, &str)> = messages
        .iter()
        .map(|message| (Level::Info, Area::App, message.as_str()))
        .collect();
    write_log(dir.path(), &entries);
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);

    let response = call_tool(&mut server, 2, "log_recent", json!({"limit": 200}));
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    assert!(
        text.len() <= 64 * 1024,
        "the response text is capped: {} bytes",
        text.len()
    );
    let payload = tool_text(&response);
    assert_eq!(payload["truncated"], true);
    assert!(
        payload["truncation_marker"]
            .as_str()
            .is_some_and(|marker| marker.contains("capped")),
        "a truncation marker explains the cut"
    );
    assert!(
        payload["count"].as_u64().unwrap_or(0) < 200,
        "records were dropped to fit"
    );

    assert!(server.wait().success());
}

#[test]
fn eof_makes_the_server_exit_cleanly() {
    let dir = TempDir::new("eof");
    write_log(dir.path(), &[(Level::Info, Area::App, "Started")]);
    let mut server = Server::spawn(dir.path());
    initialize(&mut server);
    // No request follows: closing stdin is the normal client shutdown.
    let status = server.wait();
    assert!(status.success(), "pdfxi mcp exits 0 on EOF: {status}");
}

/// Manual end-to-end helper: write one real error with the app-log writer into
/// `PDFXI_LOG_DIR`. Run with `--ignored --exact demo_write_error`.
///
/// This is not part of the protocol suite; it exists so the evidence run can
/// create a log through the public API instead of hand-writing JSON.
#[test]
#[ignore = "manual end-to-end demo: writes a real error with the app_log API"]
fn demo_write_error() {
    let dir = std::env::var_os("PDFXI_LOG_DIR").unwrap_or_else(|| {
        panic!("set PDFXI_LOG_DIR to the demo log directory before running this helper")
    });
    let log = AppLog::with_directory(PathBuf::from(dir));
    log.error(Area::Open, "mcp demo: could not open demo-report.pdf");
    log.flush();
}
