//! Signature-request tracker (A-31, slice 1): data model and `mailto:` URL.
//!
//! This slice is the durable half of "Request signature by email": a bounded,
//! tab-separated list of requests under the per-user configuration directory,
//! the match that marks one request signed when its signed copy comes back, and a
//! pure `mailto:` builder. There is no UI and no network here; launching the
//! mail client is an explicit host boundary in [`open_mailto`].

use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::Command;

use pdfxi_security::crypto::sha::sha256;

use crate::settings;

/// Whether a signature request is still waiting or has been satisfied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignRequestStatus {
    /// Sent to the recipient and not yet matched to a signed document.
    Pending,
    /// A signed copy of the document was matched to this request.
    Signed,
}

impl SignRequestStatus {
    /// The tab-separated field spelling.
    fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Signed => "signed",
        }
    }

    /// Parse a field spelling; unknown values are rejected as corrupt.
    fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "signed" => Some(Self::Signed),
            _ => None,
        }
    }
}

/// The exact file that was sent: its length and SHA-256 digest.
///
/// A PDF signature is appended, so a returned copy starts with these bytes
/// even after it has been renamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SentFile {
    /// Length in bytes.
    len: usize,
    /// SHA-256 of the whole file.
    digest: [u8; 32],
}

impl SentFile {
    /// Fingerprint the bytes that are being sent.
    pub(crate) fn new(bytes: &[u8]) -> Self {
        Self {
            len: bytes.len(),
            digest: sha256(bytes),
        }
    }

    /// Whether `returned` is this file with something appended.
    fn is_extended_by(self, returned: &[u8]) -> bool {
        returned.len() > self.len && sha256(&returned[..self.len]) == self.digest
    }

    /// The two tab-separated field spellings.
    fn fields(self) -> (String, String) {
        let digest = self.digest.iter().map(|byte| format!("{byte:02x}"));
        (self.len.to_string(), digest.collect())
    }

    /// Parse [`Self::fields`]; `None` for an empty or damaged fingerprint.
    fn parse(len: &str, digest: &str) -> Option<Self> {
        if digest.len() != 64 || !digest.is_ascii() {
            return None;
        }
        let mut bytes = [0; 32];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&digest[index * 2..index * 2 + 2], 16).ok()?;
        }
        Some(Self {
            len: len.parse().ok()?,
            digest: bytes,
        })
    }
}

/// What a returned signed copy says about the pending requests.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReturnMatch {
    /// No pending request is about this document.
    None,
    /// Exactly this request was for this document and this signer.
    Request(u64),
    /// The document was requested, but the signer does not settle which
    /// request it answers. The user has to decide.
    Unclear(Vec<u64>),
}

/// One request that a named recipient sign a specific document.
pub(crate) struct SignRequest {
    /// Stable request number, unique within the tracker file.
    id: u64,
    /// Document that was sent out.
    document: PathBuf,
    /// Recipient address or display text as typed by the user.
    recipient: String,
    /// Mail subject.
    subject: String,
    /// Unix seconds when the request was recorded.
    sent_at_unix: u64,
    /// Current state of the request.
    status: SignRequestStatus,
    /// Fingerprint of the file that was sent; `None` in older trackers.
    sent: Option<SentFile>,
}

impl SignRequest {
    /// Stable request number.
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    /// Document that was sent out.
    pub(crate) fn document(&self) -> &Path {
        &self.document
    }

    /// Recipient address or display text as typed by the user.
    pub(crate) fn recipient(&self) -> &str {
        &self.recipient
    }

    /// Current state of the request.
    pub(crate) fn status(&self) -> SignRequestStatus {
        self.status
    }
}

/// The on-disk request list plus its file path.
pub(crate) struct SignRequestTracker {
    /// File the list is saved to and loaded from.
    path: PathBuf,
    /// Requests in insertion order.
    requests: Vec<SignRequest>,
}

/// The header line written before every request row.
const HEADER: &str = "id\tdocument\trecipient\tsubject\tsent_at_unix\tstatus\tbytes\tsha256";

impl SignRequestTracker {
    /// Load the tracker at `path`.
    ///
    /// A missing, unreadable or corrupt file yields an empty tracker: this is a
    /// convenience list, so it never fails an open or panics on bad bytes.
    pub(crate) fn load(path: PathBuf) -> Self {
        let requests = std::fs::read_to_string(&path)
            .map(|text| parse_requests(&text))
            .unwrap_or_default();
        Self { path, requests }
    }

    /// Write the tracker, creating the parent directory when needed.
    ///
    /// Fields are escaped with [`escape_field`], so a tab or newline in a
    /// recipient or subject stays inside its column.
    pub(crate) fn save(&self) -> std::io::Result<()> {
        if let Some(parent) = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut text = String::from(HEADER);
        text.push('\n');
        for request in &self.requests {
            text.push_str(&request.id.to_string());
            text.push('\t');
            text.push_str(&escape_field(&request.document.to_string_lossy()));
            text.push('\t');
            text.push_str(&escape_field(&request.recipient));
            text.push('\t');
            text.push_str(&escape_field(&request.subject));
            text.push('\t');
            text.push_str(&request.sent_at_unix.to_string());
            text.push('\t');
            text.push_str(request.status.as_str());
            let (len, digest) = request.sent.map(SentFile::fields).unwrap_or_default();
            text.push('\t');
            text.push_str(&len);
            text.push('\t');
            text.push_str(&digest);
            text.push('\n');
        }
        std::fs::write(&self.path, text)
    }

    /// Record a new pending request and return its id.
    ///
    /// The tracker is not written until [`Self::save`] is called.
    pub(crate) fn record(
        &mut self,
        document: PathBuf,
        recipient: &str,
        subject: &str,
        now_unix: u64,
        sent: Option<SentFile>,
    ) -> u64 {
        let id = self
            .requests
            .iter()
            .map(|request| request.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.requests.push(SignRequest {
            id,
            document,
            recipient: recipient.to_owned(),
            subject: subject.to_owned(),
            sent_at_unix: now_unix,
            status: SignRequestStatus::Pending,
            sent,
        });
        id
    }

    /// Decide which pending request a returned signed copy answers.
    ///
    /// The copy must extend the exact file that was sent and carry the
    /// recipient's address as a whole name attribute of the signer. If several
    /// revisions were sent, the longest one it contains wins. Anything less
    /// certain is reported as [`ReturnMatch::Unclear`] and changes nothing.
    pub(crate) fn match_return(
        &self,
        document: &Path,
        returned: &[u8],
        signer_subject: &str,
    ) -> ReturnMatch {
        let same_document: Vec<&SignRequest> = self
            .pending()
            .filter(|request| match request.sent {
                Some(sent) => sent.is_extended_by(returned),
                // Older rows have only the path, which never proves content.
                None => request.document == document,
            })
            .collect();
        if same_document.is_empty() {
            return ReturnMatch::None;
        }
        let names = signer_addresses(signer_subject);
        let exact = |request: &&SignRequest| {
            request.sent.is_some() && names.contains(&address(&request.recipient))
        };
        let longest = same_document
            .iter()
            .copied()
            .filter(exact)
            .filter_map(|request| request.sent.map(|sent| sent.len))
            .max();
        let best: Vec<u64> = same_document
            .iter()
            .copied()
            .filter(exact)
            .filter(|request| request.sent.map(|sent| sent.len) == longest)
            .map(|request| request.id)
            .collect();
        match best.as_slice() {
            [id] => ReturnMatch::Request(*id),
            [] => ReturnMatch::Unclear(same_document.iter().map(|request| request.id).collect()),
            _ => ReturnMatch::Unclear(best),
        }
    }

    /// Mark one pending request signed; `false` when it was not pending.
    pub(crate) fn mark_signed(&mut self, id: u64) -> bool {
        let request = self
            .requests
            .iter_mut()
            .find(|request| request.id == id && request.status == SignRequestStatus::Pending);
        let found = request.is_some();
        if let Some(request) = request {
            request.status = SignRequestStatus::Signed;
        }
        found
    }

    /// Return a request to pending after its change could not be saved.
    pub(crate) fn mark_pending(&mut self, id: u64) {
        if let Some(request) = self.requests.iter_mut().find(|request| request.id == id) {
            request.status = SignRequestStatus::Pending;
        }
    }

    /// Iterate over the requests that are still pending.
    pub(crate) fn pending(&self) -> impl Iterator<Item = &SignRequest> {
        self.requests
            .iter()
            .filter(|request| request.status == SignRequestStatus::Pending)
    }

    /// Every request, in insertion order.
    pub(crate) fn all(&self) -> &[SignRequest] {
        &self.requests
    }

    /// The per-user tracker file.
    ///
    /// Windows uses `%APPDATA%\PDFXI\sign-requests.tsv` (falling back to the
    /// home directory's roaming profile), other systems use
    /// `$XDG_CONFIG_HOME/PDFXI/sign-requests.tsv` or
    /// `~/.config/PDFXI/sign-requests.tsv`. The OS temporary directory is the
    /// last resort when no home directory exists.
    pub(crate) fn tracker_path() -> PathBuf {
        config_root().map_or_else(
            || std::env::temp_dir().join("PDFXI").join("sign-requests.tsv"),
            |root| root.join("PDFXI").join("sign-requests.tsv"),
        )
    }
}

/// The platform configuration root, or `None` when the environment exposes none.
#[cfg(windows)]
fn config_root() -> Option<PathBuf> {
    non_empty_env("APPDATA")
        .map(PathBuf::from)
        .or_else(|| settings::home_dir().map(|home| home.join("AppData").join("Roaming")))
}

/// The platform configuration root, or `None` when the environment exposes none.
#[cfg(not(windows))]
fn config_root() -> Option<PathBuf> {
    non_empty_env("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| settings::home_dir().map(|home| home.join(".config")))
}

/// Read an environment variable, treating an empty value as unset.
fn non_empty_env(name: &str) -> Option<String> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned())
}

/// The bare, lower-case address in `Name <address>` or `address`.
fn address(recipient: &str) -> String {
    let inner = recipient
        .rsplit_once('<')
        .and_then(|(_, rest)| rest.split_once('>'))
        .map_or(recipient, |(inner, _)| inner);
    inner.trim().to_lowercase()
}

/// Whole e-mail or common-name values in an RFC 4514 subject, lower-case.
///
/// Values are split only at unescaped separators, so an address inside a longer
/// or crafted value never counts as the signer's own.
fn signer_addresses(subject: &str) -> Vec<String> {
    let mut attributes = vec![String::new()];
    let mut characters = subject.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                if let (Some(current), Some(escaped)) = (attributes.last_mut(), characters.next()) {
                    current.push(escaped);
                }
            }
            ',' | '+' => attributes.push(String::new()),
            other => {
                if let Some(current) = attributes.last_mut() {
                    current.push(other);
                }
            }
        }
    }
    attributes
        .iter()
        .filter_map(|attribute| attribute.split_once('='))
        .filter(|(key, value)| {
            let key = key.trim();
            value.contains('@') && ["emailAddress", "E", "CN"].contains(&key)
        })
        .map(|(_, value)| value.trim().to_lowercase())
        .collect()
}

/// Escape backslashes, tabs and line breaks so one field stays on one row.
fn escape_field(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Reverse [`escape_field`]; unknown escapes are kept literally.
fn unescape_field(value: &str) -> String {
    let mut unescaped = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            unescaped.push(character);
            continue;
        }
        match characters.next() {
            Some('t') => unescaped.push('\t'),
            Some('n') => unescaped.push('\n'),
            Some('r') => unescaped.push('\r'),
            Some('\\') => unescaped.push('\\'),
            Some(other) => {
                unescaped.push('\\');
                unescaped.push(other);
            }
            None => unescaped.push('\\'),
        }
    }
    unescaped
}

/// Parse a tracker file, skipping the header, blank lines and corrupt rows.
fn parse_requests(text: &str) -> Vec<SignRequest> {
    let mut requests = Vec::new();
    for line in text.lines() {
        if line.starts_with("id\t") || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        // Trackers written before the fingerprint columns have six fields.
        if fields.len() != 6 && fields.len() != 8 {
            continue;
        }
        let (Ok(id), Ok(sent_at_unix), Some(status)) = (
            fields[0].parse::<u64>(),
            fields[4].parse::<u64>(),
            SignRequestStatus::parse(fields[5]),
        ) else {
            continue;
        };
        requests.push(SignRequest {
            id,
            document: PathBuf::from(unescape_field(fields[1])),
            recipient: unescape_field(fields[2]),
            subject: unescape_field(fields[3]),
            sent_at_unix,
            status,
            sent: fields
                .get(6)
                .zip(fields.get(7))
                .and_then(|(len, digest)| SentFile::parse(len, digest)),
        });
    }
    requests
}

/// Build the `mailto:` URL for a signature request.
///
/// `address` comes from [`mail_address`]. Its two parts, the subject and the
/// body are percent-encoded, including space, `&`, `=`, `#`, `?` and line breaks
/// (`%0A`), so nothing the user types can add a header or a second recipient
/// (BUG-161).
pub(crate) fn request_mailto_url(address: &str, subject: &str, body: &str) -> String {
    let address = match address.split_once('@') {
        Some((local, domain)) => {
            format!("{}@{}", percent_encode(local), percent_encode(domain))
        }
        None => percent_encode(address),
    };
    format!(
        "mailto:{address}?subject={}&body={}",
        percent_encode(subject),
        percent_encode(body)
    )
}

/// The one e-mail address in `ada@example.com` or `Ada Lovelace
/// <ada@example.com>`, or `None` when it is not reliably one address.
pub(crate) fn mail_address(recipient: &str) -> Option<&str> {
    let recipient = recipient.trim();
    let address = match recipient.split_once('<') {
        Some((name, rest)) => {
            let address = rest.strip_suffix('>')?.trim();
            // `eve@a.example <ada@b.example>` shows one address and writes to
            // another. Mail programs do write the same address twice.
            let name = name.trim().trim_matches(['"', '\'']);
            if name.contains('@') && !name.eq_ignore_ascii_case(address) {
                return None;
            }
            address
        }
        None => recipient,
    };
    let (local, domain) = address.split_once('@')?;
    let dotted = |part: &str, extra: &str| {
        part.split('.').all(|piece| {
            !piece.is_empty()
                && piece
                    .chars()
                    .all(|c| c.is_alphanumeric() || extra.contains(c))
        })
    };
    let sound = dotted(local, "!#$%&'*+-/=?^_`{|}~")
        && dotted(domain, "-")
        && address.len() <= 254
        && domain
            .split('.')
            .all(|label| !label.starts_with('-') && !label.ends_with('-'));
    sound.then_some(address)
}

/// Percent-encode everything except unreserved URL characters.
fn percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Hand a `mailto:` URL to the platform's mail client.
///
/// This is the only process launch in the module. It does not wait for the
/// mail client and it is never called from tests. Windows opens the link with
/// its own link handler; no command processor reads it (BUG-161).
pub(crate) fn open_mailto(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let status = mail_link_opener(url).status()?;
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(url).status()?;
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let status = Command::new("xdg-open").arg(url).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "mail client launcher exited with {status}"
        )))
    }
}

/// The Windows program that opens a link, with `url` as one plain argument.
#[cfg(windows)]
fn mail_link_opener(url: &str) -> std::process::Command {
    let system = std::env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from)
        .join("System32");
    let mut command = crate::hidden_process::hidden_command(system.join("rundll32.exe"));
    command.arg("url.dll,FileProtocolHandler").arg(url);
    command
}

/// Longest link Windows hands to a mail program; a longer one opens nothing and
/// reports no error, so it is refused before it is sent.
pub(crate) const MAX_MAILTO_CHARS: usize = 2_048;

#[cfg(test)]
mod tests {
    use super::*;

    /// BUG-161: exactly one address, or a refusal.
    #[test]
    fn only_one_plain_address_is_accepted() {
        for (typed, address) in [
            ("ada@example.com", "ada@example.com"),
            ("  ada@example.com ", "ada@example.com"),
            ("Ada Lovelace <ada@example.com>", "ada@example.com"),
            (
                "\"Lovelace, Ada\" <ada+pdf@example.co.uk>",
                "ada+pdf@example.co.uk",
            ),
            ("ada@example.com <ada@example.com>", "ada@example.com"),
            ("o'neil&co=1?@example.com", "o'neil&co=1?@example.com"),
            ("j\u{f6}rg@b\u{fc}ro.example", "j\u{f6}rg@b\u{fc}ro.example"),
        ] {
            assert_eq!(mail_address(typed), Some(address), "{typed}");
        }
        for typed in [
            "",
            "@",
            "ada",
            "ada@",
            "@example.com",
            "ada@@example.com",
            "ada@example.com,eve@example.com",
            "ada@example.com;eve@example.com",
            "ada@example.com eve@example.com",
            "ada@example.com\neve@example.com",
            "ada@example.com?cc=eve@example.com",
            "ada@example.com?cc=eve",
            "ada@example.com&calc",
            "ada..b@example.com",
            "ada@example..com",
            "ada@-example.com",
            "\"ada\"@example.com",
            "eve@example.org <ada@example.com>",
            "Ada <ada@example.com",
            "Ada <ada@example.com> <eve@example.com>",
        ] {
            assert_eq!(mail_address(typed), None, "{typed:?}");
        }
    }

    /// BUG-161: the link reaches Windows' link handler unchanged, as one
    /// argument, and no command processor is involved.
    #[cfg(windows)]
    #[test]
    fn the_mail_link_is_opened_without_a_command_processor() {
        let url = request_mailto_url("o'neil&co@example.com", "50% & more", "a^b|c>d\"e");
        assert_eq!(
            url,
            "mailto:o%27neil%26co@example.com?subject=50%25%20%26%20more&body=a%5Eb%7Cc%3Ed%22e"
        );
        let command = mail_link_opener(&url);
        let program = Path::new(command.get_program());
        assert!(program.ends_with("System32/rundll32.exe"), "{program:?}");
        let arguments: Vec<_> = command.get_args().collect();
        assert_eq!(arguments, ["url.dll,FileProtocolHandler", url.as_str()]);
    }
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A unique tracker path under `target/tmp/sign-requests/`.
    fn temp_path(tag: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/sign-requests");
        std::fs::create_dir_all(&dir).expect("create the temporary directory");
        dir.join(format!("tracker-{}-{tag}-{unique}.tsv", std::process::id()))
    }

    #[test]
    fn mailto_url_encodes_subject_body_and_keeps_recipient_at() {
        let url = request_mailto_url(
            "ada@example.com",
            "Please sign & return\nThanks",
            "Line #1 = ready?",
        );
        assert!(url.starts_with("mailto:ada@example.com?subject="));
        assert!(url.contains("subject=Please%20sign%20%26%20return%0AThanks"));
        assert!(url.contains("body=Line%20%231%20%3D%20ready%3F"));
    }

    #[test]
    fn records_survive_save_and_load_as_pending() {
        let path = temp_path("roundtrip");
        let mut tracker = SignRequestTracker::load(path.clone());
        let first = tracker.record(
            PathBuf::from(r"C:\docs\a.pdf"),
            "ada@example.com",
            "Sign A",
            1_700_000_000,
            Some(SentFile::new(b"file a")),
        );
        let second = tracker.record(
            PathBuf::from(r"C:\docs\b.pdf"),
            "grace@example.com",
            "Sign B",
            1_700_000_100,
            None,
        );
        assert_eq!((first, second), (1, 2));
        tracker.save().expect("save the tracker");

        let loaded = SignRequestTracker::load(path.clone());
        assert_eq!(loaded.all().len(), 2);
        assert_eq!(loaded.pending().count(), 2);
        assert_eq!(loaded.all()[0].document, PathBuf::from(r"C:\docs\a.pdf"));
        assert_eq!(loaded.all()[0].recipient, "ada@example.com");
        assert_eq!(loaded.all()[0].subject, "Sign A");
        assert_eq!(loaded.all()[0].sent_at_unix, 1_700_000_000);
        assert_eq!(loaded.all()[0].status, SignRequestStatus::Pending);
        assert_eq!(loaded.all()[1].document, PathBuf::from(r"C:\docs\b.pdf"));
        assert_eq!(loaded.all()[0].sent, Some(SentFile::new(b"file a")));
        assert_eq!(loaded.all()[1].sent, None);
        let _ = std::fs::remove_file(&path);
    }

    /// BUG-160: one return closes one request, never its neighbours.
    #[test]
    fn a_return_answers_only_the_request_for_its_document_and_signer() {
        let mut tracker = SignRequestTracker::load(temp_path("match"));
        let mut send = |file: &str, bytes: &[u8], to: &str| {
            tracker.record(file.into(), to, "Sign", 1, Some(SentFile::new(bytes)))
        };
        let ada = send("a.pdf", b"file a", "Ada <Ada@example.com>");
        let grace = send("a.pdf", b"file a", "grace@example.com");
        let other = send("b.pdf", b"file b", "ada@example.com");
        let revised = send("a.pdf", b"file a, revised", "ada@example.com");
        let renamed = Path::new("signed by ada.pdf");
        let subject = "CN=Ada Lovelace,emailAddress=ada@example.com";
        let check = |bytes: &[u8], subject: &str| tracker.match_return(renamed, bytes, subject);

        // The right file and signer, under a new name.
        assert_eq!(check(b"file a+sig", subject), ReturnMatch::Request(ada));
        assert_eq!(check(b"file b+sig", subject), ReturnMatch::Request(other));
        // The copy contains both revisions; the later one was answered.
        assert_eq!(
            check(b"file a, revised+sig", subject),
            ReturnMatch::Request(revised)
        );
        // The unsigned original and an unrelated document are not returns.
        assert_eq!(check(b"file b", subject), ReturnMatch::None);
        assert_eq!(check(b"file c+sig", subject), ReturnMatch::None);
        // Similar, embedded or missing addresses never pick a request.
        for unclear in [
            "CN=Ada,emailAddress=ada@example.com.evil.test",
            "CN=Ada,emailAddress=xada@example.com",
            "CN=Mallory\\,emailAddress=ada@example.com",
            "CN=Ada,OU=ada@example.com",
            "CN=Ada Lovelace",
        ] {
            assert_eq!(
                check(b"file a+sig", unclear),
                ReturnMatch::Unclear(vec![ada, grace]),
                "{unclear}"
            );
        }

        assert!(tracker.mark_signed(ada));
        assert!(!tracker.mark_signed(ada), "already signed");
        let pending: Vec<u64> = tracker.pending().map(SignRequest::id).collect();
        assert_eq!(pending, [grace, other, revised]);
    }

    /// The same person asked twice, and rows from an older tracker file.
    #[test]
    fn duplicate_and_older_requests_wait_for_the_user() {
        let path = temp_path("older");
        std::fs::write(
            &path,
            "id\tdocument\trecipient\tsubject\tsent_at_unix\tstatus\n\
             7\told.pdf\tada@example.com\tSign\t1\tpending\n",
        )
        .expect("older tracker");
        let mut tracker = SignRequestTracker::load(path.clone());
        let subject = "emailAddress=ada@example.com";
        assert_eq!(
            tracker.match_return(Path::new("old.pdf"), b"anything", subject),
            ReturnMatch::Unclear(vec![7])
        );
        let sent = Some(SentFile::new(b"file"));
        let first = tracker.record("f.pdf".into(), "ada@example.com", "Sign", 2, sent);
        let second = tracker.record("f.pdf".into(), "ada@example.com", "Again", 3, sent);
        assert_eq!(
            tracker.match_return(Path::new("f.pdf"), b"file+sig", subject),
            ReturnMatch::Unclear(vec![first, second])
        );
        assert_eq!(tracker.pending().count(), 3);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn corrupt_tracker_file_loads_as_empty() {
        let path = temp_path("corrupt");
        std::fs::write(
            &path,
            "id\tdocument\trecipient\nnot-a-number\t\t\t\t\t\n\u{0}\u{0}",
        )
        .expect("write a corrupt tracker");
        let tracker = SignRequestTracker::load(path.clone());
        assert!(tracker.all().is_empty());
        assert_eq!(tracker.pending().count(), 0);
        let _ = std::fs::remove_file(&path);
    }
}
