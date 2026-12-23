//! Structured application log shared by the viewer and the CLI.
//!
//! The app records one JSON object per line in
//! `%LOCALAPPDATA%\PDFXI\logs\app.jsonl` (other platforms use their local data
//! directory). The module has no GUI, renderer or platform dependency, so the
//! command-line tool can read the same file through [`AppLogReader`].
//!
//! # Safety rules
//!
//! - A log line is only ever built from a [`Level`], an [`Area`] and a message
//!   that has passed through [`sanitize_message`]. Areas are a closed enum:
//!   a caller cannot invent a free-form category.
//! - [`sanitize_message`] replaces an absolute path with its final file name
//!   when that name has a short extension, otherwise with `<path>`; it escapes
//!   control characters and caps the text at [`MAX_MESSAGE_CHARS`] characters.
//!   The scan is linear. [`FileName`] is the typed way to name a file, so a
//!   call site cannot pass a full path by accident.
//! - The log never records passwords, document text, comment text, search
//!   words, form values or identities. Those rules are enforced by the call
//!   sites in the shell and proved by the privacy test.
//! - Writing happens on a small background worker behind a bounded channel, so
//!   the UI thread never waits on the disk. When the channel is full the record
//!   is dropped and counted in [`AppLog::dropped_writes`]; when a write fails it
//!   is counted in [`AppLog::failed_writes`]. Neither condition panics or
//!   breaks the action that raised the record.
//! - The file is bounded at [`DEFAULT_MAX_BYTES`]; rotated data goes to one
//!   older file, `app.1.jsonl`. A single line larger than the limit is still
//!   written whole: truncating JSON would corrupt the file.
//!
//! # Reading
//!
//! [`AppLogReader::read`] returns newest first, with an exact level filter, a
//! case-insensitive substring search and a bounded row count. Corrupt lines are
//! skipped and counted, never treated as fatal.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// File name of the current log inside the log directory.
pub const LOG_FILE_NAME: &str = "app.jsonl";

/// File name of the single rotated log inside the log directory.
pub const ROTATED_FILE_NAME: &str = "app.1.jsonl";

/// Default size limit for the current file, in bytes.
pub const DEFAULT_MAX_BYTES: u64 = 1024 * 1024;

/// Maximum number of characters kept from one message.
pub const MAX_MESSAGE_CHARS: usize = 500;

/// Number of rows [`AppLogReader::read`] returns when no limit is chosen.
pub const DEFAULT_READ_LIMIT: usize = 200;

/// Largest row count [`AppLogReader::read`] will honour.
pub const MAX_READ_LIMIT: usize = 1000;

/// Longest file-name component kept when cleaning a path.
const MAX_FILE_COMPONENT_CHARS: usize = 128;

/// Records held by the writer channel before new ones are dropped.
const CHANNEL_CAPACITY: usize = 1024;

/// Bytes of one file the reader will look at, so a corrupt oversized file
/// cannot exhaust memory.
const MAX_READ_BYTES: u64 = 8 * 1024 * 1024;

/// Next per-process write sequence number.
///
/// Wall-clock milliseconds can tie, and the connection between two files of
/// one rotation can invert them. Every record therefore carries a monotonic
/// sequence number that is used as the tie-break, so records written in one
/// process read back in their write order (BUG-106).
static NEXT_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// Severity of a log record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Something failed and the user may need to act.
    Error,
    /// Something was refused or is worth noticing.
    Warn,
    /// A normal result worth keeping for diagnosis.
    Info,
}

impl Level {
    /// Every level, most severe first.
    pub const ALL: [Self; 3] = [Self::Error, Self::Warn, Self::Info];

    /// Stable lowercase name written to the file.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
        }
    }

    /// Human-readable label for the log window.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Error => "Errors",
            Self::Warn => "Warnings",
            Self::Info => "Info",
        }
    }

    /// Parse the stored lowercase name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "error" => Some(Self::Error),
            "warn" => Some(Self::Warn),
            "info" => Some(Self::Info),
            _ => None,
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The part of the app a record belongs to.
///
/// A closed enum on purpose: log callers cannot create a free-form category,
/// so a message can never smuggle its own structure into the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    /// Application start, stop and general shell state.
    App,
    /// Opening documents, including password prompts.
    Open,
    /// Saving and overwriting documents.
    Save,
    /// Exporting pages or form data.
    Export,
    /// Print planning and print jobs.
    Print,
    /// Certificates, signatures and placement.
    Sign,
    /// Optical character recognition and text editing.
    Ocr,
    /// The Edit PDF tool.
    Edit,
    /// AcroForm filling, flattening and data exchange.
    Forms,
    /// Comments and markup.
    Comments,
    /// Find and cross-file search.
    Search,
    /// The local AI assistant connection and conversation.
    Assistant,
    /// Convert to PDF.
    Convert,
    /// Organize pages and combine files.
    Organize,
    /// Protect PDF and remove protection.
    Protect,
    /// Redaction and sanitize.
    Redact,
    /// Library, recents, stars and settings.
    Library,
    /// A UI surface with no more specific area.
    Ui,
}

impl Area {
    /// Every area in display order.
    pub const ALL: [Self; 18] = [
        Self::App,
        Self::Open,
        Self::Save,
        Self::Export,
        Self::Print,
        Self::Sign,
        Self::Ocr,
        Self::Edit,
        Self::Forms,
        Self::Comments,
        Self::Search,
        Self::Assistant,
        Self::Convert,
        Self::Organize,
        Self::Protect,
        Self::Redact,
        Self::Library,
        Self::Ui,
    ];

    /// Stable lowercase name written to the file.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Open => "open",
            Self::Save => "save",
            Self::Export => "export",
            Self::Print => "print",
            Self::Sign => "sign",
            Self::Ocr => "ocr",
            Self::Edit => "edit",
            Self::Forms => "forms",
            Self::Comments => "comments",
            Self::Search => "search",
            Self::Assistant => "assistant",
            Self::Convert => "convert",
            Self::Organize => "organize",
            Self::Protect => "protect",
            Self::Redact => "redact",
            Self::Library => "library",
            Self::Ui => "ui",
        }
    }

    /// Parse the stored lowercase name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|area| area.as_str() == value)
    }
}

impl fmt::Display for Area {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A fixed failure event written to the log instead of a user-facing message.
///
/// The central watcher never writes a status, banner or card string. It writes
/// one of these constants plus the area, so a message cannot carry a field
/// name, a bookmark title, a document title, a comment, a form value or a
/// search word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FailureEvent {
    /// Opening a document failed.
    OpenFailed,
    /// Saving a document failed.
    SaveFailed,
    /// Exporting failed.
    ExportFailed,
    /// Printing failed.
    PrintFailed,
    /// A signing or signature-placement action failed.
    SignFailed,
    /// Optical character recognition failed.
    OcrFailed,
    /// The Edit PDF tool failed.
    EditFailed,
    /// A form action failed.
    FormActionFailed,
    /// A comment or markup action failed.
    CommentActionFailed,
    /// A search action failed.
    SearchFailed,
    /// The assistant connection or a turn failed.
    AssistantFailed,
    /// Convert to PDF failed.
    ConvertFailed,
    /// Organize pages or combine files failed.
    OrganizeFailed,
    /// Protect PDF failed.
    ProtectFailed,
    /// Redaction or sanitize failed.
    RedactFailed,
    /// A library, settings or property action failed.
    LibraryFailed,
    /// A general application action failed.
    AppFailed,
}

impl FailureEvent {
    /// Every event, in display order.
    pub const ALL: [Self; 17] = [
        Self::OpenFailed,
        Self::SaveFailed,
        Self::ExportFailed,
        Self::PrintFailed,
        Self::SignFailed,
        Self::OcrFailed,
        Self::EditFailed,
        Self::FormActionFailed,
        Self::CommentActionFailed,
        Self::SearchFailed,
        Self::AssistantFailed,
        Self::ConvertFailed,
        Self::OrganizeFailed,
        Self::ProtectFailed,
        Self::RedactFailed,
        Self::LibraryFailed,
        Self::AppFailed,
    ];

    /// The area this event belongs to.
    #[must_use]
    pub const fn area(self) -> Area {
        match self {
            Self::OpenFailed => Area::Open,
            Self::SaveFailed => Area::Save,
            Self::ExportFailed => Area::Export,
            Self::PrintFailed => Area::Print,
            Self::SignFailed => Area::Sign,
            Self::OcrFailed => Area::Ocr,
            Self::EditFailed => Area::Edit,
            Self::FormActionFailed => Area::Forms,
            Self::CommentActionFailed => Area::Comments,
            Self::SearchFailed => Area::Search,
            Self::AssistantFailed => Area::Assistant,
            Self::ConvertFailed => Area::Convert,
            Self::OrganizeFailed => Area::Organize,
            Self::ProtectFailed => Area::Protect,
            Self::RedactFailed => Area::Redact,
            Self::LibraryFailed => Area::Library,
            Self::AppFailed => Area::App,
        }
    }

    /// The fixed message written to the file.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::OpenFailed => "Open failed",
            Self::SaveFailed => "Save failed",
            Self::ExportFailed => "Export failed",
            Self::PrintFailed => "Print failed",
            Self::SignFailed => "Signature action failed",
            Self::OcrFailed => "OCR failed",
            Self::EditFailed => "Edit failed",
            Self::FormActionFailed => "Form action failed",
            Self::CommentActionFailed => "Comment action failed",
            Self::SearchFailed => "Search failed",
            Self::AssistantFailed => "Assistant action failed",
            Self::ConvertFailed => "Convert failed",
            Self::OrganizeFailed => "Organize action failed",
            Self::ProtectFailed => "Protect action failed",
            Self::RedactFailed => "Redact action failed",
            Self::LibraryFailed => "Library action failed",
            Self::AppFailed => "App action failed",
        }
    }
}

/// Whether every byte is printable ASCII (`0x20..=0x7E`).
///
/// This is the single allow-list shared by [`FileName`] and the shell's
/// structured error details. It is safe by construction: any non-ASCII
/// character (accent, Arabic, Greek, tag character, soft hyphen, format
/// control, private use, unassigned) and any control or DEL is rejected.
#[must_use]
pub(crate) fn is_plain_ascii_file_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|byte| (0x20..=0x7e).contains(&byte))
}

/// A file name that is safe to record: never a directory or a path.
///
/// Build it with [`FileName::from_path`] (which keeps only the last component)
/// or [`FileName::new`] (which rejects separators, drive colons, control
/// characters, the `.`/`..` names, and anything outside plain printable ASCII).
/// The shell uses this type for every message that names a document.
///
/// The printable-ASCII rule is the same one the error banner uses for a file
/// name (`is_plain_ascii_file_name`). It makes the type safe by construction:
/// a tag character, soft hyphen, word joiner, format control, private-use or
/// unassigned character cannot enter a log line, so a later reader never has to
/// trust an invisible code point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileName(String);

impl FileName {
    /// Keep only the last component of `path`.
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        path.file_name()
            .and_then(|name| name.to_str())
            .and_then(Self::new)
    }

    /// Accept a bare file name, or `None` when `name` is a path or unsafe.
    #[must_use]
    pub fn new(name: &str) -> Option<Self> {
        let trimmed = name.trim();
        if trimmed.is_empty()
            || trimmed == "."
            || trimmed == ".."
            || trimmed
                .chars()
                .any(|character| matches!(character, '/' | '\\' | ':'))
            || !is_plain_ascii_file_name(trimmed)
        {
            return None;
        }
        Some(Self(sanitize_message(trimmed)))
    }

    /// The file name as stored.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FileName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// One parsed log record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppLogRecord {
    /// Time of the record as RFC 3339 UTC with milliseconds.
    pub time: String,
    /// Severity.
    pub level: Level,
    /// Subsystem.
    pub area: Area,
    /// Sanitized message.
    pub message: String,
    /// Application version that wrote the record.
    pub version: String,
    /// Process id that wrote the record.
    pub pid: u32,
    /// Per-process session id, so records from one run can be grouped.
    pub session: String,
    /// Monotonic write sequence inside the writing process.
    ///
    /// Older files did not store this field; it parses as `0` there, and the
    /// timestamp remains the primary order key.
    pub seq: u64,
}

impl AppLogRecord {
    /// One display line: time, level, area and message.
    #[must_use]
    pub fn display_line(&self) -> String {
        format!(
            "{} {} {} {}",
            self.time,
            self.level.as_str(),
            self.area.as_str(),
            self.message
        )
    }

    /// Serialize the record as one JSON line (without the trailing newline).
    fn to_json(&self) -> String {
        let mut out = String::with_capacity(160 + self.message.len());
        out.push_str("{\"time\":");
        push_json_string(&mut out, &self.time);
        out.push_str(",\"level\":");
        push_json_string(&mut out, self.level.as_str());
        out.push_str(",\"area\":");
        push_json_string(&mut out, self.area.as_str());
        out.push_str(",\"message\":");
        push_json_string(&mut out, &self.message);
        out.push_str(",\"version\":");
        push_json_string(&mut out, &self.version);
        out.push_str(",\"pid\":");
        out.push_str(&self.pid.to_string());
        out.push_str(",\"session\":");
        push_json_string(&mut out, &self.session);
        out.push_str(",\"seq\":");
        out.push_str(&self.seq.to_string());
        out.push('}');
        out
    }

    /// Parse one JSON line. Unknown levels/areas and bad fields are rejected.
    fn from_json(line: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(line).ok()?;
        let object = value.as_object()?;
        let text = |key: &str| object.get(key)?.as_str().map(str::to_owned);
        let level = Level::parse(&text("level")?)?;
        let area = Area::parse(&text("area")?)?;
        let pid = u32::try_from(object.get("pid")?.as_u64()?).ok()?;
        Some(Self {
            time: text("time")?,
            level,
            area,
            message: text("message")?,
            version: text("version")?,
            pid,
            session: text("session")?,
            // Files written before BUG-106 have no sequence; `0` keeps them
            // valid and ordered by their timestamp.
            seq: object
                .get("seq")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0),
        })
    }
}

/// Append `value` as a JSON string literal.
fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if other.is_control() => {
                out.push_str(&format!("\\u{:04x}", u32::from(other)));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

/// The per-user log directory.
///
/// Windows uses `%LOCALAPPDATA%\PDFXI\logs`, falling back to
/// `%USERPROFILE%\AppData\Local\PDFXI\logs`. Other platforms use
/// `$XDG_STATE_HOME/PDFXI/logs` or `~/.local/state/PDFXI/logs`. The OS
/// temporary directory is the last resort.
#[must_use]
pub fn default_directory() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(base) = non_empty_env("LOCALAPPDATA") {
            return PathBuf::from(base).join("PDFXI").join("logs");
        }
        if let Some(home) = non_empty_env("USERPROFILE") {
            return PathBuf::from(home)
                .join("AppData")
                .join("Local")
                .join("PDFXI")
                .join("logs");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(base) = non_empty_env("XDG_STATE_HOME") {
            return PathBuf::from(base).join("PDFXI").join("logs");
        }
        if let Some(home) = non_empty_env("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("PDFXI")
                .join("logs");
        }
    }
    std::env::temp_dir().join("PDFXI").join("logs")
}

/// Read an environment variable, treating an empty value as unset.
fn non_empty_env(name: &str) -> Option<String> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned())
}

/// Escape control characters, strip absolute paths and cap the length.
///
/// The result is plain text with no line breaks and at most
/// [`MAX_MESSAGE_CHARS`] characters. It is safe to put in a JSON string and in
/// the log window.
///
/// What is guaranteed:
///
/// - An absolute path that starts a token (a drive path such as `C:\...`, a UNC
///   path such as `\\server\share\...`, or a slash-rooted path such as `/home/...`)
///   is replaced by its last component when that component ends the path and has
///   an extension of one to five ASCII letters or digits (`pdfium.dll`,
///   `app.exe`, `secret.pdf`).
/// - Otherwise the whole path run, up to the next `")"`, quote, comma,
///   semicolon, `": "` or the end of the message, becomes `<path>`. A folder
///   tail such as `My Docs v1.2 notes\file` therefore cannot survive.
///
/// What is not guaranteed: the sanitizer is a log cleaner, not a boundary for
/// untrusted display text. A path that does not start a token with one of the
/// forms above, or a very long run with no delimiter, may still be shown. A
/// caller that shows raw error text to a person must use the shell's structured
/// error details (`UserError`) instead.
///
/// Every path run is scanned once and then consumed, so a hostile message cannot
/// make the scan quadratic. See [`sanitize_message_uncapped`] when the caller
/// appends text and caps last.
#[must_use]
pub fn sanitize_message(message: &str) -> String {
    // The result is capped at 500 characters, so only enough input to fill that
    // cap (plus room for control escapes) is worth scanning. A hostile 1 MB
    // message therefore cannot make this function do 1 MB of work per call
    // unless one path run itself spans it.
    let stripped = strip_absolute_paths_limited(message, MAX_MESSAGE_CHARS + 16);
    truncate_chars(&escape_controls(&stripped), MAX_MESSAGE_CHARS)
}

/// Sanitize a message without the length cap.
///
/// The caller may append an explanation (an operating-system error, a file
/// name) and apply the cap afterwards, so a token is never split in the middle.
#[must_use]
pub fn sanitize_message_uncapped(message: &str) -> String {
    escape_controls(&strip_absolute_paths(message))
}

/// Replace every absolute path with its last component or `<path>`.
fn strip_absolute_paths(message: &str) -> String {
    strip_absolute_paths_limited(message, usize::MAX)
}

/// Replace absolute paths, stopping once `limit` output characters exist.
///
/// The caller only needs the prefix when it will cap the result. Stopping early
/// keeps a hostile message cheap without changing the first `limit`
/// characters.
fn strip_absolute_paths_limited(message: &str, limit: usize) -> String {
    let chars: Vec<char> = message.chars().collect();
    let mut out = String::with_capacity(message.len().min(limit.saturating_mul(8).max(128)));
    let mut written = 0;
    let mut index = 0;
    while index < chars.len() && written < limit {
        let character = chars[index];
        if is_path_start(&chars, index) {
            let quoted = index > 0 && chars[index - 1] == '"';
            let (end, replacement) = path_replacement(&chars, index, quoted);
            match replacement {
                Some(name) => {
                    written += name.chars().count();
                    out.push_str(&name);
                }
                None => {
                    written += "<path>".chars().count();
                    out.push_str("<path>");
                }
            }
            // A path run always consumes at least its first character.
            index = end.max(index + 1);
            continue;
        }
        out.push(character);
        written += 1;
        index += 1;
    }
    out
}

/// Whether `index` starts an absolute path inside a free-form message.
fn is_path_start(chars: &[char], index: usize) -> bool {
    if index > 0 {
        let previous = chars[index - 1];
        let boundary = previous.is_whitespace()
            || matches!(
                previous,
                '"' | '\'' | '(' | '[' | '{' | '<' | '=' | ':' | ',' | ';'
            );
        if !boundary {
            return false;
        }
    }
    let Some(&first) = chars.get(index) else {
        return false;
    };
    // A drive path such as C:\folder\file.pdf.
    if first.is_ascii_alphabetic()
        && chars.get(index + 1) == Some(&':')
        && chars
            .get(index + 2)
            .is_some_and(|next| matches!(next, '\\' | '/'))
    {
        return true;
    }
    // A UNC path such as \\server\share\file.pdf.
    if first == '\\' && chars.get(index + 1) == Some(&'\\') {
        return true;
    }
    // A slash-rooted path such as /home/user/file.pdf. A lone slash or a
    // separator in prose ("save/export") is not a rooted path.
    if first == '/' {
        return chars
            .get(index + 1)
            .is_some_and(|next| !next.is_whitespace() && *next != '/');
    }
    false
}

/// Index one past the path token that starts at `start`, and what replaces it.
///
/// A quoted path ends at its closing quote and keeps its last component when
/// that component ends in a short extension. An unquoted path is scanned once
/// from `start` to the next run boundary. The final extension is kept only when
/// no path separator follows it, so a folder tail such as
/// `My Docs v1.2 notes\file` falls back to `<path>` instead of keeping
/// `v1.2 notes\file`. Everything else becomes `<path>` as a whole, up to that
/// boundary, so no tail words survive.
fn path_replacement(chars: &[char], start: usize, quoted: bool) -> (usize, Option<String>) {
    if quoted {
        let mut closing = start;
        while closing < chars.len() {
            let character = chars[closing];
            if character == '"' {
                break;
            }
            if matches!(character, '\n' | '\r') || character.is_control() {
                break;
            }
            closing += 1;
        }
        let (candidate, last_separator) = scan_path_run(chars, start, closing);
        let replacement = match candidate {
            Some((dot, extension_end))
                if last_separator.is_none_or(|separator| separator <= dot) =>
            {
                component_name(chars, start, extension_end)
            }
            _ => None,
        };
        return (closing, replacement);
    }
    let end = path_run_end(chars, start);
    let (candidate, last_separator) = scan_path_run(chars, start, end);
    if let Some((dot, extension_end)) = candidate
        && last_separator.is_none_or(|separator| separator <= dot)
        && let Some(name) = component_name(chars, start, extension_end)
    {
        return (extension_end, Some(name));
    }
    (end, None)
}

/// The first index after `start` that ends a path run.
///
/// The run includes spaces because a real path can contain them. It ends at a
/// quote, comma, semicolon, control character, `": "` or a closing bracket that
/// is not followed by another path separator.
fn path_run_end(chars: &[char], start: usize) -> usize {
    let mut index = start;
    while index < chars.len() {
        let character = chars[index];
        if matches!(character, '"' | '\'' | ',' | ';') || character.is_control() {
            break;
        }
        if character == ':'
            && chars
                .get(index + 1)
                .is_some_and(|next| next.is_whitespace())
        {
            break;
        }
        if matches!(character, ')' | ']' | '}') && bracket_ends_path(chars, index) {
            break;
        }
        index += 1;
    }
    index
}

/// Whether the closing brackets at `at` really end a path.
///
/// A bracket inside a file name (`secret (1).pdf`, `(v2.1)\secret.pdf`) is part
/// of the run; one followed by prose or the end of the message is not.
fn bracket_ends_path(chars: &[char], at: usize) -> bool {
    let mut index = at;
    while index < chars.len() && matches!(chars[index], ')' | ']' | '}') {
        index += 1;
    }
    match chars.get(index) {
        None => true,
        Some(next) => {
            next.is_whitespace()
                || matches!(
                    next,
                    '"' | '\'' | ',' | ';' | ')' | ']' | '}' | '!' | '?' | ':'
                )
        }
    }
}

/// The last short extension and the last separator inside one path run.
///
/// The scan is a single pass over `[start, end)`. An extension is a dot followed
/// by one to five ASCII letters or digits and then a boundary; a later separator
/// after that extension means the path continues, so the caller rejects it.
fn scan_path_run(
    chars: &[char],
    start: usize,
    end: usize,
) -> (Option<(usize, usize)>, Option<usize>) {
    let mut candidate = None;
    let mut last_separator = None;
    let mut index = start;
    while index < end {
        match chars[index] {
            '\\' | '/' => last_separator = Some(index),
            '.' => {
                let mut extension_end = index + 1;
                while extension_end < end && chars[extension_end].is_ascii_alphanumeric() {
                    extension_end += 1;
                }
                let length = extension_end - index - 1;
                let boundary = extension_end == end
                    || chars
                        .get(extension_end)
                        .is_some_and(|next| is_extension_boundary(*next));
                if (1..=5).contains(&length) && boundary && index > start {
                    candidate = Some((index, extension_end));
                }
            }
            _ => {}
        }
        index += 1;
    }
    (candidate, last_separator)
}

/// A character that may follow a path-ending extension.
fn is_extension_boundary(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            ':' | '"' | '\'' | ')' | ']' | '}' | ',' | ';' | '?' | '!'
        )
}

/// The last path component in `[start, end)`, when it is short enough.
fn component_name(chars: &[char], start: usize, end: usize) -> Option<String> {
    if end <= start {
        return None;
    }
    let mut component_start = start;
    for (offset, character) in chars[start..end].iter().enumerate() {
        if matches!(character, '\\' | '/') {
            component_start = start + offset + 1;
        }
    }
    while component_start < end && chars[component_start].is_whitespace() {
        component_start += 1;
    }
    let mut component_end = end;
    while component_end > component_start
        && matches!(
            chars[component_end - 1],
            '.' | ',' | ';' | ':' | ')' | ']' | '}' | '"' | '\''
        )
    {
        component_end -= 1;
    }
    let length = component_end - component_start;
    if length == 0 || length > MAX_FILE_COMPONENT_CHARS {
        return None;
    }
    Some(chars[component_start..component_end].iter().collect())
}

/// Escape line breaks, control characters and bidi/format controls.
///
/// The bidirectional overrides and isolates can visually reorder a log line or
/// a banner, so they are escaped like control characters even though Unicode
/// does not classify them as controls. The shell's structured error details use
/// this as their final guard too.
pub(crate) fn escape_controls(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    for character in message.chars() {
        match character {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if other.is_control() || is_bidi_control(other) => {
                out.push_str(&format!("\\u{:04x}", u32::from(other)));
            }
            other => out.push(other),
        }
    }
    out
}

/// Whether `character` is a bidirectional format control.
fn is_bidi_control(character: char) -> bool {
    matches!(
        character,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

/// Keep the first `limit` characters, marking a cut with an ellipsis.
fn truncate_chars(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_owned();
    }
    let mut out: String = value.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// A file and how many bytes it currently holds.
struct SyncWriter {
    path: PathBuf,
    rotated: PathBuf,
    max_bytes: u64,
    file: Option<File>,
    written: u64,
}

impl SyncWriter {
    /// A writer that opens the file lazily on the first record.
    fn new(path: PathBuf, max_bytes: u64) -> Self {
        Self {
            rotated: path.with_file_name(ROTATED_FILE_NAME),
            path,
            max_bytes,
            file: None,
            written: 0,
        }
    }

    /// Open the current file in append mode and learn its length.
    fn ensure_open(&mut self) -> io::Result<()> {
        if self.file.is_some() {
            return Ok(());
        }
        if let Some(parent) = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        self.written = file.metadata().map_or(0, |metadata| metadata.len());
        self.file = Some(file);
        Ok(())
    }

    /// Rotate the current file to the one rotated name and start over.
    fn rotate(&mut self) -> io::Result<()> {
        self.file = None;
        remove_with_retry(&self.rotated)?;
        rename_with_retry(&self.path, &self.rotated)?;
        fs::create_dir_all(self.path.parent().unwrap_or_else(|| Path::new(".")))?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        self.written = 0;
        self.file = Some(file);
        Ok(())
    }

    /// Write one record line, rotating first when the line would exceed the cap.
    fn write_record(&mut self, record: &AppLogRecord) -> io::Result<()> {
        let line = record.to_json();
        let bytes = line.as_bytes();
        self.ensure_open()?;
        if self.written > 0 && self.written + bytes.len() as u64 + 1 > self.max_bytes {
            self.rotate()?;
        }
        let Some(file) = self.file.as_mut() else {
            return Err(io::Error::other("the log file is not open"));
        };
        file.write_all(bytes)?;
        file.write_all(b"\n")?;
        self.written += bytes.len() as u64 + 1;
        Ok(())
    }

    /// Flush the current file, if one is open.
    fn flush(&mut self) -> io::Result<()> {
        match self.file.as_mut() {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }

    /// Remove both files and reopen the current one empty.
    fn clear(&mut self) -> io::Result<()> {
        self.file = None;
        remove_with_retry(&self.path)?;
        remove_with_retry(&self.rotated)?;
        self.written = 0;
        self.ensure_open()
    }
}

/// Remove `path`, retrying briefly while a Windows reader or indexer lets go.
///
/// A missing file is success. Readers open the log with delete sharing, so a
/// retry only covers the narrow window in which another process still holds an
/// old handle.
fn remove_with_retry(path: &Path) -> io::Result<()> {
    for attempt in 0..5 {
        match fs::remove_file(path) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) if attempt == 4 => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    Ok(())
}

/// Rename `from` to `to`, retrying briefly for the same reason.
fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    for attempt in 0..5 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) if attempt == 4 => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    Ok(())
}

/// Open a log file for reading while allowing writers, readers and delete to
/// share it on Windows.
fn open_for_read(path: &Path) -> io::Result<File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE.
        const SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
        OpenOptions::new()
            .read(true)
            .share_mode(SHARE_ALL)
            .open(path)
    }
    #[cfg(not(windows))]
    {
        File::open(path)
    }
}

/// What happened to a request to remove both log files.
///
/// A worker-backed writer can only promise that the request was queued; the
/// caller is told that with [`ClearOutcome::Queued`] and observes completion
/// through [`AppLog::clear_failures`] and a re-read. A synchronous writer has
/// already finished when it returns [`ClearOutcome::Cleared`] or
/// [`ClearOutcome::SyncFailed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearOutcome {
    /// The worker accepted the request and will clear asynchronously.
    Queued,
    /// A synchronous writer removed both files before returning.
    Cleared,
    /// The writer channel is full, so the request was dropped.
    Busy,
    /// No writer is active, so there is nothing to clear.
    Disabled,
    /// The worker channel is disconnected, so the request could not be
    /// delivered; the writer thread stopped.
    Failed,
    /// A synchronous writer could not remove the files, usually because a
    /// program is holding one of them.
    SyncFailed,
}

/// Messages sent to the writer worker.
enum Message {
    /// One record to append.
    Record(AppLogRecord),
    /// Flush everything written so far, then acknowledge.
    Flush(Sender<()>),
    /// Remove both files. The worker records a failure in the shared counter.
    Clear,
}

/// The application's structured log writer.
///
/// Construction is cheap: the default value is disabled and writes nothing.
/// [`AppLog::platform`] and [`AppLog::with_directory`] start the worker. Each
/// value drops its worker and flushes on drop.
pub struct AppLog {
    path: PathBuf,
    max_bytes: u64,
    session: String,
    sender: Option<SyncSender<Message>>,
    worker: Option<JoinHandle<()>>,
    sync: Option<Arc<Mutex<SyncWriter>>>,
    failed: Arc<AtomicU64>,
    dropped: Arc<AtomicU64>,
    /// Worker-side clear attempts that failed. A queued clear has no ack, so the
    /// window polls this counter while it waits for the rows to empty.
    clear_failures: Arc<AtomicU64>,
    /// Test-only receiver that keeps a deliberately full channel stalled.
    #[cfg(test)]
    _stall_receiver: Option<Receiver<Message>>,
}

impl Default for AppLog {
    /// A disabled writer. It writes nothing until replaced by a real one.
    fn default() -> Self {
        Self {
            path: default_directory(),
            max_bytes: DEFAULT_MAX_BYTES,
            session: new_session_id(),
            sender: None,
            worker: None,
            sync: None,
            failed: Arc::new(AtomicU64::new(0)),
            dropped: Arc::new(AtomicU64::new(0)),
            clear_failures: Arc::new(AtomicU64::new(0)),
            #[cfg(test)]
            _stall_receiver: None,
        }
    }
}

impl AppLog {
    /// The shipped writer: the per-user directory and the default size cap.
    #[must_use]
    pub fn platform() -> Self {
        Self::with_directory(default_directory())
    }

    /// A writer for an explicit directory. Tests and captures use this.
    #[must_use]
    pub fn with_directory(directory: impl Into<PathBuf>) -> Self {
        Self::with_options(directory.into(), DEFAULT_MAX_BYTES)
    }

    /// A writer with an explicit directory and size cap, for rotation tests.
    #[must_use]
    pub fn with_options(directory: PathBuf, max_bytes: u64) -> Self {
        let path = directory.join(LOG_FILE_NAME);
        let failed = Arc::new(AtomicU64::new(0));
        let dropped = Arc::new(AtomicU64::new(0));
        let clear_failures = Arc::new(AtomicU64::new(0));
        let session = new_session_id();
        let (sender, receiver) = mpsc::sync_channel(CHANNEL_CAPACITY);
        let worker_failed = Arc::clone(&failed);
        let worker_clear_failures = Arc::clone(&clear_failures);
        let worker_path = path.clone();
        let worker = std::thread::Builder::new()
            .name("pdfxi-app-log".to_owned())
            .spawn(move || {
                worker_loop(
                    receiver,
                    worker_path,
                    max_bytes,
                    worker_failed,
                    worker_clear_failures,
                );
            })
            .ok();
        let (sender, sync) = if worker.is_some() {
            (Some(sender), None)
        } else {
            // A thread could not start. Keep the app alive by writing on the
            // caller's thread; a slow disk may delay that one line, never fail
            // the action.
            drop(sender);
            (
                None,
                Some(Arc::new(Mutex::new(SyncWriter::new(
                    path.clone(),
                    max_bytes,
                )))),
            )
        };
        Self {
            path,
            max_bytes,
            session,
            sender,
            worker,
            sync,
            failed,
            dropped,
            clear_failures,
            #[cfg(test)]
            _stall_receiver: None,
        }
    }

    /// A test writer whose channel is already full and whose worker never
    /// runs. Reads and non-blocking flushes must still return immediately.
    #[cfg(test)]
    pub(crate) fn stalled_for_test(directory: PathBuf) -> Self {
        let (sender, receiver) = mpsc::sync_channel(1);
        let (ack, _wait) = mpsc::channel();
        let _ = sender.try_send(Message::Flush(ack));
        Self {
            path: directory.join(LOG_FILE_NAME),
            max_bytes: DEFAULT_MAX_BYTES,
            session: new_session_id(),
            sender: Some(sender),
            worker: None,
            sync: None,
            failed: Arc::new(AtomicU64::new(0)),
            dropped: Arc::new(AtomicU64::new(0)),
            clear_failures: Arc::new(AtomicU64::new(0)),
            _stall_receiver: Some(receiver),
        }
    }

    /// A test writer whose channel accepts a Clear but has no worker, so the
    /// request is queued and never completes. The window must retry its reload
    /// only up to a bound instead of waiting forever.
    #[cfg(test)]
    pub(crate) fn queued_clear_for_test(directory: PathBuf) -> Self {
        let (sender, receiver) = mpsc::sync_channel(16);
        Self {
            path: directory.join(LOG_FILE_NAME),
            max_bytes: DEFAULT_MAX_BYTES,
            session: new_session_id(),
            sender: Some(sender),
            worker: None,
            sync: None,
            failed: Arc::new(AtomicU64::new(0)),
            dropped: Arc::new(AtomicU64::new(0)),
            clear_failures: Arc::new(AtomicU64::new(0)),
            _stall_receiver: Some(receiver),
        }
    }

    /// A test writer with no worker at all. It records nothing and
    /// [`Self::request_clear`] reports [`ClearOutcome::Disabled`].
    #[cfg(test)]
    pub(crate) fn disabled_for_test(directory: PathBuf) -> Self {
        Self {
            path: directory.join(LOG_FILE_NAME),
            max_bytes: DEFAULT_MAX_BYTES,
            session: new_session_id(),
            sender: None,
            worker: None,
            sync: None,
            failed: Arc::new(AtomicU64::new(0)),
            dropped: Arc::new(AtomicU64::new(0)),
            clear_failures: Arc::new(AtomicU64::new(0)),
            _stall_receiver: None,
        }
    }

    /// A test writer whose worker channel is already disconnected, so a write
    /// or a Clear fails as if the writer thread had died.
    #[cfg(test)]
    pub(crate) fn dead_writer_for_test(directory: PathBuf) -> Self {
        let (sender, receiver) = mpsc::sync_channel(16);
        drop(receiver);
        Self {
            path: directory.join(LOG_FILE_NAME),
            max_bytes: DEFAULT_MAX_BYTES,
            session: new_session_id(),
            sender: Some(sender),
            worker: None,
            sync: None,
            failed: Arc::new(AtomicU64::new(0)),
            dropped: Arc::new(AtomicU64::new(0)),
            clear_failures: Arc::new(AtomicU64::new(0)),
            _stall_receiver: None,
        }
    }

    /// A synchronous-fallback writer with no worker. Clear runs on the caller's
    /// thread, so a blocked file makes it return [`ClearOutcome::SyncFailed`]
    /// while the writer itself is still alive.
    #[cfg(test)]
    pub(crate) fn sync_for_test(directory: PathBuf) -> Self {
        let path = directory.join(LOG_FILE_NAME);
        Self {
            sync: Some(Arc::new(Mutex::new(SyncWriter::new(
                path.clone(),
                DEFAULT_MAX_BYTES,
            )))),
            path,
            max_bytes: DEFAULT_MAX_BYTES,
            session: new_session_id(),
            sender: None,
            worker: None,
            failed: Arc::new(AtomicU64::new(0)),
            dropped: Arc::new(AtomicU64::new(0)),
            clear_failures: Arc::new(AtomicU64::new(0)),
            _stall_receiver: None,
        }
    }

    /// True when this value actually records anything.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.sender.is_some() || self.sync.is_some()
    }

    /// Directory that holds the log files.
    #[must_use]
    pub fn directory(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new("."))
    }

    /// Size cap for the current file, in bytes.
    #[must_use]
    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    /// Session id shared by every record this writer produces.
    #[must_use]
    pub fn session_id(&self) -> &str {
        &self.session
    }

    /// Records that could not be written.
    #[must_use]
    pub fn failed_writes(&self) -> u64 {
        self.failed.load(Ordering::Relaxed)
    }

    /// Records dropped because the writer channel was full.
    #[must_use]
    pub fn dropped_writes(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Queued clear attempts the worker could not complete.
    ///
    /// A worker-backed clear is asynchronous and has no acknowledgement, so the
    /// App log window takes this counter before requesting a clear and polls it
    /// while it waits for the rows to empty. A value above the baseline is a
    /// real failure even when the rows already look empty.
    #[must_use]
    pub fn clear_failures(&self) -> u64 {
        self.clear_failures.load(Ordering::Relaxed)
    }

    /// Record an error message.
    pub fn error(&self, area: Area, message: &str) {
        self.log(Level::Error, area, message);
    }

    /// Record a warning message.
    pub fn warn(&self, area: Area, message: &str) {
        self.log(Level::Warn, area, message);
    }

    /// Record an informational message.
    pub fn info(&self, area: Area, message: &str) {
        self.log(Level::Info, area, message);
    }

    /// Record one message, sanitized before it leaves this call.
    pub fn log(&self, level: Level, area: Area, message: &str) {
        if !self.is_enabled() {
            return;
        }
        let record = AppLogRecord {
            time: now_rfc3339(),
            level,
            area,
            message: sanitize_message(message),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            pid: std::process::id(),
            session: self.session.clone(),
            seq: NEXT_SEQUENCE.fetch_add(1, Ordering::Relaxed),
        };
        if let Some(sender) = &self.sender {
            match sender.try_send(Message::Record(record)) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => {
                    self.dropped.fetch_add(1, Ordering::Relaxed);
                }
                Err(TrySendError::Disconnected(_)) => {
                    self.failed.fetch_add(1, Ordering::Relaxed);
                }
            }
        } else if let Some(writer) = &self.sync {
            let Ok(mut writer) = writer.lock() else {
                self.failed.fetch_add(1, Ordering::Relaxed);
                return;
            };
            if writer.write_record(&record).is_err() {
                self.failed.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Wait until every record sent before this call is on disk.
    ///
    /// Only tests and the shutdown path call this. The viewer never waits for
    /// a flush on the paint or keystroke path; use [`Self::request_flush`]
    /// there. The wait is bounded at one second.
    pub fn flush(&self) {
        if let Some(sender) = &self.sender {
            let (ack, wait) = mpsc::channel();
            if sender.send(Message::Flush(ack)).is_ok() {
                let _ = wait.recv_timeout(Duration::from_secs(1));
            }
        } else if let Some(writer) = &self.sync
            && let Ok(mut writer) = writer.lock()
        {
            let _ = writer.flush();
        }
    }

    /// Ask the writer to flush without waiting.
    ///
    /// This is the only flush the viewer calls. A full channel drops the
    /// request and returns immediately, so a stalled writer can never block
    /// the UI thread.
    pub fn request_flush(&self) {
        if let Some(sender) = &self.sender {
            let (ack, _wait) = mpsc::channel();
            let _ = sender.try_send(Message::Flush(ack));
        } else if let Some(writer) = &self.sync
            && let Ok(mut writer) = writer.lock()
        {
            let _ = writer.flush();
        }
    }

    /// Ask the writer to remove both log files without waiting.
    ///
    /// A worker-backed writer returns [`ClearOutcome::Queued`] once the request
    /// is in the channel and reports what happened later through
    /// [`Self::clear_failures`] plus a re-read. A full channel returns
    /// [`ClearOutcome::Busy`] instead of blocking the UI thread. A synchronous
    /// writer has already finished when this returns and reports
    /// [`ClearOutcome::Cleared`] or [`ClearOutcome::SyncFailed`]. A queued
    /// clear is ordered before later records, so it never deletes a line
    /// written after the request.
    pub fn request_clear(&self) -> ClearOutcome {
        if let Some(sender) = &self.sender {
            return match sender.try_send(Message::Clear) {
                Ok(()) => ClearOutcome::Queued,
                Err(TrySendError::Full(_)) => ClearOutcome::Busy,
                Err(TrySendError::Disconnected(_)) => ClearOutcome::Failed,
            };
        }
        if let Some(writer) = &self.sync
            && let Ok(mut writer) = writer.lock()
        {
            return if writer.clear().is_ok() {
                ClearOutcome::Cleared
            } else {
                ClearOutcome::SyncFailed
            };
        }
        ClearOutcome::Disabled
    }

    /// Clear and wait for the worker to finish. Tests and shutdown only.
    #[cfg(test)]
    pub(crate) fn clear_and_wait(&self) -> bool {
        if !matches!(
            self.request_clear(),
            ClearOutcome::Queued | ClearOutcome::Cleared
        ) {
            return false;
        }
        self.flush();
        true
    }
}

impl Drop for AppLog {
    fn drop(&mut self) {
        // Dropping the sender closes the channel; the worker flushes and exits.
        self.sender = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// The writer worker: append, flush and clear until the channel closes.
fn worker_loop(
    receiver: Receiver<Message>,
    path: PathBuf,
    max_bytes: u64,
    failed: Arc<AtomicU64>,
    clear_failures: Arc<AtomicU64>,
) {
    let mut writer = SyncWriter::new(path, max_bytes);
    while let Ok(message) = receiver.recv() {
        match message {
            Message::Record(record) => {
                if writer.write_record(&record).is_err() {
                    failed.fetch_add(1, Ordering::Relaxed);
                }
            }
            Message::Flush(ack) => {
                let _ = writer.flush();
                let _ = ack.send(());
            }
            Message::Clear => {
                if writer.clear().is_err() {
                    clear_failures.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
    let _ = writer.flush();
}

/// Record a panic from the viewer wrapper's panic hook.
///
/// Builds a platform writer, appends the message and location, then drops the
/// writer, which flushes. A failure to write is ignored: a panic hook must not
/// panic again.
pub fn log_panic(message: &str, location: &str) {
    let log = AppLog::platform();
    log.error(Area::App, &format!("panic: {message} at {location}"));
    log.flush();
}

/// Reader options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadOptions {
    /// Keep only this exact level when set.
    pub level: Option<Level>,
    /// Case-insensitive substring searched in the message when set.
    pub search: Option<String>,
    /// Maximum number of rows to return. Clamped to [`MAX_READ_LIMIT`].
    pub limit: usize,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            level: None,
            search: None,
            limit: DEFAULT_READ_LIMIT,
        }
    }
}

impl ReadOptions {
    /// Options with a row limit and no filters.
    #[must_use]
    pub fn with_limit(limit: usize) -> Self {
        Self {
            limit,
            ..Self::default()
        }
    }
}

/// Result of one read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppLogRead {
    /// Matching records, newest first.
    pub records: Vec<AppLogRecord>,
    /// Lines that were not valid JSON records.
    pub skipped_lines: usize,
    /// Lines examined before the result was complete.
    pub scanned_lines: usize,
    /// True when at least one further matching record was left out.
    pub truncated: bool,
}

/// Reads the app log from one directory.
#[derive(Clone)]
pub struct AppLogReader {
    directory: PathBuf,
    /// Test-only hook run after each file is opened, so a rotation can be
    /// injected deterministically between the two reads.
    #[cfg(test)]
    between_reads: Option<Arc<dyn Fn(usize) + Send + Sync>>,
}

impl fmt::Debug for AppLogReader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppLogReader")
            .field("directory", &self.directory)
            .finish()
    }
}

impl AppLogReader {
    /// A reader for an explicit directory.
    #[must_use]
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            #[cfg(test)]
            between_reads: None,
        }
    }

    /// Run `hook` with the file index after each file is opened. Tests only.
    #[cfg(test)]
    pub(crate) fn with_between_reads(
        mut self,
        hook: impl Fn(usize) + Send + Sync + 'static,
    ) -> Self {
        self.between_reads = Some(Arc::new(hook));
        self
    }

    /// A reader for the per-user log directory.
    #[must_use]
    pub fn platform() -> Self {
        Self::new(default_directory())
    }

    /// The directory this reader looks in.
    #[must_use]
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Read newest first, with the requested filter, search and row bound.
    ///
    /// The current file is read before the rotated one. Each read records the
    /// file length and modification time; both files are re-stat'ed afterwards
    /// and a changed file is read again, so a rotation between the two opens
    /// cannot lose a line. Records are then de-duplicated by
    /// `(time, pid, session, area, message, seq)` and sorted newest first by
    /// timestamp, then by the writer's monotonic sequence, so the same line
    /// seen in both files appears once and equal milliseconds keep their
    /// write order. A missing directory or file is an empty result, not an
    /// error.
    #[must_use]
    pub fn read(&self, options: &ReadOptions) -> AppLogRead {
        let limit = options.limit.clamp(1, MAX_READ_LIMIT);
        let needle = options
            .search
            .as_deref()
            .map(str::trim)
            .filter(|search| !search.is_empty())
            .map(str::to_lowercase);
        let names = [LOG_FILE_NAME, ROTATED_FILE_NAME];
        let mut texts = Vec::new();
        let mut snapshots = Vec::new();
        #[cfg(test)]
        let mut file_index = 0usize;
        // The index is only used by the test-only rotation hook, so a normal
        // build has no counter at all; clippy cannot see the cfg split.
        #[allow(clippy::explicit_counter_loop)]
        for name in &names {
            let path = self.directory.join(name);
            snapshots.push(file_snapshot(&path));
            if let Some(text) = read_bounded(&path) {
                texts.push(text);
            }
            #[cfg(test)]
            {
                if let Some(hook) = &self.between_reads {
                    hook(file_index);
                }
                file_index += 1;
            }
        }
        // A file that changed after its snapshot (a rotation or an append) is
        // read once more. The old and new text are both kept; de-duplication
        // removes the overlap.
        for (index, name) in names.iter().enumerate() {
            let path = self.directory.join(name);
            if file_snapshot(&path) != snapshots[index]
                && let Some(text) = read_bounded(&path)
            {
                texts.push(text);
            }
        }
        let mut result = AppLogRead::default();
        let mut records = Vec::new();
        for text in &texts {
            for line in text.lines().rev() {
                if line.trim().is_empty() {
                    continue;
                }
                result.scanned_lines += 1;
                let Some(record) = AppLogRecord::from_json(line) else {
                    result.skipped_lines += 1;
                    continue;
                };
                if options.level.is_some_and(|level| record.level != level) {
                    continue;
                }
                if let Some(needle) = &needle
                    && !record.message.to_lowercase().contains(needle)
                {
                    continue;
                }
                records.push(record);
            }
        }
        records.sort_by(|left, right| {
            right
                .time
                .cmp(&left.time)
                .then_with(|| right.seq.cmp(&left.seq))
        });
        let mut seen = std::collections::BTreeSet::new();
        records.retain(|record| {
            seen.insert((
                record.time.clone(),
                record.pid,
                record.session.clone(),
                record.area,
                record.seq,
                record.message.clone(),
            ))
        });
        result.truncated = records.len() > limit;
        records.truncate(limit);
        result.records = records;
        result
    }
}

/// Length and modification time of a log file, used to detect a change while
/// it is being read.
fn file_snapshot(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

/// Read up to [`MAX_READ_BYTES`] of a file as text, or `None` when missing.
fn read_bounded(path: &Path) -> Option<String> {
    let mut file = open_for_read(path).ok()?;
    let mut bytes = Vec::new();
    std::io::Read::by_ref(&mut file)
        .take(MAX_READ_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Current time as RFC 3339 UTC with milliseconds.
fn now_rfc3339() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format_rfc3339(duration.as_secs(), duration.subsec_millis())
}

/// Format Unix seconds and milliseconds as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
fn format_rfc3339(seconds: u64, millis: u32) -> String {
    let days = (seconds / 86_400) as i64;
    let day_seconds = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        day_seconds / 3600,
        (day_seconds % 3600) / 60,
        day_seconds % 60
    )
}

/// Convert days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    (year + i64::from(month <= 2), month as u32, day as u32)
}

/// A per-process session id used to group records from one run.
fn new_session_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos() as u64);
    format!("{:x}{:08x}", std::process::id(), nanos)
}

#[cfg(test)]
mod tests {
    use super::*;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// A per-call directory that removes exactly itself on drop.
    ///
    /// The name mixes the PID, the wall clock in nanoseconds, a per-process
    /// counter and a stack address, so a reused PID cannot land in a previous
    /// run's folder (BUG-106). `create_dir` (not `create_dir_all`) is called
    /// only after proving the path is absent; an `AlreadyExists` race tries the
    /// next name instead of adopting stale records.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl std::ops::Deref for TempDir {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    /// A per-process address component that changes between runs even when the
    /// OS reuses a PID.
    fn random_component() -> u64 {
        let marker = 0u8;
        let address = std::ptr::addr_of!(marker) as usize as u64;
        address.rotate_left(17) ^ u64::from(std::process::id())
    }

    fn temp_dir(tag: &str) -> TempDir {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/app-log");
        fs::create_dir_all(&root).expect("create the app-log temp root");
        for _ in 0..64 {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!(
                "{}-{tag}-{nanos:x}-{unique:x}-{:x}",
                std::process::id(),
                random_component()
            ));
            if dir.exists() {
                continue;
            }
            match fs::create_dir(&dir) {
                Ok(()) => return TempDir { path: dir },
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create the temporary directory: {error}"),
            }
        }
        panic!("could not create a fresh app-log temporary directory");
    }

    fn write(log: &AppLog, message: &str) {
        log.info(Area::App, message);
    }

    fn read_all(log: &AppLog) -> Vec<AppLogRecord> {
        log.flush();
        AppLogReader::new(log.directory())
            .read(&ReadOptions::with_limit(MAX_READ_LIMIT))
            .records
    }

    #[test]
    fn records_round_trip_newest_first_with_every_field() {
        let dir = temp_dir("roundtrip");
        let log = AppLog::with_directory(dir.path().to_path_buf());
        log.info(Area::Open, "Open finished");
        log.error(Area::Forms, "Fill text failed for report.pdf");
        log.warn(Area::Search, "Search was refused");
        let records = read_all(&log);
        assert_eq!(records.len(), 3);
        assert!(
            records[0].seq > records[1].seq && records[1].seq > records[2].seq,
            "same-millisecond records keep their write order: {:?}",
            records.iter().map(|r| r.seq).collect::<Vec<_>>()
        );
        assert_eq!(records[0].level, Level::Warn);
        assert_eq!(records[0].area, Area::Search);
        assert_eq!(records[1].level, Level::Error);
        assert_eq!(records[1].area, Area::Forms);
        assert_eq!(records[2].message, "Open finished");
        assert_eq!(records[2].version, env!("CARGO_PKG_VERSION"));
        assert_eq!(records[2].pid, std::process::id());
        assert!(!records[2].session.is_empty());
        assert!(
            records[2].time.ends_with('Z'),
            "time is UTC: {}",
            records[2].time
        );
        assert!(
            records[2].time.contains('T'),
            "time is RFC 3339: {}",
            records[2].time
        );
    }

    #[test]
    fn the_current_file_stays_within_the_size_cap_and_rotates_once() {
        let dir = temp_dir("rotation");
        // A record now also carries its monotonic sequence (BUG-106), which
        // makes each line a little longer; the cap is a byte budget, so it is
        // raised rather than dropping the rotation assertion.
        let log = AppLog::with_options(dir.path().to_path_buf(), 480);
        for index in 0..12 {
            write(&log, &format!("Record number {index}"));
        }
        log.flush();
        let current = fs::metadata(dir.join(LOG_FILE_NAME)).expect("current file");
        let rotated = fs::metadata(dir.join(ROTATED_FILE_NAME)).expect("rotated file");
        assert!(
            current.len() <= 480,
            "current file grew to {} bytes",
            current.len()
        );
        assert!(rotated.len() <= 480);
        assert!(log.failed_writes() == 0, "writes failed");
        assert_eq!(
            fs::read_dir(dir.path()).expect("directory").count(),
            2,
            "exactly one rotated file is kept"
        );
        let records = read_all(&log);
        assert!(
            records.len() >= 3,
            "records across both files: {}",
            records.len()
        );
        let _ = fs::remove_dir_all(dir.path());
    }

    #[test]
    fn corrupt_lines_are_skipped_and_counted() {
        let dir = temp_dir("corrupt");
        let log = AppLog::with_directory(dir.path().to_path_buf());
        write(&log, "A valid record");
        log.flush();
        let path = dir.join(LOG_FILE_NAME);
        let mut text = fs::read_to_string(&path).expect("read the log");
        text.push_str("this is not json\n");
        text.push_str("{\"time\":\"x\",\"level\":\"nope\"}\n");
        text.push_str("{\"time\":\"x\",\"level\":\"info\",\"area\":\"app\",\"message\":\"m\",\"version\":\"v\",\"pid\":1,\"session\":\"s\"}\n");
        fs::write(&path, text).expect("write the mixed file");
        let read = AppLogReader::new(dir.path()).read(&ReadOptions::with_limit(10));
        assert_eq!(read.records.len(), 2, "valid lines survive");
        assert_eq!(read.skipped_lines, 2, "invalid lines are counted");
        let _ = fs::remove_dir_all(dir.path());
    }

    #[test]
    fn level_filter_and_search_are_bounded_and_newest_first() {
        let dir = temp_dir("filter");
        let log = AppLog::with_directory(dir.path().to_path_buf());
        log.info(Area::App, "opened report.pdf");
        log.error(Area::App, "could not save report.pdf");
        log.error(Area::Save, "could not save report.pdf");
        log.flush();
        let reader = AppLogReader::new(dir.path());
        let errors = reader.read(&ReadOptions {
            level: Some(Level::Error),
            limit: 10,
            ..ReadOptions::default()
        });
        assert_eq!(errors.records.len(), 2);
        assert_eq!(errors.records[0].area, Area::Save);
        let one = reader.read(&ReadOptions {
            level: Some(Level::Error),
            limit: 1,
            ..ReadOptions::default()
        });
        assert_eq!(one.records.len(), 1);
        assert!(one.truncated, "a bounded read reports more data");
        let search = reader.read(&ReadOptions {
            search: Some("SAVE".to_owned()),
            limit: 10,
            ..ReadOptions::default()
        });
        assert_eq!(search.records.len(), 2);
        let _ = fs::remove_dir_all(dir.path());
    }

    #[test]
    fn absolute_paths_become_file_names() {
        for (input, expected) in [
            (
                "Open C:\\Users\\reader\\Documents\\report.pdf failed",
                "Open report.pdf failed",
            ),
            (
                "Open C:/Users/reader/Documents/report.pdf failed",
                "Open report.pdf failed",
            ),
            (
                "Open \\\\server\\share\\report.pdf failed",
                "Open report.pdf failed",
            ),
            (
                "Open /home/reader/report.pdf failed",
                "Open report.pdf failed",
            ),
            (
                "Quoted \"C:\\Users\\reader\\my file.pdf\" failed",
                "Quoted \"my file.pdf\" failed",
            ),
            (
                "Open C:\\Users\\Bob\\My Documents\\secret.pdf failed",
                "Open secret.pdf failed",
            ),
            (
                "Open \"C:\\Users\\Bob\\My Documents\\secret.pdf\" failed",
                "Open \"secret.pdf\" failed",
            ),
            (
                "Open \\\\server\\share\\My Documents\\secret.pdf failed",
                "Open secret.pdf failed",
            ),
            (
                "Open \\\\?\\C:\\Users\\Bob\\My Documents\\secret.pdf failed",
                "Open secret.pdf failed",
            ),
            (
                "Open C:\\Users\\Bob\\My Documents\\secret (1).pdf failed",
                "Open secret (1).pdf failed",
            ),
            (
                "Open C:\\Users\\Bob\\My Documents\\archive.tar.gz failed",
                "Open archive.tar.gz failed",
            ),
            (
                "Open C:\\Users\\Bob\\My Docs (v2.1)\\secret.pdf failed",
                "Open secret.pdf failed",
            ),
            (
                "Open C:\\Users\\Bob\\My Docs (v2.10)\\secret.docx failed",
                "Open secret.docx failed",
            ),
            (
                "Could not load C:\\Users\\John Smith\\AppData\\Local\\PDFXI\\pdfium.dll: \
                 LoadLibraryExW failed",
                "Could not load pdfium.dll: LoadLibraryExW failed",
            ),
            (
                "Could not load C:\\Program Files\\PDFXI\\pdfium.dll failed",
                "Could not load pdfium.dll failed",
            ),
            (
                "Could not load \\\\server\\share\\My Docs\\a.dll failed",
                "Could not load a.dll failed",
            ),
            (
                "Could not load \\\\?\\C:\\Program Files\\PDFXI\\pdfium.dll failed",
                "Could not load pdfium.dll failed",
            ),
            ("Open C:\\Users\\Bob Smith\\Documents", "Open <path>"),
            (
                "Open C:\\Users\\Bob Smith\\Documents: the folder is locked",
                "Open <path>: the folder is locked",
            ),
            ("Save/export is not a path", "Save/export is not a path"),
            ("Use /tmp", "Use <path>"),
        ] {
            assert_eq!(strip_absolute_paths(input), expected, "input {input:?}");
        }
        assert_eq!(
            sanitize_message("C:\\Users\\reader\\secret.txt"),
            "secret.txt"
        );
    }

    #[test]
    fn a_full_library_load_failure_never_keeps_a_name_or_folder() {
        let raw = "could not load the PDFium library (tried: \
C:\\Users\\John Smith\\AppData\\Local\\PDFXI\\pdfium.dll: LoadLibraryExW failed: The \
specified module could not be found. (os error 126); C:\\Program Files\\PDFXI\\pdfium.dll: \
The specified procedure could not be found. (os error 127); \\\\server\\share\\My Docs\\a.dll: \
%1 is not a valid Win32 application. (os error 193))";
        let sanitized = sanitize_message(raw);
        for forbidden in ["John Smith", "Program Files", "server\\share", "My Docs"] {
            assert!(
                !sanitized.contains(forbidden),
                "{forbidden:?} leaked: {sanitized}"
            );
        }
        assert!(sanitized.contains("pdfium.dll"));
        assert!(sanitized.contains("a.dll"));
        assert!(sanitized.contains("os error 126"));
        assert!(sanitized.contains("os error 127"));
        assert!(sanitized.contains("os error 193"));
    }

    #[test]
    fn a_version_or_space_in_a_folder_tail_never_survives() {
        for (input, expected) in [
            (
                "Open C:\\Users\\John Smith\\My Docs v1.2 notes\\file",
                "Open <path>",
            ),
            ("Open C:\\Users\\Bob\\a b.c notes\\file", "Open <path>"),
            (
                "Open C:\\Users\\John Smith\\My Docs v1.2 notes\\file: the folder is locked",
                "Open <path>: the folder is locked",
            ),
        ] {
            assert_eq!(strip_absolute_paths(input), expected, "input {input:?}");
        }
    }

    #[test]
    fn a_hostile_message_is_scanned_in_linear_time() {
        use std::time::Instant;

        let cases = [
            ("drive-close", "C:\\a) ".repeat(166_667)),
            ("drive-stem", "C:\\".repeat(400_000)),
            ("os-error", "(os error ".repeat(100_000)),
            ("percent", "%".repeat(1_000_000)),
            ("verbatim", "\\\\?\\".repeat(300_000)),
            (
                "folder-tail",
                "C:\\Users\\John Smith\\My Docs v1.2 notes\\file ".repeat(25_000),
            ),
        ];
        for (name, raw) in &cases {
            assert!(raw.len() >= 1_000_000, "{name} is only {} bytes", raw.len());
            let start = Instant::now();
            let sanitized = sanitize_message(raw);
            let elapsed = start.elapsed();
            println!(
                "{name}: {} bytes, {elapsed:?}, output {} chars",
                raw.len(),
                sanitized.chars().count()
            );
            assert!(
                elapsed < Duration::from_millis(200),
                "{name} took {elapsed:?}"
            );
            assert!(!sanitized.contains("John Smith"), "{name}: {sanitized}");
            assert!(sanitized.chars().count() <= MAX_MESSAGE_CHARS);
        }
    }

    #[test]
    fn control_characters_are_escaped_and_long_messages_are_cut() {
        let escaped = sanitize_message("line one\nline two\r\tend\u{7}");
        assert!(!escaped.contains('\n'));
        assert!(!escaped.contains('\r'));
        assert!(!escaped.contains('\t'));
        assert!(!escaped.contains('\u{7}'));
        assert!(escaped.contains("\\n"));
        assert!(escaped.contains("\\u0007"));

        let bidi = sanitize_message("safe \u{202e}evil\u{202c} \u{2066}x\u{2069} \u{200f}");
        for raw in ['\u{202e}', '\u{202c}', '\u{2066}', '\u{2069}', '\u{200f}'] {
            assert!(
                !bidi.contains(raw),
                "bidi control {raw:?} must be escaped: {bidi}"
            );
        }
        assert!(bidi.contains("\\u202e"));
        assert!(bidi.contains("\\u2069"));

        let long = "x".repeat(MAX_MESSAGE_CHARS + 50);
        let cut = sanitize_message(&long);
        assert_eq!(cut.chars().count(), MAX_MESSAGE_CHARS);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn a_file_name_rejects_paths_and_separators() {
        assert!(FileName::new("report.pdf").is_some());
        assert!(FileName::new("").is_none());
        assert!(FileName::new(".").is_none());
        assert!(FileName::new("..").is_none());
        assert!(FileName::new("C:\\report.pdf").is_none());
        assert!(FileName::new("/home/report.pdf").is_none());
        assert!(FileName::new("a/b").is_none());
        assert!(FileName::new("bad\nname").is_none());
        // Only Windows splits a path at a backslash; elsewhere it is a character
        // of the name.
        #[cfg(windows)]
        assert_eq!(
            FileName::from_path(Path::new("C:\\Users\\reader\\report.pdf"))
                .expect("a file name")
                .as_str(),
            "report.pdf"
        );
        assert_eq!(
            FileName::from_path(Path::new("/home/reader/report.pdf"))
                .expect("a file name")
                .as_str(),
            "report.pdf"
        );
    }

    #[test]
    fn a_file_name_rejects_non_ascii_and_invisible_characters() {
        // BUG-107: FileName used to admit tag, soft hyphen, word joiner,
        // private-use and unassigned characters because sanitize_message only
        // escapes controls and bidi overrides. It now reuses the plain-ASCII
        // file-name rule, so only bytes 0x20..=0x7E are accepted.
        for name in [
            "a\u{e0041}.pdf", // tag character
            "a\u{00ad}.pdf",  // soft hyphen
            "a\u{2060}.pdf",  // word joiner
            "a\u{e000}.pdf",  // private use
            "a\u{0378}.pdf",  // unassigned
            "a\u{200b}.pdf",  // zero-width space
            "a\u{feff}.pdf",  // byte-order mark
            "Zoë.pdf",        // a non-ASCII letter is also rejected
        ] {
            assert!(
                FileName::new(name).is_none(),
                "{name:?} must be rejected by the plain-ASCII rule"
            );
        }
        assert!(FileName::new("report.pdf").is_some());
        assert!(
            FileName::new("my report.pdf").is_some(),
            "a space is printable ASCII and stays accepted"
        );
    }

    #[test]
    fn clear_removes_both_files() {
        let dir = temp_dir("clear");
        let log = AppLog::with_options(dir.path().to_path_buf(), 260);
        for index in 0..8 {
            write(&log, &format!("Record number {index}"));
        }
        log.flush();
        assert!(dir.join(LOG_FILE_NAME).exists());
        assert!(log.clear_and_wait(), "clear is acknowledged");
        assert_eq!(
            AppLogReader::new(dir.path())
                .read(&ReadOptions::with_limit(10))
                .records
                .len(),
            0
        );
        assert!(
            dir.join(LOG_FILE_NAME).exists(),
            "an empty file is left behind"
        );
        assert!(!dir.join(ROTATED_FILE_NAME).exists());
        let _ = fs::remove_dir_all(dir.path());
    }

    #[test]
    fn a_disabled_log_writes_nothing() {
        let log = AppLog::default();
        assert!(!log.is_enabled());
        log.error(Area::App, "not recorded");
        assert_eq!(log.failed_writes(), 0);
        assert_eq!(log.dropped_writes(), 0);
    }

    #[test]
    fn nonblocking_flush_and_clear_do_not_wait_on_a_full_channel() {
        let dir = temp_dir("stalled-flush");
        let log = AppLog::stalled_for_test(dir.path().to_path_buf());
        let started = std::time::Instant::now();
        log.request_flush();
        assert_eq!(
            log.request_clear(),
            ClearOutcome::Busy,
            "a full channel reports busy, not a wait"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_millis(200),
            "non-blocking calls waited: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn refresh_racing_rotation_returns_valid_records() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

        let dir = temp_dir("rotation-race");
        let writer_dir = dir.path().to_path_buf();
        let done = Arc::new(AtomicBool::new(false));
        let writer_done = Arc::clone(&done);
        let writer = std::thread::spawn(move || {
            let log = AppLog::with_options(writer_dir, 400);
            for index in 0..200 {
                log.info(Area::App, &format!("Record number {index}"));
            }
            log.flush();
            writer_done.store(true, AtomicOrdering::Relaxed);
        });
        let reader = AppLogReader::new(dir.path());
        let mut reads = 0usize;
        while !done.load(AtomicOrdering::Relaxed) {
            let read = reader.read(&ReadOptions::with_limit(50));
            assert!(
                read.records
                    .iter()
                    .all(|record| { record.level == Level::Info && record.area == Area::App }),
                "a torn read produced an invalid record"
            );
            reads += 1;
        }
        writer.join().expect("writer thread");
        assert!(reads > 0, "the reader ran while the writer rotated");
        let final_read = reader.read(&ReadOptions::with_limit(1000));
        assert!(!final_read.records.is_empty(), "final records survive");
    }

    #[test]
    fn a_rotation_between_the_two_opens_neither_duplicates_nor_loses_a_row() {
        let dir = temp_dir("rotation-injected");
        {
            let log = AppLog::with_directory(dir.path().to_path_buf());
            log.info(Area::App, "Before rotation one");
            log.info(Area::App, "Before rotation two");
            log.flush();
        }
        let hook_dir = dir.path().to_path_buf();
        let reader = AppLogReader::new(dir.path()).with_between_reads(move |index| {
            if index != 0 {
                return;
            }
            let current = hook_dir.join(LOG_FILE_NAME);
            let rotated = hook_dir.join(ROTATED_FILE_NAME);
            let _ = fs::remove_file(&rotated);
            fs::rename(&current, &rotated).expect("rotate between the two opens");
            let later = AppLogRecord {
                time: "9999-12-31T23:59:59.999Z".to_owned(),
                level: Level::Info,
                area: Area::App,
                message: "After rotation".to_owned(),
                version: "test".to_owned(),
                pid: 1,
                session: "injected".to_owned(),
                seq: 1,
            };
            fs::write(&current, format!("{}\n", later.to_json())).expect("new current file");
        });
        let read = reader.read(&ReadOptions::with_limit(10));
        assert_eq!(read.records.len(), 3, "no row is duplicated or lost");
        assert_eq!(
            read.records[0].message, "After rotation",
            "the joined row is newest first"
        );
        let mut messages: Vec<_> = read.records.iter().map(|r| r.message.as_str()).collect();
        messages.sort_unstable();
        assert_eq!(
            messages,
            [
                "After rotation",
                "Before rotation one",
                "Before rotation two"
            ]
        );
        let _ = fs::remove_dir_all(dir.path());
    }

    #[cfg(windows)]
    #[test]
    fn a_reader_with_delete_sharing_does_not_block_rotation_or_clear() {
        let dir = temp_dir("share-delete");
        let log = AppLog::with_options(dir.path().to_path_buf(), 300);
        log.info(Area::App, "First record");
        log.flush();
        let shared = open_for_read(&dir.join(LOG_FILE_NAME)).expect("shared reader");
        for index in 0..8 {
            log.info(Area::App, &format!("Record number {index}"));
        }
        log.flush();
        assert!(
            log.clear_and_wait(),
            "clear succeeds while a shared reader holds an old handle"
        );
        drop(shared);
    }

    /// BUG-106/BUG-116: a per-call directory must never be a stale folder left
    /// by a process whose PID was reused. The old name was only
    /// `<pid>-<tag>-<n>`, so a new run with the same PID started on top of the
    /// old records.
    #[test]
    fn temp_dir_does_not_reuse_a_stale_pid_folder() {
        struct RemoveOnDrop(PathBuf);

        impl Drop for RemoveOnDrop {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/app-log");
        fs::create_dir_all(&root).expect("create the app-log temp root");
        let legacy = root.join(format!("{}-stale-0", std::process::id()));
        let _ = fs::remove_dir_all(&legacy);
        fs::create_dir_all(&legacy).expect("create the stale legacy folder");
        fs::write(
            legacy.join(LOG_FILE_NAME),
            "{\"time\":\"2000-01-01T00:00:00.000Z\",\"level\":\"info\",\
             \"area\":\"app\",\"message\":\"stale\",\"version\":\"0\",\
             \"pid\":1,\"session\":\"old\"}\n",
        )
        .expect("write a stale record");
        let _legacy_cleanup = RemoveOnDrop(legacy);

        let dir = temp_dir("stale");
        // The old helper produced `<pid>-stale-<counter>`, so it adopted the
        // stale folder only when the shared counter happened to be 0 (run
        // alone). Assert the name shape instead of that coincidence: the fresh
        // name must add the wall clock, a counter and a per-process component,
        // which keeps this red under the old scheme at any counter value.
        let name = dir
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .expect("the temporary directory has a UTF-8 name");
        let prefix = format!("{}-stale-", std::process::id());
        assert!(
            name.starts_with(&prefix),
            "the temporary directory must keep its tag: {name}"
        );
        let suffix = &name[prefix.len()..];
        assert!(
            suffix.split('-').count() >= 3,
            "a fresh name must add nanos, a counter and a per-process component, got {name}"
        );
        let entries = fs::read_dir(dir.path())
            .expect("read the per-call dir")
            .count();
        assert_eq!(
            entries, 0,
            "a fresh per-call directory must not contain a previous run's records"
        );
    }

    /// BUG-106: records written in the same millisecond keep their write order
    /// through a monotonic sequence, not through the wall clock.
    ///
    /// The old reader sorted only by the millisecond timestamp, so equal times
    /// came back in file-reverse order (`second`, `third`, `first`).
    #[test]
    fn equal_timestamps_are_ordered_by_the_monotonic_sequence() {
        let dir = temp_dir("sequence");
        let stamp = "2026-12-05T12:00:00.000Z";
        let line = |seq: u64, message: &str| {
            format!(
                "{{\"time\":\"{stamp}\",\"level\":\"info\",\"area\":\"app\",\
                 \"message\":\"{message}\",\"version\":\"test\",\"pid\":1,\
                 \"session\":\"s\",\"seq\":{seq}}}"
            )
        };
        fs::write(
            dir.join(LOG_FILE_NAME),
            format!(
                "{}\n{}\n{}\n",
                line(1, "first"),
                line(3, "third"),
                line(2, "second")
            ),
        )
        .expect("write equal-time records");

        let read = AppLogReader::new(dir.path()).read(&ReadOptions::with_limit(10));
        let messages: Vec<_> = read.records.iter().map(|r| r.message.as_str()).collect();
        assert_eq!(
            messages,
            ["third", "second", "first"],
            "equal timestamps must follow the monotonic write sequence"
        );
    }

    #[test]
    fn time_format_matches_rfc3339() {
        assert_eq!(format_rfc3339(0, 0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            format_rfc3339(1_700_000_000, 123),
            "2023-11-14T22:13:20.123Z"
        );
    }
}

#[cfg(all(test, feature = "ui"))]
mod shots;
