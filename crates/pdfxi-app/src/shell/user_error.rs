//! Typed user-facing errors: one plain sentence plus structured details.
//!
//! Every error the shell shows in the banner goes through [`UserError`], so the
//! person reads one sentence with no free-form raw error text. The technical
//! text behind **Details** is built only from allow-listed parts:
//!
//! 1. one fixed technical sentence for the [`ErrorKind`];
//! 2. operating-system/library codes found by a linear scan, each with a fixed
//!    explanation;
//! 3. file names taken from path-like tokens, keeping only a final component
//!    with a 1–5 character alphanumeric extension and at most 128 characters.
//!
//! Everything else in the raw error is discarded. A URL is dropped whole, so a
//! user name, password, query or fragment inside it can never be shown. A file
//! name is untrusted too: **only plain ASCII file names are ever shown; any
//! other name is dropped**. Concretely, every character must be printable ASCII
//! (`0x20..=0x7E`), the name must not contain a space, parenthesis, bracket,
//! brace, comma, semicolon, quote or angle bracket (encoded or not), and it must
//! not match the current account name by [`file_name_is_safe`]. A percent escape
//! for a non-ASCII byte (for example `%E2%80%AE`) drops the name instead of
//! showing the escape as text. A surviving file name is shown as-is and can
//! itself contain a secret or account number chosen by whoever made the file
//! (`password=…txt`, `acct-….pdf`); this surface never claims otherwise.
//!
//! The current account name is matched by Unicode lowercase plus a broad ASCII
//! skeleton, not by a Latin-only accent table; a name shorter than two
//! characters is ignored, and common-word names over-drop (`pdf` hides every
//! `*.pdf` name). The skeleton includes a small Greek and Cyrillic
//! transliteration, so `Αλέξανδρος` matches `Alexandros.pdf` and `Алексей`
//! matches `Aleksei.pdf`; a whole-name English variant adds `Dmitry.pdf` for
//! `Дмитрий`. Alternate romanizations (`Alexei`, `Dmitriy`) and other scripts,
//! including Arabic, are documented residuals. Over-dropping is accepted.
//!
//! Privacy follows ADR 0017. The raw input is truncated to
//! [`MAX_RAW_BYTES`] before any scan, and every scan is linear, so a hostile
//! error string cannot freeze the UI.

use std::cmp::Reverse;
use std::path::Path;

use crate::app_log::{self, Area, FailureEvent};

/// Largest raw error string examined. Longer input is truncated on a character
/// boundary before any scan.
pub const MAX_RAW_BYTES: usize = 4096;

/// Largest single token examined while looking for a file name.
const MAX_TOKEN_CHARS: usize = 256;

/// Largest file-name component kept.
const MAX_FILE_COMPONENT_CHARS: usize = 128;

/// Most codes and file names shown.
const MAX_CODES: usize = 8;
/// Most file names shown.
const MAX_FILES: usize = 8;

/// Maximum characters in the structured details (whole parts only).
const MAX_DETAILS_CHARS: usize = app_log::MAX_MESSAGE_CHARS;

/// The plain sentence shown for a missing PDF display library.
pub const PDFIUM_MISSING_SUMMARY: &str = "PDFXI cannot show PDF pages because its PDF display file (pdfium.dll) is missing. Reinstall PDFXI or copy the file next to the program.";

/// What kind of failure a banner describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ErrorKind {
    /// The native PDFium display library is missing or cannot be loaded.
    PdfiumMissing,
    /// A document could not be opened, read, or is not a PDF.
    OpenFailed,
    /// A document could not be saved.
    SaveFailed,
    /// A document could not be printed.
    PrintFailed,
    /// Pages or form data could not be exported.
    ExportFailed,
    /// The supplied open password was wrong.
    PasswordWrong,
    /// The document is encrypted and an open password is required.
    PasswordRequired,
    /// The document exceeds the supported size.
    FileTooLarge,
    /// PDFium loaded but could not read or display part of the document.
    PdfEngineFailed,
    /// A failure with no more specific kind.
    Unknown,
}

impl ErrorKind {
    /// Stable lowercase name used in the copy text and tests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PdfiumMissing => "pdfium-missing",
            Self::OpenFailed => "open-failed",
            Self::SaveFailed => "save-failed",
            Self::PrintFailed => "print-failed",
            Self::ExportFailed => "export-failed",
            Self::PasswordWrong => "password-wrong",
            Self::PasswordRequired => "password-required",
            Self::FileTooLarge => "file-too-large",
            Self::PdfEngineFailed => "pdf-engine-failed",
            Self::Unknown => "unknown",
        }
    }

    /// The app-log area this kind belongs to.
    #[must_use]
    pub const fn area(self) -> Area {
        match self {
            Self::PdfiumMissing
            | Self::OpenFailed
            | Self::PasswordRequired
            | Self::FileTooLarge => Area::Open,
            Self::SaveFailed => Area::Save,
            Self::PrintFailed => Area::Print,
            Self::ExportFailed => Area::Export,
            Self::PasswordWrong => Area::Open,
            Self::PdfEngineFailed => Area::Open,
            Self::Unknown => Area::Ui,
        }
    }

    /// The fixed app-log failure event for this kind.
    ///
    /// The banner watcher records this instead of one blanket `OpenFailed`, so
    /// a save or print failure keeps its own area and event identity.
    #[must_use]
    pub const fn failure_event(self) -> FailureEvent {
        match self {
            Self::PdfiumMissing
            | Self::OpenFailed
            | Self::PasswordRequired
            | Self::PasswordWrong
            | Self::FileTooLarge
            | Self::PdfEngineFailed => FailureEvent::OpenFailed,
            Self::SaveFailed => FailureEvent::SaveFailed,
            Self::PrintFailed => FailureEvent::PrintFailed,
            Self::ExportFailed => FailureEvent::ExportFailed,
            Self::Unknown => FailureEvent::AppFailed,
        }
    }

    /// The fixed technical sentence shown first in the details.
    #[must_use]
    pub const fn technical_line(self) -> &'static str {
        match self {
            Self::PdfiumMissing => "PDF engine: library not found",
            Self::OpenFailed => "Open: document could not be opened",
            Self::SaveFailed => "Save: document could not be saved",
            Self::PrintFailed => "Print: document could not be printed",
            Self::ExportFailed => "Export: document could not be exported",
            Self::PasswordWrong => "Password: the supplied password was rejected",
            Self::PasswordRequired => "Password: an open password is required",
            Self::FileTooLarge => "Size: document is over the 2 GB limit",
            Self::PdfEngineFailed => "PDF engine: document could not be read",
            Self::Unknown => "Unknown error",
        }
    }
}

/// One error as the person reads it and as support needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserError {
    summary: String,
    details: String,
    kind: ErrorKind,
    area: Area,
}

impl UserError {
    /// Map a raw error string to a plain summary and structured details.
    ///
    /// `kind_hint` is what the caller knows about the failure. A recognisable
    /// PDFium load failure always becomes [`ErrorKind::PdfiumMissing`], because
    /// that failure has one actionable fix regardless of which command hit it.
    #[must_use]
    pub fn from_raw(kind_hint: ErrorKind, raw: &str) -> Self {
        Self::from_raw_with_names(kind_hint, raw, &current_user_names())
    }

    /// Build with an explicit list of names to redact.
    ///
    /// Production callers use [`Self::from_raw`], which reads the current
    /// `USERNAME`/`USER` and the home-directory name. Tests pass their own
    /// names so a developer's account never decides the result.
    fn from_raw_with_names(kind_hint: ErrorKind, raw: &str, names: &[String]) -> Self {
        let raw = truncate_bytes(raw, MAX_RAW_BYTES);
        let kind = detected_kind(kind_hint, raw);
        let lower = raw.to_ascii_lowercase();
        Self {
            summary: summary_for(kind, &lower),
            details: structured_details(kind, raw, names),
            kind,
            area: kind.area(),
        }
    }

    /// The one plain sentence shown in the banner.
    #[must_use]
    pub fn summary(&self) -> &str {
        &self.summary
    }

    /// Structured technical text shown behind **Details**.
    #[must_use]
    pub fn details(&self) -> &str {
        &self.details
    }

    /// What kind of failure this is.
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The app-log area this failure belongs to.
    #[must_use]
    pub const fn area(&self) -> Area {
        self.area
    }

    /// The text **Copy** puts on the clipboard.
    ///
    /// It is the same safe text as the banner: app version, area, kind, summary
    /// and structured details. No path, user name, URL or document text is
    /// added.
    #[must_use]
    pub fn copy_text(&self) -> String {
        format!(
            "PDFXI {}\nArea: {}\nKind: {}\nProblem: {}\nTechnical details:\n{}\n",
            env!("CARGO_PKG_VERSION"),
            self.area.as_str(),
            self.kind.as_str(),
            self.summary,
            self.details
        )
    }
}

/// Truncate to `limit` bytes on a character boundary.
fn truncate_bytes(value: &str, limit: usize) -> &str {
    if value.len() <= limit {
        return value;
    }
    let mut end = limit;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

/// Build the allow-listed details: fixed line, codes, file names.
fn structured_details(kind: ErrorKind, raw: &str, names: &[String]) -> String {
    // Split first, decode second. Decoding the whole message would turn
    // `%20` into a space and split one URL into two tokens, letting the tail
    // (`Smith/a.pdf`) look like a path.
    let codes = extract_codes(raw);
    let files = extract_file_names(raw, names);
    let mut lines = vec![kind.technical_line().to_owned()];
    if !codes.is_empty() {
        lines.push(format!("Codes: {}", codes.join(", ")));
    }
    if !files.is_empty() {
        lines.push(format!("Files: {}", files.join(", ")));
    }
    // Final guard: no part that reaches Details or Copy can carry a raw control
    // or bidi/format character, even if a future part forgets to check. The
    // newlines between lines are separators, not content, so each line is
    // escaped before the join.
    let escaped: Vec<String> = lines
        .iter()
        .map(|line| app_log::escape_controls(line))
        .collect();
    cap_parts(&escaped)
}

/// Join whole lines up to the details cap; never cut inside a line or token.
fn cap_parts(lines: &[String]) -> String {
    let mut out = String::new();
    for line in lines {
        let length = line.chars().count();
        if out.is_empty() {
            if length <= MAX_DETAILS_CHARS {
                out.push_str(line);
            }
        } else if out.chars().count() + 1 + length <= MAX_DETAILS_CHARS {
            out.push('\n');
            out.push_str(line);
        }
    }
    if out.is_empty() {
        "Unknown error".to_owned()
    } else {
        out
    }
}

/// Decode `%HH` escapes for ASCII bytes, one pass, no recursion.
///
/// This is a defence so `John%20Smith` cannot hide a name inside a token. A
/// multi-byte UTF-8 escape is left as written; the file-name allow-list then
/// decides whether anything of it survives.
fn percent_decode(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '%'
            && let (Some(high), Some(low)) = (chars.get(index + 1), chars.get(index + 2))
            && let (Some(high), Some(low)) = (high.to_digit(16), low.to_digit(16))
        {
            let value = (high * 16 + low) as u8;
            if value < 0x80 {
                out.push(char::from(value));
                index += 3;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// Whether a decoded token still contains a percent escape for a non-ASCII byte.
///
/// [`percent_decode`] only decodes ASCII bytes, so a multibyte sequence such as
/// a UTF-8 bidi override (`%E2%80%AE`) stays as printable-looking text. A file
/// name must never show that: a reader could decode it later, and it would hide
/// a format character behind an escape. A `%HH` whose value is `0x80` or above
/// therefore drops the whole name (BUG-107).
fn has_non_ascii_percent_escape(token: &str) -> bool {
    let chars: Vec<char> = token.chars().collect();
    let mut index = 0;
    while index + 2 < chars.len() {
        if chars[index] == '%'
            && let (Some(high), Some(low)) =
                (chars[index + 1].to_digit(16), chars[index + 2].to_digit(16))
            && ((high * 16 + low) as u8) >= 0x80
        {
            return true;
        }
        index += 1;
    }
    false
}

/// Extract operating-system/library codes by a single linear pass.
fn extract_codes(text: &str) -> Vec<String> {
    let mut codes: Vec<String> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '('
            && text_at(&chars, index + 1, "os error ")
            && let Some((code, end)) = os_error_code_at(&chars, index + 1 + "os error ".len())
        {
            push_code(&mut codes, &code, os_error_explanation(&code));
            index = end;
            continue;
        }
        if (chars[index] == '0') && chars.get(index + 1).is_some_and(|c| *c == 'x' || *c == 'X') {
            let start = index + 2;
            let mut end = start;
            while end < chars.len() && chars[end].is_ascii_hexdigit() {
                end += 1;
            }
            if end - start == 8 {
                let code: String = chars[index..end].iter().collect();
                push_code(&mut codes, &code, hresult_explanation(&code));
                index = end;
                continue;
            }
        }
        if text_at(&chars, index, "code ")
            && (index == 0 || !is_word_char(chars[index - 1]))
            && let Some((code, end)) = code_digits_at(&chars, index + 5)
        {
            push_code(&mut codes, &code, os_error_explanation(&code));
            index = end;
            continue;
        }
        index += 1;
    }
    codes
}

/// Insert one unique code with its explanation.
fn push_code(codes: &mut Vec<String>, code: &str, explanation: Option<&'static str>) {
    if codes.len() >= MAX_CODES {
        return;
    }
    if codes
        .iter()
        .any(|existing| existing.starts_with(&format!("{code} ")))
    {
        return;
    }
    match explanation {
        Some(explanation) => codes.push(format!("{code} ({explanation})")),
        None => codes.push(format!("{code} (the operating system reported this code)")),
    }
}

/// Whether `needle` starts at `start`.
fn text_at(chars: &[char], start: usize, needle: &str) -> bool {
    for (index, wanted) in (start..).zip(needle.chars()) {
        if chars.get(index) != Some(&wanted) {
            return false;
        }
    }
    true
}

/// Parse exactly `(os error N)`: 1–5 ASCII digits immediately followed by `)`.
///
/// A longer run (`99999999999`), a sign, a hex form, internal spaces or a
/// missing closing parenthesis is rejected rather than silently truncated into
/// a different code.
fn os_error_code_at(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut end = start;
    while end < chars.len() && chars[end].is_ascii_digit() {
        end += 1;
    }
    let length = end - start;
    if !(1..=5).contains(&length) || chars.get(end) != Some(&')') {
        return None;
    }
    Some((chars[start..end].iter().collect(), end + 1))
}

/// Whether `character` continues an identifier word.
fn is_word_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// Parse a standalone `code N`: 1–5 digits, not followed by another word char.
///
/// The caller checks the word boundary before `code`; this rejects
/// `code 123456` (six digits) and `code 12345x` (a word continues), while
/// `code 5`, `code 126.` and `code 5)` are accepted. A dot that starts a file
/// extension (`code 5.pdf`) is not a delimiter: the digits are part of a file
/// name or version, so no code is reported (BUG-107).
fn code_digits_at(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut end = start;
    while end < chars.len() && chars[end].is_ascii_digit() {
        end += 1;
    }
    let length = end - start;
    if !(1..=5).contains(&length) {
        return None;
    }
    if let Some(next) = chars.get(end) {
        if is_word_char(*next) {
            return None;
        }
        if *next == '.'
            && chars
                .get(end + 1)
                .is_some_and(|after| after.is_ascii_alphanumeric())
        {
            return None;
        }
    }
    Some((chars[start..end].iter().collect(), end))
}

/// The plain meaning of a Windows loader or file error code.
fn os_error_explanation(code: &str) -> Option<&'static str> {
    Some(match code {
        "2" => "the file could not be found",
        "3" => "the system could not find the path",
        "5" => "access was denied",
        "32" => "another program is using the file",
        "87" => "a file name is not valid",
        "126" => "a required file or one of its dependencies is missing",
        "127" => "a required function is missing from the file",
        "193" => "the file is not a valid Windows program",
        _ => return None,
    })
}

/// The plain meaning of a common HRESULT.
fn hresult_explanation(code: &str) -> Option<&'static str> {
    match code.to_ascii_uppercase().as_str() {
        "0X80070002" => Some("the file could not be found"),
        "0X80070005" => Some("access was denied"),
        "0X8007007E" => Some("the specified module could not be found"),
        "0X800700C1" => Some("the file is not a valid Windows program"),
        _ => None,
    }
}

/// Extract file names from path-like tokens in one linear tokenizer pass.
///
/// Tokens are split on whitespace and `() [] {} , ; " ' <>`. A URL is dropped
/// whole. A path-like token keeps only its last component, and only when that
/// component has a 1–5 character ASCII alphanumeric extension and is at most
/// [`MAX_FILE_COMPONENT_CHARS`] characters. **Only plain printable ASCII names
/// are ever shown**; any non-ASCII character drops the whole name. A decoded
/// `%20`/`%28` is also dropped because the component then contains a space or
/// parenthesis. A name that matches a current user name by [`file_name_is_safe`]
/// is dropped as well.
fn extract_file_names(text: &str, names: &[String]) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for token in text.split(|character: char| {
        character.is_whitespace()
            || matches!(
                character,
                '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '"' | '\'' | '<' | '>'
            )
    }) {
        if token.is_empty() {
            continue;
        }
        let decoded = percent_decode(token);
        let token = decoded.as_str();
        if has_non_ascii_percent_escape(token) {
            continue;
        }
        if token.chars().count() > MAX_TOKEN_CHARS {
            continue;
        }
        if token_is_url(token) || !looks_like_path(token) {
            continue;
        }
        let Some(component) = file_component(token) else {
            continue;
        };
        if !is_plain_ascii_file_name(component)
            || contains_omitted_shape(component)
            || !file_name_is_safe(component, names)
        {
            continue;
        }
        if files
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(component))
        {
            continue;
        }
        files.push(component.to_owned());
        if files.len() >= MAX_FILES {
            break;
        }
    }
    files
}

/// Whether a file name is plain printable ASCII.
///
/// This is the shared allow-list ([`app_log::is_plain_ascii_file_name`]) that
/// makes the rest safe by construction: only bytes `0x20..=0x7E` may appear.
/// Any non-ASCII character (accent, Arabic, Greek, tag character, soft hyphen,
/// format character, private use, unassigned) drops the whole name. Controls and
/// DEL are outside the printable range and drop it too. The final
/// `app_log::escape_controls` call remains a second guard.
fn is_plain_ascii_file_name(name: &str) -> bool {
    app_log::is_plain_ascii_file_name(name)
}

/// Whether a name contains a shape the tokenizer treats as a separator.
///
/// A path token is split before percent decoding, so a decoded `%20` or `%28`
/// could otherwise put a space or parenthesis inside a surviving component.
/// Such names are omitted, matching the unencoded rule.
fn contains_omitted_shape(name: &str) -> bool {
    name.chars().any(|character| {
        character.is_whitespace()
            || matches!(
                character,
                '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '"' | '\'' | '<' | '>'
            )
    })
}

/// Whether an ASCII file name is safe to show for the current user.
///
/// The name has already passed the plain-ASCII allow-list, so only the ASCII
/// user-name rules remain:
///
/// 1. its lowercase contains the lowercase user name, or any whitespace-separated
///    word of that name of at least 3 characters;
/// 2. its ASCII skeleton (a broad Latin-1/Extended-A/B mapping, lowercase, only
///    `a-z0-9`) contains the user name's ASCII skeleton of at least 3
///    characters;
/// 3. its ASCII skeleton contains a whole-name English variant of the user
///    name when that differs from the direct skeleton (`Дмитрий` also matches
///    `dmitry`).
///
/// A one-character account name is not considered. Over-redaction is accepted:
/// a user named `pdf` makes every `*.pdf` name disappear. Residual limits are
/// documented: `al1ce`, reversed names (`ecilA`), initials and 8.3 aliases can
/// still survive.
fn file_name_is_safe(name: &str, names: &[String]) -> bool {
    if names.is_empty() {
        return true;
    }
    let lower_file = name.to_ascii_lowercase();
    let file_skeleton = ascii_skeleton(name);
    for user in names {
        let user_chars: Vec<char> = user.chars().collect();
        if user_chars.len() < 2 {
            continue;
        }
        let lower_user = user.to_lowercase();
        if lower_file.contains(&lower_user) {
            return false;
        }
        for word in user.split_whitespace() {
            let lower_word = word.to_lowercase();
            if lower_word.chars().count() >= 3 && lower_file.contains(&lower_word) {
                return false;
            }
        }
        let user_skeleton = ascii_skeleton(user);
        let english_skeleton = english_whole_name(user);
        if (user_skeleton.len() >= 3 && file_skeleton.contains(&user_skeleton))
            || english_skeleton
                .is_some_and(|english| english.len() >= 3 && file_skeleton.contains(english))
        {
            return false;
        }
    }
    true
}

/// The common English spelling of a whole account name whose direct skeleton
/// differs from it.
///
/// `Дмитрий` maps letter by letter to `dmitrii`, but the usual English form is
/// `Dmitry`; matching both keeps the direct transliteration (`Dmitrii.pdf`) and
/// closes the common spelling (`Dmitry.pdf`) for the same account name. The
/// table is deliberately tiny and only widens the fail-safe drop. An absent
/// name falls back to the direct skeleton alone.
fn english_whole_name(name: &str) -> Option<&'static str> {
    match name.trim().to_lowercase().as_str() {
        "дмитрий" => Some("dmitry"),
        _ => None,
    }
}

/// A lowercase ASCII skeleton of a name, using a broad Latin mapping plus a
/// small Greek and Cyrillic transliteration.
///
/// The Latin table covers Latin-1 Supplement, Latin Extended-A/B, `ß`, `æ`,
/// `œ`, `ø`, `ł`, `đ` and the comma-below letters. Greek and Cyrillic letters
/// are transliterated to their common Latin form, so an account name such as
/// `Αλέξανδρος` matches a file named `Alexandros.pdf` and `Алексей` matches
/// `Aleksei.pdf` (BUG-107). A whole-name English variant adds the common
/// spelling where it differs (BUG-122), so `Дмитрий` also matches
/// `Dmitry.pdf`; that exception lives in [`file_name_is_safe`]. Other scripts,
/// including Arabic, are not transliterated and remain a documented residual
/// limit. Unmapped characters, including a combining accent, are removed. The
/// mapping is deliberately generous: over-dropping a file name is safe.
fn ascii_skeleton(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        let lower = character.to_lowercase().next().unwrap_or(character);
        match lower {
            'a'..='z' | '0'..='9' => out.push(lower),
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'þ' => out.push_str("th"),
            other => {
                if let Some(mapped) = latin_skeleton_char(other) {
                    out.push(mapped);
                } else if let Some(mapped) = greek_transliteration(other) {
                    out.push_str(mapped);
                } else if let Some(mapped) = cyrillic_transliteration(other) {
                    out.push_str(mapped);
                }
            }
        }
    }
    out
}

/// Map one Latin letter to an ASCII lowercase letter.
fn latin_skeleton_char(character: char) -> Option<char> {
    Some(match character {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ȁ' | 'ȃ' | 'ạ' | 'ả' | 'ấ'
        | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ȅ' | 'ȇ' | 'ẹ' | 'ẻ' | 'ẽ' | 'ế'
        | 'ề' | 'ể' | 'ễ' | 'ệ' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ȉ' | 'ȋ' | 'ị' | 'ỉ' => {
            'i'
        }
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ņ' | 'ň' | 'ŋ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ǒ' | 'ȍ' | 'ȏ' | 'ọ' | 'ỏ'
        | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ŧ' | 'ț' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ǔ' | 'ȕ' | 'ȗ' | 'ụ'
        | 'ủ' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => return None,
    })
}

/// Transliterate one lowercase Greek letter to its common Latin skeleton.
///
/// Accented vowels and the final sigma are included. A combining accent is not
/// a letter in this map: `ascii_skeleton` drops it as unmapped, so composed and
/// decomposed names produce the same skeleton.
fn greek_transliteration(character: char) -> Option<&'static str> {
    Some(match character {
        'α' | 'ά' => "a",
        'β' => "b",
        'γ' => "g",
        'δ' => "d",
        'ε' | 'έ' => "e",
        'ζ' => "z",
        'η' | 'ή' => "i",
        'θ' => "th",
        'ι' | 'ί' | 'ϊ' | 'ΐ' => "i",
        'κ' => "k",
        'λ' => "l",
        'μ' => "m",
        'ν' => "n",
        'ξ' => "x",
        'ο' | 'ό' => "o",
        'π' => "p",
        'ρ' => "r",
        'σ' | 'ς' => "s",
        'τ' => "t",
        'υ' | 'ύ' | 'ϋ' | 'ΰ' => "y",
        'φ' => "f",
        'χ' => "ch",
        'ψ' => "ps",
        'ω' | 'ώ' => "o",
        _ => return None,
    })
}

/// Transliterate one lowercase Cyrillic letter to its common Latin skeleton.
///
/// The soft and hard signs produce nothing, and the Ukrainian/Belarusian
/// letters are included. A combining accent is not a letter in this map:
/// `ascii_skeleton` drops it as unmapped, so composed and decomposed names
/// produce the same skeleton.
fn cyrillic_transliteration(character: char) -> Option<&'static str> {
    Some(match character {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' => "g",
        'д' => "d",
        'е' | 'ё' => "e",
        'ж' => "zh",
        'з' => "z",
        'и' | 'й' => "i",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ъ' | 'ь' => "",
        'ы' => "y",
        'э' => "e",
        'ю' => "yu",
        'я' => "ya",
        'і' => "i",
        'ї' => "yi",
        'є' => "ye",
        'ґ' => "g",
        'ў' => "u",
        _ => return None,
    })
}

/// Whether a token is a URL and must never be shown.
fn token_is_url(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.contains("://")
        || lower.starts_with("file:")
        || lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("ftp:")
}

/// Whether a token looks like a path.
fn looks_like_path(token: &str) -> bool {
    let mut chars = token.chars();
    let drive = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && token.chars().nth(1) == Some(':')
        && token.chars().nth(2).is_some_and(|c| c == '\\' || c == '/');
    let unc = token.starts_with("\\\\");
    let rooted = token.starts_with('/') || token.starts_with('~');
    let separator = token.contains('\\') || token.contains('/');
    drive || unc || rooted || separator
}

/// The last component of a path-like token when it looks like a file name.
fn file_component(token: &str) -> Option<&str> {
    let last = token.rsplit(['\\', '/']).find(|part| !part.is_empty())?;
    let last = last.trim_matches(|character: char| {
        matches!(
            character,
            '"' | '\'' | ':' | ',' | ';' | ')' | ']' | '}' | '!' | '?' | '.'
        )
    });
    if last.is_empty() || last.chars().count() > MAX_FILE_COMPONENT_CHARS {
        return None;
    }
    let (stem, extension) = last.rsplit_once('.')?;
    if stem.is_empty()
        || !(1..=5).contains(&extension.chars().count())
        || !extension
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(last)
}

/// The names of the current user to drop from file names, longest first.
///
/// `USERNAME`/`USER` cover the account name; the account may be only two
/// characters. The full profile-directory name and each of its words are added,
/// so a display name such as "Alice Smith" cannot leave "Smith" behind. Names
/// shorter than two characters are ignored: a one-character account name is not
/// matched (documented in ADR 0017). A name is matched by the fail-safe rules in
/// [`file_name_is_safe`], not by a Latin-only accent table.
fn current_user_names() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut push = |name: Option<String>| {
        let Some(name) = name else {
            return;
        };
        let name = name.trim();
        if name.chars().count() < 2 {
            return;
        }
        if !names
            .iter()
            .any(|existing| existing.to_lowercase() == name.to_lowercase())
        {
            names.push(name.to_owned());
        }
    };
    push(std::env::var("USERNAME").ok());
    push(std::env::var("USER").ok());
    for key in ["USERPROFILE", "HOME"] {
        if let Ok(value) = std::env::var(key)
            && let Some(name) = Path::new(&value)
                .file_name()
                .and_then(|name| name.to_str())
                .map(ToOwned::to_owned)
        {
            for word in name.split_whitespace() {
                push(Some(word.to_owned()));
            }
            push(Some(name));
        }
    }
    names.sort_by_key(|name| Reverse(name.chars().count()));
    names
}

/// Pick the typed kind, letting a recognisable PDFium load failure win.
fn detected_kind(hint: ErrorKind, raw: &str) -> ErrorKind {
    let lower = raw.to_ascii_lowercase();
    if is_pdfium_missing(&lower) {
        return ErrorKind::PdfiumMissing;
    }
    let open_scope = matches!(
        hint,
        ErrorKind::OpenFailed | ErrorKind::PdfEngineFailed | ErrorKind::Unknown
    );
    if open_scope && (lower.contains("too large") || lower.contains("maximum accepted size")) {
        return ErrorKind::FileTooLarge;
    }
    if matches!(
        hint,
        ErrorKind::OpenFailed
            | ErrorKind::Unknown
            | ErrorKind::PasswordWrong
            | ErrorKind::PasswordRequired
    ) && lower.contains("password")
    {
        if lower.contains("required") && !lower.contains("does not open") {
            return ErrorKind::PasswordRequired;
        }
        if lower.contains("not open") || lower.contains("did not work") || lower.contains("wrong") {
            return ErrorKind::PasswordWrong;
        }
    }
    if hint == ErrorKind::Unknown {
        if lower.contains("save") {
            return ErrorKind::SaveFailed;
        }
        if lower.contains("print") {
            return ErrorKind::PrintFailed;
        }
        if lower.contains("export") {
            return ErrorKind::ExportFailed;
        }
        if lower.contains("open") || lower.contains("pdf") {
            return ErrorKind::OpenFailed;
        }
    }
    hint
}

/// Whether the raw text is the PDFium library load failure.
fn is_pdfium_missing(lower: &str) -> bool {
    lower.contains("pdfium")
        && (lower.contains("could not load")
            || lower.contains("loadlibrary")
            || lower.contains("os error 126")
            || lower.contains("os error 127")
            || lower.contains("os error 193"))
}

/// The fixed summary for a kind, with a few raw-dependent refinements.
///
/// These are fixed sentences; they never pass through user-name redaction.
fn summary_for(kind: ErrorKind, lower: &str) -> String {
    match kind {
        ErrorKind::PdfiumMissing => PDFIUM_MISSING_SUMMARY.to_owned(),
        ErrorKind::FileTooLarge => {
            "This PDF is too large to open. PDFXI can open files up to 2 GB.".to_owned()
        }
        ErrorKind::PasswordWrong => "That password did not work. Try again.".to_owned(),
        ErrorKind::PasswordRequired => {
            "The document was not opened because it needs a password.".to_owned()
        }
        ErrorKind::OpenFailed => {
            if lower.contains("choose a pdf file") {
                "Choose a PDF file to open.".to_owned()
            } else if lower.contains("invalid characters") {
                "That file path is not valid.".to_owned()
            } else if lower.contains("is not a pdf") || lower.contains("not a valid pdf") {
                "That file is not a PDF document.".to_owned()
            } else if lower.contains("could not be found")
                || lower.contains("no such file")
                || lower.contains("os error 2")
                || lower.contains("os error 3")
            {
                "That file could not be found.".to_owned()
            } else if lower.contains("access is denied")
                || lower.contains("permission")
                || lower.contains("os error 5")
            {
                "That file could not be read. Check that it exists and that you have permission \
                 to open it."
                    .to_owned()
            } else {
                "The document could not be opened.".to_owned()
            }
        }
        ErrorKind::SaveFailed => {
            if lower.contains("encrypted") && lower.contains("not supported") {
                "This PDF is encrypted, and saving an encrypted PDF is not supported yet."
                    .to_owned()
            } else if lower.contains("changed on disk") {
                "The file changed on disk since it was opened. Save As to keep your changes."
                    .to_owned()
            } else {
                "The document could not be saved. Check that the folder is writable.".to_owned()
            }
        }
        ErrorKind::PrintFailed => {
            if lower.contains("permission") {
                "This document's permissions do not allow printing.".to_owned()
            } else {
                "The document could not be printed.".to_owned()
            }
        }
        ErrorKind::ExportFailed => "The document could not be exported.".to_owned(),
        ErrorKind::PdfEngineFailed => {
            if lower.contains("page") {
                "PDFXI could not read a page of this document.".to_owned()
            } else {
                "PDFXI could not display this document.".to_owned()
            }
        }
        ErrorKind::Unknown => "Something went wrong. The details may help.".to_owned(),
    }
}

/// A raw error wrapped only for the before/after evidence pictures.
///
/// The "before" frame must show the old banner with the raw PDFium text, which
/// no production path can produce any more. Test builds use this to make that
/// frame reproducible without keeping a second copy of the old mapping.
#[cfg(test)]
impl UserError {
    /// Put `raw` in both the summary and the details.
    pub(crate) fn raw_for_picture(raw: &str) -> Self {
        Self {
            summary: raw.to_owned(),
            details: raw.to_owned(),
            kind: ErrorKind::PdfiumMissing,
            area: Area::Open,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const PDFIUM_RAW: &str = "Could not open this PDF: render backend error: could not load the \
        PDFium library (tried: C:\\Users\\John Smith\\AppData\\Local\\PDFXI\\pdfium.dll: \
        LoadLibraryExW failed: The specified module could not be found. (os error 126); \
        C:\\Program Files\\PDFXI\\pdfium.dll: The specified procedure could not be found. \
        (os error 127); \\\\server\\share\\My Docs\\a.dll: %1 is not a valid Win32 application. \
        (os error 193))";

    fn names() -> Vec<String> {
        vec![
            "alice".to_owned(),
            "Alice Smith".to_owned(),
            "Alice".to_owned(),
            "Smith".to_owned(),
            "Zoë".to_owned(),
            "jo".to_owned(),
        ]
    }

    fn assert_private(text: &str, forbidden: &[&str]) {
        for part in forbidden {
            assert!(!text.contains(part), "{part:?} leaked in {text:?}");
        }
        assert!(!text.contains("C:\\"), "drive path leaked: {text}");
        assert!(!text.contains("AppData"), "profile path leaked: {text}");
        assert!(!text.contains("://"), "url leaked: {text}");
    }

    #[test]
    fn a_missing_pdfium_library_has_structured_details() {
        let error = UserError::from_raw_with_names(ErrorKind::OpenFailed, PDFIUM_RAW, &names());
        assert_eq!(error.kind(), ErrorKind::PdfiumMissing);
        assert_eq!(error.summary(), PDFIUM_MISSING_SUMMARY);
        assert_eq!(
            error.details(),
            "PDF engine: library not found\n\
             Codes: 126 (a required file or one of its dependencies is missing), \
             127 (a required function is missing from the file), \
             193 (the file is not a valid Windows program)\n\
             Files: pdfium.dll, a.dll"
        );
        assert_private(
            error.details(),
            &["John Smith", "Program Files", "server\\share"],
        );
    }

    #[test]
    fn every_probe_keeps_names_urls_and_free_text_out_of_details_and_copy() {
        let cases: &[(&str, &[&str])] = &[
            (
                "Access is denied for user alice; Alice Smith also failed",
                &["alice", "Alice", "Smith"],
            ),
            (
                "C:\\Users\\Alice Smith\\Smith.pdf could not be opened",
                &["Alice", "Smith"],
            ),
            ("C:\\Users\\Zoë\\Zoë.pdf failed", &["Zoë", "Zo"]),
            (
                "C:\\Users\\Zoe\u{0308}\\Zoe\u{0308}.pdf failed",
                &["Zoe", "Zo"],
            ),
            (
                "https://example.com/John%20Smith/a.pdf failed",
                &["John", "Smith", "example.com", "a.pdf"],
            ),
            (
                "https://example.com/a.pdf?owner=John%20Smith",
                &["John", "Smith", "owner"],
            ),
            (
                "https://John:secret@example.com/a.pdf",
                &["John", "secret", "example.com"],
            ),
            ("?owner=John%20Smith", &["John", "Smith", "owner"]),
            (
                "C:\\Users\\John Smith\\My Docs v1.2 notes\\file failed",
                &["John", "Smith", "Docs", "notes", "file"],
            ),
            (
                "C:\\Users\\Bob\\a b.c notes\\file failed",
                &["Bob", "notes", "file", "b.c"],
            ),
            (
                "C:\\Users\\Bob\\report.pdf could not be read",
                &["Bob", "could not be read"],
            ),
            ("JOHNSM~1 failed", &["JOHNSM"]),
            (
                "file:///C:/Users/John%20Smith/a.pdf failed",
                &["John", "Smith", "a.pdf"],
            ),
            ("C:\\Users\\Bob\\report.pdf could not be found", &["Bob"]),
        ];
        for (raw, forbidden) in cases {
            let error = UserError::from_raw_with_names(ErrorKind::Unknown, raw, &names());
            assert_private(error.summary(), forbidden);
            assert_private(error.details(), forbidden);
            assert_private(&error.copy_text(), forbidden);
            assert!(error.details().chars().count() <= MAX_DETAILS_CHARS);
        }
    }

    #[test]
    fn safe_file_names_survive_and_current_user_names_are_dropped() {
        for (raw, name) in [
            ("%USERPROFILE%\\Documents\\a.pdf failed", "a.pdf"),
            ("C:\\Users\\Bob\\report.pdf failed", "report.pdf"),
        ] {
            let error = UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &names());
            assert!(
                error.details().contains(name),
                "{name:?} missing from {:?}",
                error.details()
            );
        }
        for raw in [
            "C:\\Users\\Alice Smith\\Alice.pdf failed",
            "C:\\Users\\Zoë\\Zoë.pdf failed",
            "C:\\Users\\Zoe\u{0308}\\Zoe\u{0308}.pdf failed",
            "C:\\Users\\jo\\jo.pdf failed",
        ] {
            let error = UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &names());
            assert!(
                !error.details().contains("Files:"),
                "a matching name must drop the file name: {raw:?} -> {:?}",
                error.details()
            );
            for part in ["Alice", "Smith", "Zoë", "Zoe", "jo"] {
                assert!(!error.details().contains(part));
                assert!(!error.copy_text().contains(part));
            }
        }
    }

    #[test]
    fn a_decomposed_user_name_matches_a_composed_file_name_and_back() {
        let decomposed = vec!["Zoe\u{0308}".to_owned(), "Alice Smith".to_owned()];
        let composed = UserError::from_raw_with_names(
            ErrorKind::OpenFailed,
            "C:\\Users\\Zoë\\Zoë.pdf failed",
            &decomposed,
        );
        assert!(!composed.details().contains("Files:"));
        assert!(!composed.details().contains("Zoë"));

        let composed_names = vec!["Zoë".to_owned()];
        let decomposed_file = UserError::from_raw_with_names(
            ErrorKind::OpenFailed,
            "C:\\Users\\Zoe\u{0308}\\Zoe\u{0308}.pdf failed",
            &composed_names,
        );
        assert!(!decomposed_file.details().contains("Files:"));
        assert!(!decomposed_file.details().contains("Zoe"));
    }

    #[test]
    fn broad_latin_and_non_latin_user_names_drop_the_file_name() {
        let cases: &[(&str, &str)] = &[
            ("Šimon", "C:\\x\\Simon.pdf failed"),
            ("Žofie", "C:\\x\\Zofie.pdf failed"),
            ("Łukasz", "C:\\x\\Lukasz.pdf failed"),
            ("Øystein", "C:\\x\\Oystein.pdf failed"),
            ("Đorđe", "C:\\x\\Dorde.pdf failed"),
            ("Straße", "C:\\x\\Strasse.pdf failed"),
            ("Алексей", "C:\\x\\алексей.pdf failed"),
            ("Алексей", "C:\\x\\алексеи\u{0306}.pdf failed"),
            ("Αλέξανδρος", "C:\\x\\αλέξανδρος.pdf failed"),
        ];
        for (user, raw) in cases {
            let error =
                UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &[user.to_string()]);
            assert!(
                !error.details().contains("Files:"),
                "user {user:?} must drop the file name in {raw:?}: {:?}",
                error.details()
            );
        }
    }

    #[test]
    fn greek_and_cyrillic_account_names_drop_the_latin_transliteration() {
        // BUG-107: a Greek or Cyrillic account name used to leave an ASCII
        // transliteration (`Alexandros.pdf`) untouched because ascii_skeleton
        // only mapped Latin letters. The small transliteration map now folds
        // those scripts into the same skeleton, so the name is dropped. The map
        // uses the direct letter mapping; alternate romanizations such as
        // `Alexei` for `Алексей` remain a documented residual.
        let cases: &[(&str, &str)] = &[
            ("Αλέξανδρος", "C:\\x\\Alexandros.pdf failed"),
            ("Αλέξανδρος", "C:\\x\\alexandros.pdf failed"),
            ("Αλέξανδρος", "C:\\x\\ALEXANDROS.pdf failed"),
            ("Алексей", "C:\\x\\Aleksei.pdf failed"),
            ("Алексей", "C:\\x\\ALEKSEI.pdf failed"),
            ("Иван", "C:\\x\\Ivan.pdf failed"),
        ];
        for (user, raw) in cases {
            let error =
                UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &[user.to_string()]);
            assert!(
                !error.details().contains("Files:"),
                "user {user:?} must drop the transliterated file name in {raw:?}: {:?}",
                error.details()
            );
            assert!(!error.copy_text().contains("Files:"));
        }
        // A Latin account name still does not drop an unrelated file name.
        let unrelated = UserError::from_raw_with_names(
            ErrorKind::OpenFailed,
            "C:\\x\\Alexandros.pdf failed",
            &["Bob".to_owned()],
        );
        assert!(
            unrelated.details().contains("Files: Alexandros.pdf"),
            "{:?}",
            unrelated.details()
        );
    }

    #[test]
    fn dmitry_matches_the_whole_name_english_variant() {
        // BUG-122: the letter-by-letter skeleton of `Дмитрий` is `dmitrii`,
        // but the usual English spelling is `Dmitry`. A small whole-name
        // variant matches it as well; the direct skeleton stays, so
        // `Dmitrii.pdf` is still dropped.
        for raw in [
            "C:\\x\\Dmitry.pdf failed",
            "C:\\x\\dmitry.pdf failed",
            "C:\\x\\DMITRY.pdf failed",
            "C:\\x\\Dmitrii.pdf failed",
        ] {
            let error =
                UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &["Дмитрий".to_owned()]);
            assert!(
                !error.details().contains("Files:"),
                "Дмитрий must drop {raw:?}: {:?}",
                error.details()
            );
            assert!(!error.copy_text().contains("Files:"));
        }
        // A name ending in `ий` keeps its direct mapping: Даниил -> daniil.
        let daniil = UserError::from_raw_with_names(
            ErrorKind::OpenFailed,
            "C:\\x\\Daniil.pdf failed",
            &["Даниил".to_owned()],
        );
        assert!(!daniil.details().contains("Files:"));
        // An unrelated name is still shown: the variant only widens the drop.
        let unrelated = UserError::from_raw_with_names(
            ErrorKind::OpenFailed,
            "C:\\x\\Ivan.pdf failed",
            &["Дмитрий".to_owned()],
        );
        assert!(
            unrelated.details().contains("Files: Ivan.pdf"),
            "{:?}",
            unrelated.details()
        );
    }

    #[test]
    fn control_and_format_characters_drop_the_file_name() {
        let cases = [
            "C:\\x\\evil\u{202e}txt.pdf failed",
            "C:\\x\\a\u{0007}.pdf failed",
            "C:\\x\\a\u{001b}.pdf failed",
            "C:\\x\\a%00.txt failed",
            "C:\\x\\a%0A.txt failed",
            "C:\\x\\a\u{200d}.pdf failed",
        ];
        for raw in cases {
            let error = UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &[]);
            let copy = error.copy_text();
            for text in [error.details(), copy.as_str()] {
                assert!(
                    !text.contains("Files:"),
                    "unsafe name must be dropped: {raw:?} -> {text:?}"
                );
                for forbidden in ['\u{202e}', '\u{0007}', '\u{001b}', '\u{200d}', '\u{0}'] {
                    assert!(!text.contains(forbidden), "raw control in {text:?}");
                }
            }
        }
    }

    #[test]
    fn only_plain_ascii_file_names_are_shown() {
        let cases: &[(&str, &str)] = &[
            ("محمد", "C:\\x\\مُحَمَّد.pdf failed"),
            ("محمد", "C:\\x\\محمد.pdf failed"),
            ("Ίαν", "C:\\x\\Ιαν.pdf failed"),
            ("Ian", "C:\\x\\Ίαν.pdf failed"),
            ("", "C:\\x\\a\u{e0041}.pdf failed"),
            ("", "C:\\x\\a\u{00ad}.pdf failed"),
            ("", "C:\\x\\a\u{2060}.pdf failed"),
            ("", "C:\\x\\a\u{180e}.pdf failed"),
            ("", "C:\\x\\a\u{0600}.pdf failed"),
            ("", "C:\\x\\a\u{fff9}.pdf failed"),
            ("", "C:\\x\\a\u{e000}.pdf failed"),
            ("", "C:\\x\\a\u{0378}.pdf failed"),
        ];
        for (user, raw) in cases {
            let names = if user.is_empty() {
                Vec::new()
            } else {
                vec![user.to_string()]
            };
            let error = UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &names);
            assert!(
                !error.details().contains("Files:"),
                "non-ASCII name must be dropped: {raw:?} -> {:?}",
                error.details()
            );
            assert!(!error.copy_text().contains("Files:"));
        }
    }

    #[test]
    fn percent_encoded_separator_shapes_are_not_shown() {
        for raw in [
            "C:\\x\\my%20report.pdf failed",
            "C:\\x\\secret%20%281%29.pdf failed",
        ] {
            let error = UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &[]);
            assert!(
                !error.details().contains("Files:"),
                "decoded shape must be omitted: {raw:?} -> {:?}",
                error.details()
            );
        }
    }

    #[test]
    fn non_ascii_percent_escapes_drop_the_file_name() {
        // BUG-107: a literal `%E2%80%AE` used to survive as printable ASCII.
        // Any percent escape for a non-ASCII byte is now dropped before the
        // plain-ASCII allow-list, so a hidden RTL override cannot be shown as
        // an escape either.
        for raw in [
            "C:\\x\\a%E2%80%AE.txt failed",
            "C:\\x\\a%C3%A9.pdf failed",
            "C:\\x\\a%F0%9F%91%8D.txt failed",
        ] {
            let error = UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &[]);
            assert!(
                !error.details().contains("Files:"),
                "a non-ASCII percent escape must drop the name: {raw:?} -> {:?}",
                error.details()
            );
            assert!(!error.copy_text().contains("Files:"));
        }
        // An ASCII escape that decodes to a harmless ASCII byte is unaffected.
        let ascii =
            UserError::from_raw_with_names(ErrorKind::OpenFailed, "C:\\x\\%41.pdf failed", &[]);
        assert!(
            ascii.details().contains("Files: A.pdf"),
            "{:?}",
            ascii.details()
        );
    }

    #[test]
    fn code_needs_a_delimiter_that_is_not_a_file_extension() {
        // BUG-107: `code 5.pdf` used to produce a false `Codes: 5 (...)`
        // line. The digits before a file extension are part of the name, not
        // an operating-system code.
        let error =
            UserError::from_raw_with_names(ErrorKind::Unknown, "C:\\x\\code 5.pdf failed", &[]);
        assert!(
            !error.details().contains("Codes:"),
            "a code before a file extension must be dropped: {:?}",
            error.details()
        );
        assert!(!error.copy_text().contains("Codes:"));
        assert!(
            !error.details().contains("Files:"),
            "a code before a file extension must not become a file name: {:?}",
            error.details()
        );
        assert!(!error.copy_text().contains("Files:"));

        // A sentence period and a closing bracket are still delimiters.
        let kept = UserError::from_raw_with_names(ErrorKind::Unknown, "code 126. code 5)", &[]);
        let details = kept.details();
        assert!(
            details.contains("126 (a required file or one of its dependencies is missing)"),
            "{details:?}"
        );
        assert!(details.contains("5 (access was denied)"), "{details:?}");
    }

    #[test]
    fn code_requires_a_word_boundary_and_a_delimiter() {
        let error = UserError::from_raw_with_names(
            ErrorKind::Unknown,
            "code 123456 decode 5 barcode 5 code 99999999999 code 5",
            &[],
        );
        let details = error.details();
        assert!(details.contains("5 (access was denied)"), "{details:?}");
        for wrong in ["12345", "123456", "99999", "99999999999"] {
            assert!(!details.contains(wrong), "{wrong:?} reached {details:?}");
        }
    }

    #[test]
    fn names_with_spaces_brackets_or_commas_are_not_shown() {
        for raw in [
            "C:\\x\\my report.pdf failed",
            "C:\\x\\secret (1).pdf failed",
            "C:\\x\\a[1].pdf failed",
            "C:\\x\\a,b.pdf failed",
        ] {
            let error = UserError::from_raw_with_names(ErrorKind::OpenFailed, raw, &[]);
            assert!(
                !error.details().contains("Files:"),
                "unsafe token shape must not produce a name: {raw:?} -> {:?}",
                error.details()
            );
        }
    }

    #[test]
    fn os_error_codes_require_exact_digits_and_a_closing_paren() {
        let error = UserError::from_raw_with_names(
            ErrorKind::Unknown,
            "(os error 99999999999) (os error -5) (os error 0x1f) (os error 12 34) (os error 12)",
            &[],
        );
        let details = error.details();
        assert!(details.contains("12 (the operating system reported this code)"));
        for wrong in ["99999", "99999999999", "-5", "0x1f", "12 34"] {
            assert!(!details.contains(wrong), "{wrong:?} reached {details:?}");
        }
    }

    #[test]
    fn fixed_summaries_are_never_rewritten_by_user_names() {
        let names = vec!["page".to_owned(), "file".to_owned(), "document".to_owned()];
        let error = UserError::from_raw_with_names(
            ErrorKind::OpenFailed,
            "C:\\Users\\page\\document.pdf could not be found",
            &names,
        );
        assert_eq!(error.summary(), "That file could not be found.");
        assert!(!error.summary().contains("<user>"));
    }

    #[test]
    fn every_summary_is_a_plain_sentence_without_paths_or_codes() {
        let raws = [
            (ErrorKind::OpenFailed, "Choose a PDF file to open."),
            (
                ErrorKind::OpenFailed,
                "C:\\Users\\John Smith\\Desktop\\notes.pdf could not be found.",
            ),
            (
                ErrorKind::SaveFailed,
                "document I/O failed: Access is denied. (os error 5)",
            ),
            (
                ErrorKind::PrintFailed,
                "This document's permissions do not allow printing.",
            ),
            (ErrorKind::ExportFailed, "export failed"),
            (
                ErrorKind::PasswordWrong,
                "the supplied password does not open the document",
            ),
            (
                ErrorKind::PasswordRequired,
                "the document is encrypted; an open password is required",
            ),
            (
                ErrorKind::OpenFailed,
                "This PDF is too large (limit 2 GiB).",
            ),
            (
                ErrorKind::PdfEngineFailed,
                "Could not read the size of page 2: page 2 is out of range",
            ),
        ];
        for (hint, raw) in raws {
            let error = UserError::from_raw_with_names(hint, raw, &names());
            assert!(!error.summary().contains("C:\\"));
            assert!(!error.summary().contains("os error"));
            assert!(!error.summary().contains("render backend error"));
            assert!(error.summary().chars().count() > 10);
        }
    }

    #[test]
    fn codes_are_explained_including_hresults_and_unknown_numbers() {
        let error = UserError::from_raw_with_names(
            ErrorKind::Unknown,
            "failed (os error 999), hresult 0x8007007E, code 5",
            &[],
        );
        let details = error.details();
        assert!(details.contains("999 (the operating system reported this code)"));
        assert!(details.contains("0x8007007E (the specified module could not be found)"));
        assert!(details.contains("5 (access was denied)"));
        assert!(details.contains("Unknown error"));
    }

    #[test]
    fn details_cap_drops_whole_parts_and_never_splits_a_code() {
        let mut raw = String::new();
        for code in 2..=200 {
            raw.push_str(&format!("(os error {code}) "));
        }
        for index in 0..40 {
            raw.push_str(&format!("C:\\x\\file{index}.pdf "));
        }
        let error = UserError::from_raw_with_names(ErrorKind::Unknown, &raw, &[]);
        assert!(error.details().chars().count() <= MAX_DETAILS_CHARS);
        for line in error.details().lines() {
            if line.starts_with("Codes: ") {
                assert!(!line.ends_with('('));
                assert!(!line.contains("(os error"));
            }
            if line.starts_with("Files: ") {
                assert!(!line.ends_with(','));
            }
        }
    }

    #[test]
    fn hostile_raw_inputs_finish_well_under_two_hundred_milliseconds() {
        let cases = [
            "C:\\a) ".repeat(200_000),
            "C:\\".repeat(300_000),
            "(os error ".repeat(100_000),
            "%".repeat(1_000_000),
            "\\\\?\\".repeat(250_000),
            "https://example.com/".repeat(50_000),
        ];
        for (index, raw) in cases.iter().enumerate() {
            let start = Instant::now();
            let error = UserError::from_raw_with_names(ErrorKind::Unknown, raw, &names());
            let elapsed = start.elapsed();
            assert!(
                elapsed < Duration::from_millis(200),
                "case {index} took {elapsed:?}"
            );
            assert!(error.details().chars().count() <= MAX_DETAILS_CHARS);
        }
    }

    #[test]
    fn too_large_password_and_unknown_kinds_are_typed() {
        let too_large =
            UserError::from_raw_with_names(ErrorKind::OpenFailed, "This PDF is too large", &[]);
        assert_eq!(too_large.kind(), ErrorKind::FileTooLarge);

        let wrong = UserError::from_raw_with_names(
            ErrorKind::PasswordWrong,
            "the supplied password does not open the document",
            &[],
        );
        assert_eq!(wrong.kind(), ErrorKind::PasswordWrong);
        assert_eq!(wrong.summary(), "That password did not work. Try again.");

        let unknown = UserError::from_raw_with_names(ErrorKind::Unknown, "odd", &[]);
        assert_eq!(
            unknown.summary(),
            "Something went wrong. The details may help."
        );
        assert_eq!(unknown.details(), "Unknown error");
    }

    #[test]
    fn the_copy_text_has_the_version_and_never_a_path() {
        let error = UserError::from_raw_with_names(ErrorKind::OpenFailed, PDFIUM_RAW, &names());
        let text = error.copy_text();
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
        assert!(text.contains("Area: open"));
        assert!(text.contains("Kind: pdfium-missing"));
        assert!(text.contains(PDFIUM_MISSING_SUMMARY));
        assert_private(&text, &["John Smith", "Program Files"]);
    }

    #[test]
    fn each_kind_maps_to_its_fixed_app_log_event() {
        for (kind, event) in [
            (ErrorKind::PdfiumMissing, FailureEvent::OpenFailed),
            (ErrorKind::OpenFailed, FailureEvent::OpenFailed),
            (ErrorKind::PasswordWrong, FailureEvent::OpenFailed),
            (ErrorKind::PasswordRequired, FailureEvent::OpenFailed),
            (ErrorKind::FileTooLarge, FailureEvent::OpenFailed),
            (ErrorKind::PdfEngineFailed, FailureEvent::OpenFailed),
            (ErrorKind::SaveFailed, FailureEvent::SaveFailed),
            (ErrorKind::PrintFailed, FailureEvent::PrintFailed),
            (ErrorKind::ExportFailed, FailureEvent::ExportFailed),
            (ErrorKind::Unknown, FailureEvent::AppFailed),
        ] {
            assert_eq!(kind.failure_event(), event, "kind {kind:?}");
        }
    }
}
