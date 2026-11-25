//! MCP-based verification for an in-place text edit.
//!
//! This test keeps the desktop cursor and keyboard untouched: it edits a
//! document in memory, then asks the same read-only client-MCP server the app
//! exposes for the page text and asserts that MCP sees the changed words.

#![cfg(feature = "ui")]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdfxi_assistant::{AssistantError, McpOptions, McpSession, McpTransport, ToolProvider};
use pdfxi_core::Document;
use pdfxi_edit::content_edit::{replace_run_text, text_blocks};
use serde_json::{Value, json};

struct Recorder {
    incoming: VecDeque<Value>,
    sent: Arc<Mutex<Vec<Value>>>,
}

impl McpTransport for Recorder {
    fn receive(&mut self) -> Result<Option<Value>, AssistantError> {
        Ok(self.incoming.pop_front())
    }

    fn send(&mut self, message: Value) -> Result<(), AssistantError> {
        self.sent.lock().expect("sent").push(message);
        Ok(())
    }
}

struct EditedDocument(Document);

impl ToolProvider for EditedDocument {
    fn document_info(&self) -> Result<String, String> {
        Ok("edited.pdf".to_owned())
    }

    fn page_text(&self, page: u32) -> Result<String, String> {
        self.0
            .page_text(page.saturating_sub(1) as usize)
            .map_err(|error| error.to_string())
    }

    fn search(&self, query: &str) -> Result<String, String> {
        Ok(format!("search:{query}"))
    }

    fn selection(&self) -> Result<String, String> {
        Ok(String::new())
    }

    fn outline(&self) -> Result<String, String> {
        Ok(String::new())
    }
}

#[test]
fn mcp_page_text_sees_the_edited_words() {
    let path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/text-hello.pdf");
    let bytes = std::fs::read(&path).expect("read text-hello.pdf");
    let mut document = Document::from_bytes(bytes).expect("parse text-hello.pdf");
    let model = text_blocks(&document, 0).expect("text model");
    let run = model.blocks[0].runs[0].index;
    let outcome = replace_run_text(&mut document, 0, run, "Hello brave from PDFXI")
        .expect("replace the words");
    assert!(
        !outcome.font.embedded,
        "the standard Helvetica font must be reused"
    );

    let saved = document.save().expect("save the edit");
    let reparse = Document::from_bytes(saved).expect("reopen the edit");
    let sent = Arc::new(Mutex::new(Vec::new()));
    let session = McpSession::new(
        Recorder {
            incoming: vec![
                json!({"jsonrpc":"2.0","method":"initialize","params":{
                    "protocolVersion":"2025-11-25",
                    "clientInfo":{"name":"pdfxi-test","version":"0.1"}},"id":0}),
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                json!({"jsonrpc":"2.0","method":"tools/call","id":3,
                    "params":{"name":"page_text","arguments":{"page":1}}}),
            ]
            .into(),
            sent: Arc::clone(&sent),
        },
        McpOptions {
            idle_timeout: Duration::from_millis(200),
            max_messages: 8,
        },
    );
    let report = session.serve(&EditedDocument(reparse)).expect("serve MCP");
    assert!(report.initialized);
    assert_eq!(report.tool_calls, vec!["page_text".to_owned()]);

    let sent = sent.lock().expect("sent");
    let response = sent
        .iter()
        .find(|message| message["id"] == 3)
        .expect("page_text response");
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .expect("tool text");
    assert!(text.contains("Hello brave from PDFXI"), "MCP text {text:?}");
}
