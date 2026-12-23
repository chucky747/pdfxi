//! Certificate signing card and signature verification panel.
//!
//! The card is capability-gated by [`Capability::Signing`] and opens only for an
//! open, writable document. Loading a PKCS#12 identity, drawing the typed
//! appearance and the session signature all run on the UI thread: the measured
//! signing call is about 0.13 s, so there is no progress window to fake and no
//! Stop button to leave dead.
//!
//! The panel never parses PDF or certificate bytes itself: it calls the
//! `pdfxi-security`, `pdfxi-edit` and `pdfxi-document` entry points and shows
//! their typed results.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use pdfxi_document::DocumentSession;
use pdfxi_edit::{Point, add_text_note};
use pdfxi_forms::FormField;
use pdfxi_forms::{FormFieldKind, read_acroform};
use pdfxi_security::{
    SignOptions, SignatureStatus, SignatureVerification, SigningIdentity, verify_signature,
};

use super::capabilities::Capability;
use super::sign_request::{
    MAX_MAILTO_CHARS, ReturnMatch, SentFile, SignRequestStatus, SignRequestTracker, mail_address,
    open_mailto, request_mailto_url,
};
use super::widgets::{explained_field, text_area, text_box};
use crate::design::typography::TypeRole;
use crate::design::{Icon, Palette, icon, radii};
use crate::ui::{AppCommand, HelpTopic, PdfxiApp};

/// State of the Sign card and the last verification readout.
#[derive(Default)]
pub(crate) struct SigningUiState {
    /// Whether the card is visible.
    pub(crate) open: bool,
    /// Tab the card was opened for.
    pub(crate) tab: Option<crate::TabId>,
    /// Chosen PKCS#12 container.
    pub(crate) pfx_path: Option<PathBuf>,
    /// Masked container password.
    ///
    /// The value is cleared as soon as the identity is imported, so the panel
    /// never keeps the secret longer than the import call.
    pub(crate) password: String,
    /// Imported identity. Held in memory only; never written to disk.
    pub(crate) identity: Option<SigningIdentity>,
    /// Signer subject after a successful identity load.
    pub(crate) subject: Option<String>,
    /// Number of certificates in the imported chain.
    pub(crate) chain_len: usize,
    /// Typed identity-load error.
    pub(crate) identity_error: Option<String>,
    /// Optional signature reason.
    pub(crate) reason: String,
    /// Optional signature location.
    pub(crate) location: String,
    /// Zero-based page that receives the signature.
    pub(crate) page: usize,
    /// Typed appearance text drawn as a stamp on the active page.
    pub(crate) appearance: String,
    /// Signatures written through this card, used for unique field names.
    pub(crate) signatures: usize,
    /// Progress message while an identity or signing worker runs.
    pub(crate) progress: Option<String>,
    /// Typed signing error.
    pub(crate) error: Option<String>,
    /// Last verification result for [`Self::verification_tab`].
    pub(crate) verification: Option<SignatureVerification>,
    /// Tab the verification result belongs to.
    pub(crate) verification_tab: Option<crate::TabId>,
    /// Typed verification error.
    pub(crate) verification_error: Option<String>,
    /// Page of the verified signature; `None` when the file does not say.
    pub(crate) signed_page: Option<usize>,
    /// Text the verified signature shows on its page.
    pub(crate) signed_text: String,
    /// The readout of every open signed document (BUG-184).
    readouts: HashMap<crate::TabId, SignatureReadout>,
    /// Recipient address for a signature request.
    pub(crate) request_recipient: String,
    /// Optional subject for a signature request.
    pub(crate) request_subject: String,
    /// Optional message for a signature request.
    pub(crate) request_message: String,
    /// Durable signature-request list, loaded once.
    pub(crate) tracker: Option<super::sign_request::SignRequestTracker>,
    /// Tracker file injected by tests or resolved from the platform.
    pub(crate) tracker_path: Option<PathBuf>,
    /// Typed tracker or mail-client error.
    pub(crate) tracker_error: Option<String>,
    /// Requests an opened signed copy may answer; the user decides which.
    pub(crate) unclear_returns: Vec<u64>,
    /// Tab holding that signed copy; the hint shows only while it is active.
    pub(crate) unclear_tab: Option<crate::TabId>,
    /// Set when `Request signature` opens the card.
    ///
    /// The next card frame scrolls the body to the request form and focuses the
    /// recipient field, so the status line never names a control below the fold
    /// (BUG-035). The flag is cleared once the frame has applied the scroll and
    /// focus.
    pub(crate) focus_request: bool,
    /// Painted card frame from the last layout pass.
    ///
    /// The bounded-layout test reads it to prove the card never grows past the
    /// screen (BUG-015); it is `None` until the card has been drawn once.
    pub(crate) window_rect: Option<egui::Rect>,
    /// Painted viewport rect of the scrolling card body from the last layout
    /// pass.
    ///
    /// This is the `ScrollArea` clip rect, not the screen: everything inside it
    /// is visible and everything outside is clipped (BUG-026). `None` until the
    /// card has been drawn once.
    pub(crate) scroll_clip_rect: Option<egui::Rect>,
    /// The pinned footer band below the scrolling body from the last layout
    /// pass.
    ///
    /// It starts at the body's clip bottom (the boundary the footer must stay
    /// clear of) and ends at the bottom edge of the Close button, so its height
    /// is exactly what the body above had to reserve. The widget tests compare
    /// this painted height with [`sign_card_footer_height`] to prove the
    /// reservation is measured from the real row (BUG-028). `None` until the
    /// card has been drawn once.
    pub(crate) footer_rect: Option<egui::Rect>,
}

impl fmt::Debug for SigningUiState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pfx_name = self.pfx_path.as_deref().and_then(Path::file_name);
        let tracker_name = self.tracker_path.as_deref().and_then(Path::file_name);
        formatter
            .debug_struct("SigningUiState")
            .field("open", &self.open)
            .field("tab", &self.tab)
            .field("pfx_path", &pfx_name)
            .field("password", &"<redacted>")
            .field("identity_loaded", &self.identity.is_some())
            .field("subject", &self.subject)
            .field("chain_len", &self.chain_len)
            .field("identity_error", &self.identity_error)
            .field("reason", &self.reason)
            .field("location", &self.location)
            .field("page", &self.page)
            .field("appearance", &self.appearance)
            .field("signatures", &self.signatures)
            .field("progress", &self.progress)
            .field("error", &self.error)
            .field("verification_tab", &self.verification_tab)
            .field("verification_error", &self.verification_error)
            .field("request_recipient", &self.request_recipient)
            .field("request_subject", &self.request_subject)
            .field("request_message", &self.request_message)
            .field("tracker_loaded", &self.tracker.is_some())
            .field("tracker_path", &tracker_name)
            .field("tracker_error", &self.tracker_error)
            .field("unclear_returns", &self.unclear_returns)
            .field("focus_request", &self.focus_request)
            .finish_non_exhaustive()
    }
}

/// What checking one document's signature found, until that document changes.
#[derive(Clone)]
struct SignatureReadout {
    /// The checked signature, or `None` when it could not be read.
    verification: Option<SignatureVerification>,
    /// Why it could not be read.
    error: Option<String>,
    /// See [`SigningUiState::signed_page`].
    page: Option<usize>,
    /// See [`SigningUiState::signed_text`].
    text: String,
    /// The document state that was checked; any edit moves it on.
    revision: u64,
}

/// One signature request assembled from the card's fields.
struct SignatureRequest<'a> {
    /// Zero-based page that receives the signature.
    page: usize,
    /// Typed appearance text drawn as a note.
    appearance: &'a str,
    /// Comment author for the appearance note.
    author: &'a str,
    /// Non-empty `/Reason` value.
    reason: &'a str,
    /// Non-empty `/Location` value.
    location: &'a str,
    /// Unique AcroForm signature field name.
    field_name: &'a str,
    /// Unique `/NM` identifier for the appearance note.
    note_id: &'a str,
}

/// Which step of the signing flow failed.
enum SignFailure {
    /// The appearance or its session edit failed, so nothing was signed.
    Appearance(String),
    /// The certificate signature itself failed.
    Signature(String),
    /// The signature was written, but its own bytes did not verify.
    Verification(String),
}

impl SignFailure {
    /// User-facing message for the card.
    fn message(self) -> String {
        match self {
            Self::Appearance(message) | Self::Signature(message) | Self::Verification(message) => {
                message
            }
        }
    }
}

impl PdfxiApp {
    /// Handle [`AppCommand::Sign`] from the Sign card's own Sign button or a
    /// `--tool=sign` deep link.
    ///
    /// Closed, the command opens the card; already open, it starts the signed
    /// flow that the card's own Sign button drives, so the keyboard path, the
    /// button and the deep link stay identical. The top-bar tile does **not**
    /// dispatch this command (BUG-017): it is a navigation entry point and
    /// dispatches [`AppCommand::RequestSignature`] like the Tools row, so a
    /// click on it can never sign with a loaded certificate.
    pub(crate) fn handle_sign_command(&mut self) {
        if self.signing.open {
            self.start_signing();
        } else {
            self.open_sign_dialog();
        }
    }

    /// Handle [`AppCommand::RequestSignature`] from the tools panel or a
    /// `--tool=request-signature` deep link.
    ///
    /// The request form lives in the Sign card, so the command opens that card
    /// and points at the recipient field. When the card is already open the
    /// status line repeats the next step instead of sending: sending is the
    /// card's explicit "Send request" button and never a side effect of a
    /// navigation command.
    pub(crate) fn handle_request_signature_command(&mut self) {
        if self.signing.open {
            // T-0454: the card can already be open (for example after the Sign
            // action or a previous request) while the request form is below the
            // fold and unfocused. Repeat the one-shot scroll-and-focus request
            // so the command always points at Recipient email.
            self.signing.focus_request = true;
            self.status = "Signature request: type the recipient, then Send request".to_owned();
        } else {
            self.open_sign_dialog();
            if self.signing.open {
                // BUG-035: the request form sits below the identity, options and
                // appearance controls, so the status line's "type the recipient"
                // used to name a field the user could not see. The next card
                // frame scrolls the body to the request section and focuses the
                // recipient field. The Sign action does not set this flag: it
                // opens the card at the identity controls.
                self.signing.focus_request = true;
                self.status = "Signature request: type the recipient".to_owned();
            }
        }
    }

    /// Open the Sign card for the active document.
    ///
    /// The card is capability-gated and needs an open document, exactly like
    /// every other authoring surface: when either is missing the status line
    /// says why and no window opens.
    pub(crate) fn open_sign_dialog(&mut self) {
        if !self.capabilities.contains(Capability::Signing) {
            self.status = "Signing is not enabled in this build".to_owned();
            return;
        }
        let Some(id) = self.state.active_tab_id() else {
            self.status = "Open a document before signing".to_owned();
            return;
        };
        if self.read_only_tabs.contains(&id) {
            self.status = "The document permissions do not allow changes".to_owned();
            return;
        }
        self.signing.open = true;
        self.signing.tab = Some(id);
        self.load_sign_request_tracker();
        self.signing.error = None;
        self.signing.page = self.state.active_tab().map_or(0, |tab| tab.current_page());
        if self.signing.appearance.trim().is_empty() {
            let who = self
                .signing
                .subject
                .clone()
                .unwrap_or_else(|| self.settings.display_name.clone());
            self.signing.appearance = format!("Digitally signed by {who}");
        }
        self.status = if self.signing.subject.is_some() {
            "Sign: identity loaded".to_owned()
        } else {
            "Sign: choose a PFX identity".to_owned()
        };
    }

    /// Whether the Sign card is open.
    #[must_use]
    pub fn sign_dialog_open(&self) -> bool {
        self.signing.open
    }

    /// The signer subject shown by the card, once an identity is loaded.
    #[must_use]
    pub fn sign_signer_subject(&self) -> Option<&str> {
        self.signing.subject.as_deref()
    }

    /// Whether the card's Sign action is enabled.
    ///
    /// An imported identity and an active writable document are both required,
    /// and no worker may already be running for the card.
    #[must_use]
    pub fn signing_ready(&self) -> bool {
        let Some(id) = self.state.active_tab_id() else {
            return false;
        };
        self.signing.open
            && self.signing.identity.is_some()
            && self.signing.progress.is_none()
            && self.signing.tab == Some(id)
            && !self.read_only_tabs.contains(&id)
    }

    /// Whether the card can import the chosen container.
    #[must_use]
    pub fn signing_can_load(&self) -> bool {
        self.signing.pfx_path.is_some()
            && !self.signing.password.is_empty()
            && self.signing.progress.is_none()
    }

    /// Load the durable signature-request tracker once.
    pub(crate) fn load_sign_request_tracker(&mut self) {
        if self.signing.tracker.is_some() {
            return;
        }
        let path = self
            .signing
            .tracker_path
            .clone()
            .unwrap_or_else(SignRequestTracker::tracker_path);
        self.signing.tracker_path = Some(path.clone());
        self.signing.tracker = Some(SignRequestTracker::load(path));
        self.signing.tracker_error = None;
    }

    /// Send the assembled signature request through the platform mail client.
    pub(crate) fn send_signature_request(&mut self) {
        let _ = self.send_signature_request_with(open_mailto);
    }

    /// Match the signed document that was just opened to a pending request.
    ///
    /// Only an intact signature counts. One certain match is marked signed;
    /// anything unclear is left pending for the user to confirm (BUG-160).
    pub(crate) fn mark_returned_signature(&mut self, document: &Path, signer: Option<&str>) {
        self.signing.unclear_returns.clear();
        self.signing.unclear_tab = None;
        let intact =
            self.signing.verification.as_ref().is_some_and(|found| {
                found.status() == SignatureStatus::Valid && found.bytes_match()
            });
        let (true, Some(signer), Some(id)) = (intact, signer, self.signing.verification_tab) else {
            return;
        };
        self.load_sign_request_tracker();
        let (Some(tracker), Some(session)) = (&self.signing.tracker, self.sessions.get(&id)) else {
            return;
        };
        let outcome = tracker.match_return(document, session.bytes(), signer);
        let name = document.file_name().map_or_else(
            || document.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        match outcome {
            ReturnMatch::None => {}
            ReturnMatch::Request(request) => {
                if self.confirm_signed_request(request) {
                    self.notify_real_event("Signed copy returned", &name);
                }
            }
            ReturnMatch::Unclear(requests) => {
                self.signing.unclear_returns = requests;
                self.signing.unclear_tab = Some(id);
                self.notify_real_event("Signed copy needs matching", &name);
            }
        }
    }

    /// Mark one request signed and save it; report and undo a failed save.
    pub(crate) fn confirm_signed_request(&mut self, id: u64) -> bool {
        let Some(tracker) = self.signing.tracker.as_mut() else {
            return false;
        };
        if !tracker.mark_signed(id) {
            return false;
        }
        if let Err(error) = tracker.save() {
            tracker.mark_pending(id);
            self.request_error(&format!("Could not save the signature requests: {error}"));
            return false;
        }
        self.signing.tracker_error = None;
        self.signing.unclear_returns.clear();
        self.status = "Signature request marked signed".to_owned();
        true
    }

    /// Testable request flow: `launch` stands in for the mail client.
    ///
    /// A request is recorded only after the launcher accepts the `mailto:` URL,
    /// so every listed request means "handed to the mail client".
    fn send_signature_request_with<F>(&mut self, launch: F) -> Result<(), String>
    where
        F: FnOnce(&str) -> std::io::Result<()>,
    {
        let Some(id) = self.state.active_tab_id() else {
            return Err(self.request_error("Open a document before requesting a signature"));
        };
        let Some(document) = self
            .sessions
            .get(&id)
            .and_then(|session| session.path().map(std::path::Path::to_path_buf))
        else {
            return Err(self.request_error("Save the document before requesting a signature"));
        };
        let recipient = self.signing.request_recipient.trim().to_owned();
        let Some(address) = mail_address(&recipient) else {
            return Err(self.request_error(
                "Type one email address, for example ada@example.com or Ada <ada@example.com>",
            ));
        };
        let document_name = document.file_name().map_or_else(
            || document.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let subject = if self.signing.request_subject.trim().is_empty() {
            format!("Signature requested: {document_name}")
        } else {
            self.signing.request_subject.trim().to_owned()
        };
        let message = if self.signing.request_message.trim().is_empty() {
            format!("Please sign {document_name} and return the signed copy as a reply.")
        } else {
            self.signing.request_message.trim().to_owned()
        };
        let body = format!(
            "{message}\n\nDocument: {document_name}\nReturn the signed copy by replying with the signed PDF attached."
        );
        // The user attaches the saved file, so fingerprint that, not the tab.
        let sent = std::fs::read(&document)
            .map(|bytes| SentFile::new(&bytes))
            .map_err(|error| {
                self.request_error(&format!("Could not read {document_name}: {error}"))
            })?;
        let url = request_mailto_url(address, &subject, &body);
        if url.len() > MAX_MAILTO_CHARS {
            return Err(self.request_error(
                "The message is too long for the mail program. Shorten it and try again",
            ));
        }
        if let Err(error) = launch(&url) {
            return Err(self.request_error(&format!("Could not open the mail client: {error}")));
        }
        self.load_sign_request_tracker();
        let save_result = self.signing.tracker.as_mut().map(|tracker| {
            tracker.record(document, &recipient, &subject, now_unix(), Some(sent));
            tracker.save()
        });
        match save_result {
            Some(Ok(())) => {}
            Some(Err(error)) => {
                return Err(
                    self.request_error(&format!("Could not save the signature requests: {error}"))
                );
            }
            None => {
                return Err(self.request_error("The signature-request tracker is unavailable"));
            }
        }
        self.signing.request_message.clear();
        self.signing.tracker_error = None;
        self.status = format!("Signature request recorded for {recipient}");
        self.notify_real_event("Signature requested", &recipient);
        Ok(())
    }

    /// Store and return a typed request error.
    fn request_error(&mut self, message: &str) -> String {
        self.signing.tracker_error = Some(message.to_owned());
        message.to_owned()
    }

    /// Whether a valid, whole-file signature covers the active document.
    ///
    /// This is the only condition that may show the E-signed badge: the result
    /// must belong to the active tab, the digest must match, the signature must
    /// cover the whole file, and no revision may have been appended after
    /// signing. Chain trust is reported separately and never turns an
    /// unverified identity into a trusted one.
    #[must_use]
    pub(crate) fn signature_badge_visible(&self) -> bool {
        // Both the card's tab and the readout's tab must be the active one: a
        // reopened card on another tab must not inherit the previous result.
        if self.signing.tab != self.state.active_tab_id() || !self.verification_is_for_active_tab()
        {
            return false;
        }
        self.signing
            .verification
            .as_ref()
            .is_some_and(|verification| {
                badge_visible_for(
                    verification.status(),
                    verification.bytes_match(),
                    verification.covers_entire_file(),
                    verification.appended_after_signature(),
                )
            })
    }

    /// Whether the stored verification readout belongs to the active document.
    ///
    /// Switching tabs must not show one document's signer under another one.
    #[must_use]
    fn verification_is_for_active_tab(&self) -> bool {
        self.signing.verification_tab.is_some()
            && self.signing.verification_tab == self.state.active_tab_id()
    }

    /// Check the newly opened document's signature once, when it binds.
    ///
    /// An unsigned document clears the readout and reports nothing: the
    /// library's `SignatureNotFound` is the normal case, not an error. Any
    /// other failure (malformed `/ByteRange`, DER/CMS, unsupported algorithm)
    /// is kept for that tab so the panel can show it. This runs only on open;
    /// [`Self::after_session_edit`] clears the readout after an edit.
    pub(crate) fn verify_signature_on_open(&mut self, id: crate::TabId) {
        let Some(session) = self.sessions.get(&id) else {
            return;
        };
        let revision = session.revision_id();
        let readout = match verify_signature(session.bytes()) {
            Ok(verification) => {
                // The page and the text come from the field that holds this
                // signature, never from a guess (BUG-156).
                let field = verified_field(session.document(), verification.byte_range());
                let text = field
                    .as_ref()
                    .and_then(|(page, name)| signed_note_text(session.document(), *page, name))
                    .unwrap_or_else(|| {
                        format!("Digitally signed by {}", verification.signer_subject())
                    });
                Some(SignatureReadout {
                    verification: Some(verification),
                    error: None,
                    page: field.map(|(page, _)| page),
                    text,
                    revision,
                })
            }
            Err(pdfxi_security::SecurityError::SignatureNotFound) => None,
            Err(error) => Some(SignatureReadout {
                verification: None,
                error: Some(error.to_string()),
                page: None,
                text: String::new(),
                revision,
            }),
        };
        if let Some(page) = readout.as_ref().and_then(|readout| readout.page) {
            self.pending_signature_scroll = Some(page);
        }
        self.keep_signature_readout(id, readout);
    }

    /// Store what is known about the signature of `id` and show it.
    fn keep_signature_readout(&mut self, id: crate::TabId, readout: Option<SignatureReadout>) {
        match readout {
            Some(readout) => self.signing.readouts.insert(id, readout),
            None => self.signing.readouts.remove(&id),
        };
        self.show_signature_readout();
    }

    /// Show the active document's readout again when an edit of another tab
    /// cleared it. Costs nothing while the readout is shown or there is none.
    pub(crate) fn refresh_signature_readout(&mut self) {
        let active = self.state.active_tab_id();
        if self.signing.verification.is_none()
            && self.signing.verification_error.is_none()
            && active.is_some_and(|id| self.signing.readouts.contains_key(&id))
        {
            self.show_signature_readout();
        }
    }

    /// The state of an open document, for a readout made just now.
    fn document_revision(&self, id: crate::TabId) -> u64 {
        self.sessions
            .get(&id)
            .map_or(0, DocumentSession::revision_id)
    }

    /// Show the active document's own readout, or none (BUG-184).
    fn show_signature_readout(&mut self) {
        // An edit moves the revision on, so its readout is out of date.
        let sessions = &self.sessions;
        self.signing.readouts.retain(|id, readout| {
            sessions
                .get(id)
                .is_some_and(|session| session.revision_id() == readout.revision)
        });
        let active = self.state.active_tab_id();
        let readout = active.and_then(|id| self.signing.readouts.get(&id).cloned());
        if readout.is_some() {
            self.signing.tab = active;
        }
        self.signing.verification_tab = readout.as_ref().and(active);
        let readout = readout.unwrap_or(SignatureReadout {
            verification: None,
            error: None,
            page: None,
            text: String::new(),
            revision: 0,
        });
        self.signing.verification = readout.verification;
        self.signing.verification_error = readout.error;
        self.signing.signed_page = readout.page;
        self.signing.signed_text = readout.text;
    }

    /// Open the app's file dialog and remember the chosen PKCS#12 container.
    ///
    /// The file is only imported after the user asks to load the identity, so
    /// a cancelled picker changes nothing but the status line.
    pub(crate) fn choose_signing_identity(&mut self) {
        let chosen = rfd::FileDialog::new()
            .set_title("Choose signing identity")
            .add_filter("PKCS#12 container", &["pfx", "p12"])
            .pick_file();
        if let Some(path) = chosen {
            self.signing.pfx_path = Some(path);
            self.signing.identity = None;
            self.signing.subject = None;
            self.signing.chain_len = 0;
            self.signing.identity_error = None;
            self.signing.error = None;
            self.status = "Sign: enter the container password".to_owned();
        }
    }

    /// Import the chosen PKCS#12 container with the typed password.
    ///
    /// The file is read and parsed on the UI thread, which is small for a PFX.
    /// On success the password is cleared immediately and only the imported
    /// identity stays in memory.
    pub(crate) fn load_signing_identity(&mut self) {
        let Some(path) = self.signing.pfx_path.clone() else {
            self.signing.identity_error = Some("Choose a PKCS#12 container first.".to_owned());
            return;
        };
        let password = self.signing.password.clone();
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.signing.identity = None;
                self.signing.subject = None;
                self.signing.identity_error =
                    Some(format!("Cannot read {}: {error}", path.display()));
                return;
            }
        };
        match SigningIdentity::from_pfx(&bytes, &password) {
            Ok(identity) => {
                self.signing.subject = Some(identity.signer_subject());
                self.signing.chain_len = identity.chain_len();
                self.signing.identity = Some(identity);
                self.signing.password.clear();
                self.signing.identity_error = None;
                self.signing.error = None;
                self.status = format!(
                    "Sign: identity loaded ({} certificate(s))",
                    self.signing.chain_len
                );
            }
            Err(error) => {
                self.signing.identity = None;
                self.signing.subject = None;
                self.signing.chain_len = 0;
                self.signing.identity_error = Some(error.to_string());
                self.status = "Sign: the identity could not be loaded".to_owned();
            }
        }
    }

    /// Close the Sign card. The loaded identity and verification result are
    /// kept so reopening the card is cheap and history is visible.
    pub(crate) fn close_sign_dialog(&mut self) {
        self.signing.open = false;
        self.signing.password.clear();
        self.signing.progress = None;
    }

    /// Close the Sign card and drop the fields that describe the old document.
    ///
    /// The password, messages, page and appearance text belong to the file that
    /// was showing; leaving the card open could show the old signer under a new
    /// document and a request form would send the new file's name with the old
    /// message. The imported PKCS#12 identity, subject, chain and container path
    /// are app-wide by design and survive, so switching files never makes the
    /// user import the container again. The readout of the document that is
    /// showing now takes the place of the old one.
    pub(crate) fn reset_signing_card_for_document_change(&mut self) {
        self.signing.open = false;
        self.signing.page = 0;
        self.signing.appearance.clear();
        self.show_signature_readout();
        self.signing.password.clear();
        self.signing.reason.clear();
        self.signing.location.clear();
        self.signing.request_recipient.clear();
        self.signing.request_subject.clear();
        self.signing.request_message.clear();
        self.signing.error = None;
        self.signing.identity_error = None;
        self.signing.progress = None;
        self.signing.focus_request = false;
        self.signing.window_rect = None;
        self.signing.scroll_clip_rect = None;
        self.signing.footer_rect = None;
    }

    /// The next free `Signature-N` sequence for the session's document.
    ///
    /// A reopened signed PDF already carries `Signature-1`, so the counter is
    /// seeded from its `/AcroForm /Fields` signature entries instead of from
    /// this run's own count. A damaged AcroForm falls back to the run counter:
    /// the signature attempt will then report the library's own error.
    fn next_signature_sequence(&self, id: crate::TabId) -> usize {
        let start = self.signing.signatures.saturating_add(1);
        let Some(session) = self.sessions.get(&id) else {
            return start;
        };
        let Ok(model) = read_acroform(session.document()) else {
            return start;
        };
        let existing: Vec<&str> = model
            .fields()
            .iter()
            .filter(|field| field.kind == FormFieldKind::Signature)
            .map(|field| field.name.as_str())
            .collect();
        next_free_signature_sequence(&existing, start)
    }

    /// Draw the green E-signed chip above the typed signature note.
    ///
    /// This is a label, not a control, and it disappears as soon as the badge
    /// predicate is false (stale readout, another tab, modified bytes). The
    /// chip is placed with the same page-to-screen transform as the annotation
    /// and find overlays.
    pub(crate) fn signature_badge_ui(
        &self,
        ui: &egui::Ui,
        layout: &crate::canvas::CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
    ) {
        if !self.signature_badge_visible() {
            return;
        }
        let Some(page) = self.signing.signed_page else {
            return;
        };
        let Some(geometry) = layout.page(page) else {
            return;
        };
        let width_pt = geometry.width_pt;
        let height_pt = self
            .page_sizes
            .get(page)
            .map_or(geometry.height_pt, |size| size.height_pt);
        let block = self.signature_block_on_page(page, width_pt, height_pt);
        let chip = signature_chip_local(block);
        let to_screen = |local: crate::canvas::CanvasRect| {
            layout.page_rect_to_canvas(page, local).map(|mapped| {
                egui::Rect::from_min_size(
                    egui::pos2(
                        origin.x + mapped.x - self.scroll_x + pad_x,
                        origin.y + mapped.y - self.scroll_y,
                    ),
                    egui::vec2(mapped.width, mapped.height),
                )
            })
        };
        let (Some(block_rect), Some(chip_rect)) = (to_screen(block), to_screen(chip)) else {
            return;
        };
        let page_rect = egui::Rect::from_min_size(
            egui::pos2(
                origin.x + geometry.rect.x - self.scroll_x + pad_x,
                origin.y + geometry.rect.y - self.scroll_y,
            ),
            egui::vec2(geometry.rect.width, geometry.rect.height),
        );
        let clip = ui.clip_rect().intersect(page_rect);
        if !clip.is_positive() {
            return;
        }
        let painter = ui.painter().with_clip_rect(clip);
        let surface = ui.visuals().extreme_bg_color;
        let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let text = ui.visuals().text_color();
        painter.rect_filled(block_rect, radii::corner(radii::R2), surface);
        painter.rect_stroke(
            block_rect,
            radii::corner(radii::R2),
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
        let appearance = self.signing.signed_text.trim().to_owned();
        let (signer, when) = self.signing.verification.as_ref().map_or_else(
            || (self.settings.display_name.clone(), "unknown".to_owned()),
            |verification| {
                (
                    verification.signer_subject().to_owned(),
                    signing_time_label(verification.signing_time_unix()),
                )
            },
        );
        // The block is sized in page points, so its scale on screen is the
        // block's width over its nominal width. Text and insets follow it and
        // are clipped to the block, so a low zoom can never spill a fixed-size
        // font outside the box (BUG-046).
        let scale = (block_rect.width() / SIGNATURE_BLOCK_WIDTH_PT).clamp(0.0, 1.5);
        let (title_font, detail_font) = signature_block_fonts(scale);
        let text_painter = ui.painter().with_clip_rect(block_rect.intersect(clip));
        text_painter.text(
            block_rect.left_top() + egui::vec2(8.0 * scale, 7.0 * scale),
            egui::Align2::LEFT_TOP,
            truncate_label(&appearance, 36),
            TypeRole::Title.font_id_sized_in(ui, title_font),
            text,
        );
        text_painter.text(
            block_rect.left_top() + egui::vec2(8.0 * scale, 28.0 * scale),
            egui::Align2::LEFT_TOP,
            truncate_label(&format!("{signer} - {when}"), 40),
            TypeRole::Caption.font_id_sized_in(ui, detail_font),
            text,
        );
        // The check mark is a vector path: the bundled font has no `✓`, so a
        // text glyph painted an empty square (BUG-046).
        let chip_painter = ui.painter().with_clip_rect(chip_rect.intersect(clip));
        chip_painter.rect_filled(
            chip_rect,
            radii::corner(radii::R1),
            egui::Color32::from_rgb(0x1f, 0x7a, 0x3d),
        );
        let chip_scale = (chip_rect.height() / SIGNATURE_CHIP_HEIGHT_PT).clamp(0.0, 1.5);
        let check_side = (chip_rect.height() * 0.72).clamp(3.0, 13.0);
        let check_rect = egui::Rect::from_min_size(
            egui::pos2(
                chip_rect.left() + check_side * 0.55,
                chip_rect.center().y - check_side / 2.0,
            ),
            egui::vec2(check_side, check_side),
        );
        icon(&chip_painter, check_rect, Icon::Check, egui::Color32::WHITE);
        if chip_rect.width() > check_rect.width() + 24.0 {
            chip_painter.text(
                egui::pos2(check_rect.right() + 3.0, chip_rect.center().y),
                egui::Align2::LEFT_CENTER,
                "E-signed",
                TypeRole::Micro.font_id_sized_in(ui, (11.0 * chip_scale).clamp(5.0, 12.0)),
                egui::Color32::WHITE,
            );
        }
    }

    /// The signature block for `page`, moved clear of the typed note's icon.
    ///
    /// The signing flow anchors the `/Text` appearance note in the same corner
    /// as the block, and a page whose displayed frame puts them on top of each
    /// other (an unusual CropBox or a rotated page) would hide the icon under
    /// the block. The block is shifted inside the page instead (BUG-046).
    fn signature_block_on_page(
        &self,
        page: usize,
        width_pt: f32,
        height_pt: f32,
    ) -> crate::canvas::CanvasRect {
        let block = signature_block_local(width_pt, height_pt);
        match self.signature_note_local_rect(page) {
            Some(note) => signature_block_clear_of(block, note, width_pt, height_pt),
            None => block,
        }
    }

    /// The typed appearance note's page-local rectangle, when it is listed.
    fn signature_note_local_rect(&self, page: usize) -> Option<crate::canvas::CanvasRect> {
        let entry = self.comments.entries.iter().find(|entry| {
            entry.page == page
                && entry.view.subtype == pdfxi_edit::AnnotationSubtype::Text
                && entry.view.id.starts_with(SIGNATURE_NOTE_PREFIX)
        })?;
        self.page_pdf_rect_to_local(page, entry.view.rect)
    }

    /// Whether a note's canvas comment label must stay hidden.
    ///
    /// The signature block is painted over the signature note's corner, so the
    /// note's opaque label chip would cover the block. The note icon itself
    /// still shows and the block still names the signer (BUG-046).
    pub(crate) fn signature_note_hides_comment_label(
        &self,
        entry: &super::comments::AnnotationEntry,
    ) -> bool {
        entry.view.subtype == pdfxi_edit::AnnotationSubtype::Text
            && entry.view.id.starts_with(SIGNATURE_NOTE_PREFIX)
            && self.signature_badge_visible()
    }

    /// Scroll offset that brings the signature block fully into the viewport.
    pub(crate) fn signature_scroll_target(
        &self,
        layout: &crate::canvas::CanvasLayout,
        page: usize,
        viewport_height: f32,
    ) -> f32 {
        let Some(geometry) = layout.page(page) else {
            return 0.0;
        };
        let block = self.signature_block_on_page(page, geometry.width_pt, geometry.height_pt);
        let Some(mapped) = layout.page_rect_to_canvas(page, block) else {
            return 0.0;
        };
        layout
            .clamp_scroll(0.0, mapped.y + mapped.height + 24.0 - viewport_height)
            .y
    }

    /// Draw the typed appearance, sign the document and verify the result.
    ///
    /// The appearance is a `/Text` note so it is visible in every viewer, then
    /// [`pdfxi_document::DocumentSession::sign`] appends the certificate
    /// signature as one incremental revision. Both steps are synchronous: the
    /// measured signing call is short enough that a worker thread would only
    /// add a Stop button the user can never click.
    pub(crate) fn start_signing(&mut self) {
        if !self.signing_ready() {
            self.signing.error =
                Some("Choose a PFX identity and load it before signing.".to_owned());
            return;
        }
        let Some(id) = self.state.active_tab_id() else {
            self.signing.error = Some("Open a document before signing.".to_owned());
            return;
        };
        let Some(identity) = self.signing.identity.take() else {
            self.signing.error = Some("Load a PFX identity before signing.".to_owned());
            return;
        };
        let page = self.signing.page;
        let appearance = if self.signing.appearance.trim().is_empty() {
            format!("Digitally signed by {}", self.settings.display_name)
        } else {
            self.signing.appearance.trim().to_owned()
        };
        let author = self.settings.display_name.clone();
        let reason = non_empty(&self.signing.reason, "Digitally signed");
        let location = non_empty(&self.signing.location, "PDFXI");
        let sequence = self.next_signature_sequence(id);
        let field_name = format!("Signature-{sequence}");
        let note_id = format!("pdfxi-signature-{sequence}");

        let outcome = self.sign_document(
            id,
            &identity,
            &SignatureRequest {
                page,
                appearance: &appearance,
                author: &author,
                reason: &reason,
                location: &location,
                field_name: &field_name,
                note_id: &note_id,
            },
        );
        // The identity is kept in memory so a second signature does not need
        // the container again.
        self.signing.identity = Some(identity);
        match outcome {
            Ok(verification) => {
                // Refresh the tab first: the post-edit hook drops a stale
                // readout, and this signature's own result must survive it.
                self.after_session_edit(id);
                self.signing.signatures = sequence;
                self.keep_signature_readout(
                    id,
                    Some(SignatureReadout {
                        verification: Some(verification),
                        error: None,
                        page: Some(page),
                        text: appearance,
                        revision: self.document_revision(id),
                    }),
                );
                self.signing.error = None;
                self.signing.progress = None;
                self.status = format!("Signed page {} as {field_name}", page.saturating_add(1));
            }
            Err(SignFailure::Verification(message)) => {
                // The signature is in the document even though this build
                // could not verify it, so keep the field sequence and report
                // the verification failure separately.
                self.after_session_edit(id);
                self.signing.signatures = sequence;
                self.signing.progress = None;
                self.signing.error = None;
                self.keep_signature_readout(
                    id,
                    Some(SignatureReadout {
                        verification: None,
                        error: Some(message),
                        page: None,
                        text: String::new(),
                        revision: self.document_revision(id),
                    }),
                );
                self.status = "Sign: the signature was written but did not verify".to_owned();
            }
            Err(failure) => {
                // The appearance may already be one committed revision even
                // when the signature itself failed, so refresh the tab too.
                self.after_session_edit(id);
                self.signing.progress = None;
                self.signing.error = Some(failure.message());
                self.status = "Sign: the signature was not written".to_owned();
            }
        }
    }

    /// Add the appearance and sign one session, then verify its signed bytes.
    ///
    /// The annotation library error is not convertible to
    /// [`pdfxi_document::SessionError`], so the appearance is drawn on a clone
    /// and committed as one session edit, exactly like the comments flow.
    fn sign_document(
        &mut self,
        id: crate::TabId,
        identity: &SigningIdentity,
        request: &SignatureRequest<'_>,
    ) -> Result<SignatureVerification, SignFailure> {
        let page = request.page;
        let session = self.sessions.get_mut(&id).ok_or_else(|| {
            SignFailure::Appearance("The document has no open session".to_owned())
        })?;
        let media_box = session
            .document()
            .page(page)
            .map_err(|error| SignFailure::Appearance(error.to_string()))?
            .media_box;
        let mut candidate = session.document().clone();
        // Bottom-right corner, inset by a margin, so the note is visible on
        // every page and does not sit under the page content's first line.
        let note_x = (media_box.right - 24.0 - 36.0).max(media_box.left);
        let note_y = (media_box.bottom + 36.0).max(media_box.bottom);
        add_text_note(
            &mut candidate,
            page,
            Point::new(note_x as f32, note_y as f32),
            request.appearance,
            request.author,
            request.note_id,
        )
        .map_err(|error| SignFailure::Appearance(error.to_string()))?;
        session
            .edit(|document| {
                *document = candidate;
                Ok(())
            })
            .map_err(|error| SignFailure::Appearance(error.to_string()))?;
        let options = SignOptions {
            page_index: page,
            field_name: request.field_name.to_owned(),
            reason: Some(request.reason.to_owned()),
            location: Some(request.location.to_owned()),
            ..SignOptions::default()
        };
        session
            .sign(identity, &options)
            .map_err(|error| SignFailure::Signature(error.to_string()))?;
        verify_signature(session.bytes())
            .map_err(|error| SignFailure::Verification(error.to_string()))
    }

    /// Lock certificate-signature notes that an older build left unlocked.
    ///
    /// Notes written by this build carry `/F` Locked from creation, but a
    /// `pdfxi-signature-N` Text note written by an older build has no such flag
    /// and stays movable (BUG-022/TASK-037). Rewriting the signed bytes to add
    /// the flag would append a revision after the signature and clear the
    /// E-signed badge, so the shell refuses the edit in memory instead: the
    /// annotation view is marked immutable, which is what the drag and Delete
    /// paths consult. [`Self::signing_dialog_ui`] runs this every frame, so a
    /// later `refresh_annotations` that rebuilds the list from the document
    /// cannot unlock the note again.
    fn lock_legacy_signature_notes(&mut self) {
        for entry in &mut self.comments.entries {
            if entry.view.subtype == pdfxi_edit::AnnotationSubtype::Text
                && entry.view.id.starts_with(SIGNATURE_NOTE_PREFIX)
                && !entry.view.is_immutable()
            {
                entry.view.flags |= ANNOT_FLAG_LOCKED;
            }
        }
    }

    /// Draw the Sign card and the verification panel.
    pub(crate) fn signing_dialog_ui(&mut self, ctx: &egui::Context) {
        // The annotation list is rebuilt from the document on open, tab switch
        // and every edit, and the shell has no other per-frame signing hook.
        // Locking here, before the card's own early return, means an old
        // `pdfxi-signature-` note written without `/F` Locked is refused by the
        // drag and Delete paths on the next frame (BUG-022/TASK-037).
        self.lock_legacy_signature_notes();
        if !self.signing.open {
            return;
        }
        let palette = Palette::for_mode(self.theme);
        // BUG-035: consume the request-focus request exactly once. The card is
        // drawn every frame while it is open, so the scroll target and focus are
        // applied on the first frame after `Request signature` opened it.
        let focus_request = std::mem::take(&mut self.signing.focus_request);
        let mut close = false;
        let mut choose = false;
        let mut load = false;
        let mut sign = false;
        let mut request = false;
        let mut help_identity = false;
        let mut help_request = false;
        let mut confirm_signed = None;
        // The title-bar close button writes `false` here; both it and the
        // bottom Close button leave through the same deferred `close` flag, so
        // the card never closes in the middle of its own layout pass.
        let mut visible = true;
        let page_count = self
            .state
            .active_tab()
            .map_or(1, |tab| tab.page_count().max(1));
        // BUG-015: the whole card is taller than a 1600x1000 window, so the
        // scrolling body is bounded by the screen and the Close row is pinned
        // below it. The window title bar (with its close button), the heading
        // and the one-line purpose stay outside the scroll area, so they are
        // always visible.
        //
        // BUG-026: the bound is the painted frame, so the window furniture
        // egui draws around the content (title bar, frame margins, separator)
        // is subtracted explicitly. Without it the 150% window (about
        // 1067x667 points) let the title bar hang below the client rect.
        let window_chrome = sign_card_window_chrome(ctx);
        // A `ScrollArea` can only use the height the window already offers, and
        // an auto-sized window offers only its previous content height. The
        // default height below breaks that feedback loop in practice, and the
        // maximum is the hard bound: the card can never open taller than this.
        // BUG-071: the bound is the page rect, not the whole client, so the
        // card cannot open over the title bar or bottom bar.
        let page = super::widgets::page_card_area(ctx);
        let card_height = sign_card_height(page.height(), window_chrome);
        let mut scroll_clip_rect = None;
        let mut footer_rect = None;
        let window = egui::Window::new("Sign")
            .open(&mut visible)
            .collapsible(false)
            .resizable(true)
            .default_width(430.0_f32.min(super::widgets::card_window_width(page)))
            .default_height(card_height)
            .max_height(card_height)
            .max_width(super::widgets::card_window_width(page))
            // BUG-071: centre in the page, not the whole window.
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(super::widgets::page_center(ctx))
            .constrain_to(page);
        let window = window.show(ctx, |ui| {
            ui.set_max_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            // At the 800x400 minimum the card keeps only its scrolling body and
            // its pinned Sign/Close row: the heading and the long explanation
            // are reference material, not controls, and would push the row out.
            if page.height() >= 260.0 {
                ui.heading("Certificate signature");
                ui.label(
                    egui::RichText::new(
                        "Choose a PKCS#12 identity, set the appearance text, then sign. \
                             The signature is written as an incremental revision.",
                    )
                    .font(TypeRole::Caption.font_id_in(ui))
                    .color(ui.visuals().weak_text_color()),
                );
                ui.separator();
            }

            // BUG-028: the pinned footer is reserved from its own row, not
            // from a fixed chrome constant. The height is composed from the
            // live style and fonts (the gaps, the separator and the Close
            // button), and `available_height` is the room the capped window
            // really offers below the header. The body therefore ends a
            // whole inset above the separator instead of running into it.
            let footer_height = sign_card_footer_height(ui.ctx(), ui.style());
            let body_max_height = sign_card_body_height(ui.available_height(), footer_height).min(
                sign_card_body_screen_cap(page.height(), window_chrome, footer_height),
            );

            let body =
                super::widgets::card_scroll("sign-card-body", body_max_height).show(ui, |ui| {
                    super::widgets::shell_tooltip(
                        ui.label("Identity"),
                        ui,
                        "The certificate and private key that sign this document. \
                     They stay on this machine.",
                    );
                    // Long reference paragraph: on the 800x400 page it would be
                    // cut by the short body, so it is shown only when there is
                    // room. The Identity hover text above covers the short case.
                    if page.height() >= 260.0 {
                        ui.label(
                            egui::RichText::new(
                                "PKCS#12 (.pfx/.p12) holds your certificate and private key; \
                             PFX is the common Windows name. Use the file from your \
                             certificate issuer or IT. The container password unlocks \
                             that container.",
                            )
                            .font(TypeRole::Caption.font_id_in(ui))
                            .color(ui.visuals().weak_text_color()),
                        );
                    }
                    let path_label = self.signing.pfx_path.as_ref().map_or_else(
                        || "No PKCS#12 container chosen".to_owned(),
                        |path| path.display().to_string(),
                    );
                    ui.label(path_label);
                    if super::widgets::shell_tooltip(
                        super::widgets::shell_button(
                            ui,
                            palette,
                            "Choose PFX...",
                            crate::design::ButtonKind::Normal,
                        ),
                        ui,
                        "Open a PKCS#12 file (.pfx or .p12) from your certificate issuer or IT",
                    )
                    .clicked()
                    {
                        choose = true;
                    }
                    explained_field(
                        ui,
                        "Container password",
                        "Unlocks the PKCS#12 container. It is cleared after the identity \
                     loads and is never saved.",
                        text_box(&mut self.signing.password).password(true),
                    );
                    match &self.signing.subject {
                        Some(subject) => {
                            ui.label(format!("Signer: {subject}"));
                            ui.label(format!(
                                "Certificate chain: {} certificate(s)",
                                self.signing.chain_len
                            ));
                        }
                        None => {
                            ui.label("Signer: identity not loaded");
                        }
                    };
                    let can_load = self.signing_can_load();
                    let load_button = ui
                        .add_enabled_ui(can_load, |ui| {
                            super::widgets::shell_button(
                                ui,
                                palette,
                                "Load identity",
                                crate::design::ButtonKind::Normal,
                            )
                        })
                        .inner;
                    if load_button
                        .on_disabled_hover_text(crate::ui::shell::widgets::tooltip_text(
                            ui,
                            "Choose a PFX file and type its password first",
                        ))
                        .clicked()
                    {
                        load = true;
                    }
                    if let Some(error) = &self.signing.identity_error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    if super::widgets::shell_button(
                        ui,
                        palette,
                        "Certificate identity help",
                        crate::design::ButtonKind::Normal,
                    )
                    .clicked()
                    {
                        help_identity = true;
                    }
                    if let Some(progress) = &self.signing.progress {
                        ui.label(progress);
                    }

                    ui.separator();
                    ui.label("Signature options");
                    explained_field(
                        ui,
                        "Reason",
                        "Why you signed. Optional.",
                        text_box(&mut self.signing.reason).hint_text("Optional"),
                    );
                    explained_field(
                        ui,
                        "Location",
                        "Where you signed. Optional.",
                        text_box(&mut self.signing.location).hint_text("Optional"),
                    );
                    ui.horizontal(|ui| {
                        ui.label("Page");
                        let mut page_number = self.signing.page.saturating_add(1);
                        if ui
                            .add(egui::DragValue::new(&mut page_number).range(1..=page_count))
                            .changed()
                        {
                            self.signing.page = page_number.saturating_sub(1);
                        }
                        ui.label(format!("of {page_count}"));
                    });
                    explained_field(
                        ui,
                        "Appearance",
                        "Text drawn on the page where the signature is placed.",
                        text_area(&mut self.signing.appearance)
                            .hint_text("Text drawn on the page")
                            .desired_rows(2),
                    );

                    if let Some(error) = &self.signing.error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    ui.separator();
                    let request_heading = ui.heading("Request signature");
                    let recipient = explained_field(
                        ui,
                        "Recipient email",
                        "The address that receives the request. PDFXI opens your own mail client.",
                        text_box(&mut self.signing.request_recipient).hint_text("name@example.com"),
                    );
                    if focus_request {
                        // BUG-035: the request form is below the identity,
                        // options and appearance controls. Bring the section
                        // heading to the top of the body clip and put the
                        // caret in the field the status names.
                        request_heading.scroll_to_me(Some(egui::Align::Min));
                        recipient.request_focus();
                    }
                    explained_field(
                        ui,
                        "Subject",
                        "Email subject. Optional; blank uses the default subject.",
                        text_box(&mut self.signing.request_subject).hint_text("Optional"),
                    );
                    explained_field(
                        ui,
                        "Message",
                        "Email body. Optional; blank uses the default message.",
                        text_area(&mut self.signing.request_message)
                            .hint_text("Optional")
                            .desired_rows(2),
                    );
                    let can_request = self.signing.request_recipient.contains('@');
                    let request_button = ui
                        .add_enabled_ui(can_request, |ui| {
                            super::widgets::shell_button(
                                ui,
                                palette,
                                "Send request",
                                crate::design::ButtonKind::Normal,
                            )
                        })
                        .inner;
                    if request_button.clicked() {
                        request = true;
                    }
                    if let Some(error) = &self.signing.tracker_error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    if super::widgets::shell_button(
                        ui,
                        palette,
                        "Signature request help",
                        crate::design::ButtonKind::Normal,
                    )
                    .clicked()
                    {
                        help_request = true;
                    }

                    ui.separator();
                    ui.heading("Tracked requests");
                    if let Some(tracker) = &self.signing.tracker {
                        if tracker.all().is_empty() {
                            ui.label("No requests yet.");
                        }
                        let awaiting = tracker.pending().count();
                        if awaiting > 0 {
                            ui.label(format!("{awaiting} awaiting a signed copy"));
                        }
                        let unclear: &[u64] =
                            if self.signing.unclear_tab == self.state.active_tab_id() {
                                &self.signing.unclear_returns
                            } else {
                                &[]
                            };
                        if !unclear.is_empty() {
                            ui.label(
                                "A signed copy is open, but the signer does not match one \
                                 request exactly. Mark the request it answers.",
                            );
                        }
                        for request in tracker.all() {
                            let document = request.document().file_name().map_or_else(
                                || request.document().display().to_string(),
                                |name| name.to_string_lossy().into_owned(),
                            );
                            let status = match request.status() {
                                SignRequestStatus::Pending => "pending",
                                SignRequestStatus::Signed => "signed",
                            };
                            ui.label(format!("{} - {} - {status}", request.recipient(), document));
                            if request.status() == SignRequestStatus::Pending {
                                let label = if unclear.contains(&request.id()) {
                                    "Mark signed (open copy)"
                                } else {
                                    "Mark signed"
                                };
                                let button = super::widgets::shell_small_button(ui, label)
                                    .on_hover_text(super::widgets::tooltip_text(
                                        ui,
                                        "Use this when you have checked the signed copy yourself",
                                    ));
                                if button.clicked() {
                                    confirm_signed = Some(request.id());
                                }
                            }
                        }
                    } else {
                        ui.label("No requests yet.");
                    }

                    self.signature_verification_ui(ui);
                    // BUG-028: the body keeps this inset below its last
                    // control, so scrolling to the end leaves the last
                    // control a whole inset above the clip bottom instead
                    // of flush against the pinned footer.
                    ui.add_space(SIGN_CARD_BODY_BOTTOM_INSET);
                });
            scroll_clip_rect = Some(body.inner_rect);

            // The Sign action row is pinned with the Close row, so the primary
            // action is visible even when the body is short.
            ui.horizontal_wrapped(|ui| {
                let can_sign = self.signing_ready();
                let sign_button = ui
                    .add_enabled_ui(can_sign, |ui| {
                        super::widgets::shell_button(
                            ui,
                            palette,
                            "Sign",
                            crate::design::ButtonKind::Main,
                        )
                    })
                    .inner;
                if sign_button.clicked() {
                    sign = true;
                }
            });

            // The Close row is deliberately outside the scroll area: it
            // stays visible at every window height (BUG-015). The first
            // cursor position after the body is the top of the separator,
            // so the recorded band starts at the painted footer, not at
            // the body boundary above it.
            let footer_top = ui.cursor().top();
            ui.separator();
            let close_row = ui.horizontal(|ui| {
                if super::widgets::shell_tooltip(
                    super::widgets::shell_button(
                        ui,
                        palette,
                        "Close",
                        crate::design::ButtonKind::Normal,
                    ),
                    ui,
                    "Close this card; the loaded identity is kept",
                )
                .clicked()
                {
                    close = true;
                }
            });
            // Record the painted footer band from the separator to the
            // Close button's bottom edge, together with the gap the body
            // keeps above it, so the widget tests can prove the clip ends
            // clear of the pinned row (BUG-028).
            footer_rect = Some(egui::Rect::from_min_max(
                egui::pos2(body.inner_rect.left(), footer_top),
                egui::pos2(body.inner_rect.right(), close_row.response.rect.bottom()),
            ));
        });
        // Record the painted frame so the widget test can prove the bounded
        // layout instead of trusting the screen-relative arithmetic alone.
        if let Some(window) = window {
            self.signing.window_rect = Some(window.response.rect);
        }
        self.signing.scroll_clip_rect = scroll_clip_rect;
        self.signing.footer_rect = footer_rect;
        if !visible {
            close = true;
        }
        if choose {
            self.choose_signing_identity();
        }
        if load {
            self.load_signing_identity();
        }
        if sign {
            self.dispatch(AppCommand::Sign, Some(ctx));
        }
        if request {
            self.send_signature_request();
        }
        if let Some(id) = confirm_signed {
            self.confirm_signed_request(id);
        }
        if help_identity {
            self.open_help_topic(HelpTopic::RequestSignature);
        }
        if help_request {
            self.open_help_topic(HelpTopic::RequestSignature);
        }
        if close {
            self.close_sign_dialog();
        }
    }

    /// Draw the verification readout for the last signature of the active tab.
    fn signature_verification_ui(&self, ui: &mut egui::Ui) {
        if !self.verification_is_for_active_tab() {
            if self.signing.verification.is_some() || self.signing.verification_error.is_some() {
                ui.separator();
                ui.label(egui::RichText::new("Not checked for this document").weak());
            }
            return;
        }
        let Some(verification) = &self.signing.verification else {
            if let Some(error) = &self.signing.verification_error {
                ui.separator();
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            return;
        };
        ui.separator();
        ui.heading("Signature verification");
        if self.signature_badge_visible() {
            ui.label(TypeRole::Body.strong_in(ui, "E-signed — digest verified"));
        }
        ui.label(format!("Status: {:?}", verification.status()));
        ui.label(format!("Signer: {}", verification.signer_subject()));
        ui.label(format!(
            "SHA-256 fingerprint: {}",
            verification.signer_fingerprint_hex()
        ));
        ui.label(format!(
            "Signing time: {}",
            signing_time_label(verification.signing_time_unix())
        ));
        ui.label(format!(
            "Covers entire file: {}",
            yes_no(verification.covers_entire_file())
        ));
        ui.label(format!(
            "Appended after signature: {}",
            yes_no(verification.appended_after_signature())
        ));
        ui.label(format!(
            "Certificate chain: {}",
            chain_trust_label(verification.certificate_chain_trusted())
        ));
        if !verification.bytes_match()
            || verification.status() != pdfxi_security::SignatureStatus::Valid
        {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Signature invalid: the signed bytes do not match.",
            );
        }
        if verification.appended_after_signature() || !verification.covers_entire_file() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Document changed after signing; this signature does not cover the current revision.",
            );
        }
    }
}

/// `true`/`false` as a user-facing word.
fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// A blank optional field falls back to a non-empty signer-supplied value.
fn non_empty(value: &str, fallback: &str) -> String {
    if value.trim().is_empty() {
        fallback.to_owned()
    } else {
        value.trim().to_owned()
    }
}

/// The E-signed badge rule: a valid signature that covers the whole document.
///
/// Chain trust is deliberately not part of this predicate; it is reported
/// separately so an unverified identity never looks like a verified one.
fn badge_visible_for(
    status: SignatureStatus,
    bytes_match: bool,
    covers_entire_file: bool,
    appended: bool,
) -> bool {
    status == SignatureStatus::Valid && bytes_match && covers_entire_file && !appended
}

/// Smallest scrolling body for the Sign card.
///
/// A window shorter than the header, the footer and this body cannot show the
/// whole card; the body then keeps scrolling rather than collapsing to
/// nothing. The residual short-window risk is recorded in
/// `docs/evidence/ui/T-0420.md`.
const SIGN_CARD_MIN_BODY_HEIGHT: f32 = 32.0;

/// Margin the Sign card leaves above and below itself on the screen.
const SIGN_CARD_SCREEN_MARGIN: f32 = 48.0;

/// Gap the scrolling body leaves between its last control and its own clip
/// bottom (BUG-028).
///
/// The body max height reserves this inset below the footer, and the scrolling
/// content repeats it as trailing space, so the last control can be scrolled a
/// whole inset above the pinned footer instead of ending flush against it.
const SIGN_CARD_BODY_BOTTOM_INSET: f32 = 12.0;

/// Height of egui's horizontal [`egui::Separator`] row, in points.
///
/// `egui::Separator` keeps its thickness private; the widget tests compare the
/// composed [`sign_card_footer_height`] with the footer band egui actually lays
/// out, so a change in egui fails a test instead of silently under-reserving
/// the row.
const SIGN_CARD_SEPARATOR_HEIGHT: f32 = 6.0;

/// Smallest whole-card content height, so a very short forward window still
/// shows the heading, some scrolling body and the pinned Close row.
///
/// The nominal extra 120 points cover the header (heading and introduction) and
/// the pinned footer on a window too short to fit the measured rows.
const SIGN_CARD_MIN_HEIGHT: f32 = SIGN_CARD_MIN_BODY_HEIGHT + 60.0;

/// Vertical furniture egui's [`egui::Window`] paints around the card content.
///
/// The cap must subtract it from the screen, because the painted frame is
/// `content + chrome`. The value is measured from the live style (title font
/// row, window margin and stroke) rather than hard-coded, so a font, theme or
/// margin change cannot silently push the frame past the client again
/// (BUG-026). The composition mirrors `egui::Window` itself:
///
/// - the frame's inner margin above and below the content;
/// - the title bar, which is the heading row raised to the interact height
///   plus the frame's inner margin again;
/// - the separator between the title bar and the content.
fn sign_card_window_chrome(ctx: &egui::Context) -> f32 {
    let style = ctx.style();
    let margin = style.spacing.window_margin;
    let title_font = style
        .text_styles
        .get(&egui::TextStyle::Heading)
        .cloned()
        .unwrap_or_default();
    let title_row = ctx
        .fonts_mut(|fonts| fonts.row_height(&title_font))
        .max(style.spacing.interact_size.y);
    margin.topf()
        + title_row
        + margin.topf()
        + margin.bottomf()
        + style.visuals.window_stroke().width
        + margin.bottomf()
}

/// Height the pinned footer consumes below the scrolling body (BUG-028).
///
/// This is measured from the row egui actually lays out instead of a fixed
/// chrome constant: the gap between the body and the separator, the separator
/// itself, the gap after it and the Close button (its text row plus the button
/// padding, never less than the interact height). A theme or font change moves
/// the footer and the height together, and the widget tests compare this value
/// with the painted footer band.
pub(crate) fn sign_card_footer_height(ctx: &egui::Context, style: &egui::Style) -> f32 {
    let button_font = style
        .text_styles
        .get(&egui::TextStyle::Button)
        .cloned()
        .unwrap_or_default();
    let button_text = ctx.fonts_mut(|fonts| fonts.row_height(&button_font));
    let button =
        (button_text + style.spacing.button_padding.y * 2.0).max(style.spacing.interact_size.y);
    style.spacing.item_spacing.y
        + SIGN_CARD_SEPARATOR_HEIGHT
        + style.spacing.item_spacing.y
        + button
}

/// Content height the Sign card may claim on a screen of `screen_height`,
/// given the [`sign_card_window_chrome`] that egui adds around it.
///
/// The result is the tallest `egui::Window` content rect the card asks for: it
/// leaves the window chrome and [`SIGN_CARD_SCREEN_MARGIN`] at both screen
/// edges, so the painted frame stays inside the client. It only exceeds that
/// bound when the screen is too short for [`SIGN_CARD_MIN_HEIGHT`], which stays
/// a documented residual risk.
fn sign_card_height(screen_height: f32, window_chrome: f32) -> f32 {
    (screen_height - window_chrome - SIGN_CARD_SCREEN_MARGIN).max(SIGN_CARD_MIN_HEIGHT)
}

/// Scrolling-body height for the room a capped window really offers (BUG-028).
///
/// `available_height` is the space below the header inside the window's
/// content rect, which already honours [`sign_card_height`]. The footer height
/// and the bottom inset are subtracted so the body clip ends above the pinned
/// row and its last control can scroll clear of it.
fn sign_card_body_height(available_height: f32, footer_height: f32) -> f32 {
    (available_height - footer_height - SIGN_CARD_BODY_BOTTOM_INSET).max(SIGN_CARD_MIN_BODY_HEIGHT)
}

/// Screen-relative cap for the scrolling body, kept alongside the live
/// `available_height` bound.
///
/// The window's own cap already gives the body its room, but the body must
/// never claim more than what the screen leaves after the egui furniture, the
/// screen margin, the measured footer and the inset (BUG-015, BUG-026,
/// BUG-028). It is only reached on an unusually short screen, where
/// [`SIGN_CARD_MIN_BODY_HEIGHT`] is the documented floor.
fn sign_card_body_screen_cap(screen_height: f32, window_chrome: f32, footer_height: f32) -> f32 {
    (screen_height
        - window_chrome
        - SIGN_CARD_SCREEN_MARGIN
        - footer_height
        - SIGN_CARD_BODY_BOTTOM_INSET)
        .max(SIGN_CARD_MIN_BODY_HEIGHT)
}

/// Signature overlay block width in page-local points.
const SIGNATURE_BLOCK_WIDTH_PT: f32 = 220.0;
/// Signature overlay block height in page-local points.
const SIGNATURE_BLOCK_HEIGHT_PT: f32 = 56.0;
/// Inset of the block from the page's bottom/right edges.
const SIGNATURE_BLOCK_MARGIN_PT: f32 = 36.0;
/// Top edge of the `/Text` note in PDF bottom-up points (bottom 36 + 24).
const SIGNATURE_NOTE_TOP_PT: f32 = 60.0;
/// E-signed chip width in page-local points.
const SIGNATURE_CHIP_WIDTH_PT: f32 = 96.0;
/// E-signed chip height in page-local points.
const SIGNATURE_CHIP_HEIGHT_PT: f32 = 18.0;

/// The visible signature block in page-local top-down points.
///
/// Anchored to the bottom-right of the signing page, independent of the
/// `/Text` note's icon size, so the overlay is drawn even when the page raster
/// omits annotation appearances.
fn signature_block_local(width_pt: f32, height_pt: f32) -> crate::canvas::CanvasRect {
    crate::canvas::CanvasRect::new(
        (width_pt - SIGNATURE_BLOCK_MARGIN_PT - SIGNATURE_BLOCK_WIDTH_PT).max(0.0),
        (height_pt - SIGNATURE_NOTE_TOP_PT - 12.0 - SIGNATURE_BLOCK_HEIGHT_PT).max(0.0),
        SIGNATURE_BLOCK_WIDTH_PT.min(width_pt.max(0.0)),
        SIGNATURE_BLOCK_HEIGHT_PT.min(height_pt.max(0.0)),
    )
}

/// The green chip directly above `block`, in page-local top-down points.
fn signature_chip_local(block: crate::canvas::CanvasRect) -> crate::canvas::CanvasRect {
    crate::canvas::CanvasRect::new(
        (block.x + block.width - SIGNATURE_CHIP_WIDTH_PT).max(0.0),
        (block.y - 4.0 - SIGNATURE_CHIP_HEIGHT_PT).max(0.0),
        SIGNATURE_CHIP_WIDTH_PT,
        SIGNATURE_CHIP_HEIGHT_PT,
    )
}

/// Font sizes for the signature block at an on-screen scale.
///
/// The block is laid out in page points but its text is painted in screen
/// points, so a fixed 10 pt title overflows a block that is only a few screen
/// points tall at low zoom (BUG-046). Both sizes follow `scale`, with a
/// legibility floor; the painter also clips every run to the block.
fn signature_block_fonts(scale: f32) -> (f32, f32) {
    let scale = scale.clamp(0.0, 1.0);
    ((10.0 * scale).max(1.0), (8.5 * scale).max(1.0))
}

/// Move `block` inside the page so it never overlaps `avoid`.
///
/// The preferred positions are directly above the avoided rectangle, then to
/// its left, then to its right, each kept wholly inside the page. The block is
/// returned unchanged when it already clears the rectangle or when no candidate
/// fits on a page too small for the shift.
fn signature_block_clear_of(
    block: crate::canvas::CanvasRect,
    avoid: crate::canvas::CanvasRect,
    width_pt: f32,
    height_pt: f32,
) -> crate::canvas::CanvasRect {
    let to_rect = |rect: crate::canvas::CanvasRect| {
        egui::Rect::from_min_size(
            egui::pos2(rect.x, rect.y),
            egui::vec2(rect.width, rect.height),
        )
    };
    let (block_rect, avoid_rect) = (to_rect(block), to_rect(avoid));
    if !block_rect.intersects(avoid_rect) {
        return block;
    }
    const GAP: f32 = 8.0;
    let candidates = [
        egui::pos2(block.x, avoid_rect.top() - GAP - block.height),
        egui::pos2(avoid_rect.left() - GAP - block.width, block.y),
        egui::pos2(avoid_rect.right() + GAP, block.y),
    ];
    for candidate in candidates {
        let fits = candidate.x >= 0.0
            && candidate.y >= 0.0
            && candidate.x + block.width <= width_pt
            && candidate.y + block.height <= height_pt;
        if fits {
            return crate::canvas::CanvasRect::new(
                candidate.x,
                candidate.y,
                block.width,
                block.height,
            );
        }
    }
    block
}

/// `/F` bit 8 (ISO 32000-1, Table 165): the annotation is locked against
/// movement and deletion.
const ANNOT_FLAG_LOCKED: u32 = 1 << 7;

/// Prefix of the typed certificate-signature appearance note.
///
/// One definition, owned by the comments module and shared here; the shell
/// refuses writes to a note with this prefix even when an older build left `/F`
/// unlocked.
use super::comments::SIGNATURE_NOTE_PREFIX;

/// Read the typed signature note's contents from a reopened document.
///
/// The app writes the appearance as a `/Text` note whose `/NM` starts with
/// `pdfxi-signature-`; that text is what the signer actually approved, so a
/// reopened signature must show it instead of the local display name.
///
/// `Signature-N` belongs to the note `pdfxi-signature-N`. A document with
/// several signatures has several notes, so any other note is not used.
fn signed_note_text(
    document: &pdfxi_core::Document,
    page: usize,
    field_name: &str,
) -> Option<String> {
    let id = format!(
        "{SIGNATURE_NOTE_PREFIX}{}",
        field_name.strip_prefix("Signature-")?
    );
    pdfxi_edit::list_annotations(document, page)
        .ok()?
        .into_iter()
        .find(|annotation| annotation.id == id && !annotation.contents.trim().is_empty())
        .map(|annotation| annotation.contents.trim().to_owned())
}

/// Page and name of the signature field whose value covers `byte_range`.
fn verified_field(
    document: &pdfxi_core::Document,
    byte_range: [usize; 4],
) -> Option<(usize, String)> {
    let covers = |field: &FormField| {
        let object = document.object(field.field_object?).ok()?;
        let value = object.as_dictionary()?.get("V")?.clone();
        let value = match value.as_reference() {
            Some(id) => document.object(id).ok()?,
            None => value,
        };
        let range: Vec<usize> = value
            .as_dictionary()?
            .get("ByteRange")?
            .as_array()?
            .iter()
            .filter_map(|number| usize::try_from(number.as_i64()?).ok())
            .collect();
        (range == byte_range).then_some(())
    };
    let model = read_acroform(document).ok()?;
    let field = model
        .fields()
        .iter()
        .find(|field| field.kind == FormFieldKind::Signature && covers(field).is_some())?;
    Some((field.primary_page()?, field.name.clone()))
}

/// First `max_chars` characters of `text`, with an ellipsis when truncated.
fn truncate_label(text: &str, max_chars: usize) -> String {
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.pop();
        out.push('…');
    }
    out
}

/// The first `Signature-N` name at or above `start` that is not in `existing`.
fn next_free_signature_sequence(existing: &[&str], start: usize) -> usize {
    let mut sequence = start.max(1);
    loop {
        let name = format!("Signature-{sequence}");
        if existing.iter().all(|existing| *existing != name) {
            return sequence;
        }
        sequence = sequence.saturating_add(1);
    }
}

/// Human-readable chain trust. `None` is *not evaluated*, never "trusted".
fn chain_trust_label(trusted: Option<bool>) -> &'static str {
    match trusted {
        Some(true) => "trusted anchor",
        Some(false) => "not trusted",
        None => "identity not verified",
    }
}

/// Format an asserted signing time as UTC, or the raw seconds when the value
/// is out of range.
fn signing_time_label(unix_seconds: Option<u64>) -> String {
    let Some(seconds) = unix_seconds else {
        return "unknown".to_owned();
    };
    const FORMAT: &[time::format_description::FormatItem<'static>] =
        time::macros::format_description!("[year]-[month]-[day] [hour]:[minute] UTC");
    time::OffsetDateTime::from_unix_timestamp(i64::try_from(seconds).unwrap_or(i64::MAX))
        .ok()
        .and_then(|time| time.format(FORMAT).ok())
        .unwrap_or_else(|| format!("{seconds} (Unix seconds)"))
}

/// Current Unix time in seconds, or 0 when the clock predates the epoch.
fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::shell::comments::annotation_handle;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use pdfxi_document::DocumentSession;

    /// BUG-080: formatting the Sign card state with `{:?}` must never print the
    /// PKCS#12 container password.
    #[test]
    fn signing_card_debug_redacts_the_pfx_password() {
        const SECRET: &str = "P@ssw0rd-pfx-5a6b";
        let state = SigningUiState {
            open: true,
            pfx_path: Some(PathBuf::from(r"C:\private\identity\leaf.pfx")),
            password: SECRET.to_owned(),
            tracker_path: Some(PathBuf::from(r"C:\private\requests\tracker.json")),
            ..SigningUiState::default()
        };
        let rendered = format!("{state:?}");
        assert!(
            !rendered.contains(SECRET),
            "the Debug output leaked the container password: {rendered:?}"
        );
        assert!(rendered.contains("<redacted>"));
        assert!(
            rendered.contains("leaf.pfx"),
            "the file name stays visible: {rendered:?}"
        );
        assert!(rendered.contains("tracker.json"));
        assert!(
            !rendered.contains("private"),
            "the directory is not printed: {rendered:?}"
        );
        assert!(
            rendered.contains("open: true"),
            "non-secret fields stay visible: {rendered:?}"
        );
    }

    /// A harness showing the Sign card for an open, unsaved tab.
    fn sign_card_harness() -> Harness<'static, PdfxiApp> {
        sign_card_harness_with(|_| {})
    }

    /// The same harness with the card's state prepared before the first frame.
    fn sign_card_harness_with(configure: impl FnOnce(&mut PdfxiApp)) -> Harness<'static, PdfxiApp> {
        let mut app = PdfxiApp::new();
        app.state.open_tab("signing-card.pdf");
        app.signing.open = true;
        configure(&mut app);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1100.0, 1050.0))
            .build_state(|ctx, app| app.signing_dialog_ui(ctx), app);
        harness.run();
        harness
    }

    /// BUG-028 / BUG-015 / BUG-026: the body takes the room the capped window
    /// really offers, minus the measured footer and the bottom inset, and keeps
    /// a floor; the window cap still keeps the painted frame inside the screen.
    #[test]
    fn sign_card_body_height_measures_the_footer_and_keeps_a_floor() {
        // Footer measured from its own row on the shipped style: body/separator
        // gap, separator, gap and Close button.
        let footer = 49.0;
        assert_eq!(
            sign_card_body_height(800.0, footer),
            800.0 - footer - SIGN_CARD_BODY_BOTTOM_INSET
        );
        assert_eq!(sign_card_body_height(300.0, footer), 300.0 - footer - 12.0);
        assert_eq!(
            sign_card_body_height(50.0, footer),
            SIGN_CARD_MIN_BODY_HEIGHT
        );
        assert_eq!(
            sign_card_body_height(0.0, footer),
            SIGN_CARD_MIN_BODY_HEIGHT
        );

        // The screen cap subtracts the same measured footer and inset.
        assert_eq!(
            sign_card_body_screen_cap(1000.0, 80.0, footer),
            1000.0 - 80.0 - SIGN_CARD_SCREEN_MARGIN - footer - SIGN_CARD_BODY_BOTTOM_INSET
        );
        assert!(sign_card_body_screen_cap(300.0, 80.0, footer) >= SIGN_CARD_MIN_BODY_HEIGHT);

        // The window content cap keeps the screen margin on a normal screen and
        // never claims more than the screen above the documented floor.
        let chrome = 46.0;
        for screen in [1050.0, 1000.0, 700.0, 667.0, 500.0] {
            assert!(
                sign_card_height(screen, chrome) + chrome <= screen - SIGN_CARD_SCREEN_MARGIN,
                "screen {screen}: the painted frame must keep the margin"
            );
        }
        assert_eq!(
            sign_card_height(667.0, chrome),
            667.0 - chrome - SIGN_CARD_SCREEN_MARGIN
        );
        assert_eq!(sign_card_height(120.0, chrome), SIGN_CARD_MIN_HEIGHT);
        assert!(sign_card_height(1000.0, chrome) > SIGN_CARD_MIN_HEIGHT);
    }

    /// BUG-028: the footer height is composed from the live style and fonts
    /// (the two gaps, the separator and the Close button), so a theme change
    /// moves the reservation with the row.
    #[test]
    fn sign_card_footer_height_uses_the_live_style() {
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput::default());
        let style = ctx.style();
        let footer = sign_card_footer_height(&ctx, &style);
        let _ = ctx.end_pass();

        let requested = footer - style.spacing.item_spacing.y * 2.0 - SIGN_CARD_SEPARATOR_HEIGHT;
        let minimum_button = style
            .spacing
            .interact_size
            .y
            .max(style.spacing.button_padding.y * 2.0);
        assert!(
            requested >= minimum_button,
            "the measured footer must include a full Close button: {footer}"
        );
        assert!(
            footer > SIGN_CARD_SEPARATOR_HEIGHT + style.spacing.item_spacing.y * 2.0,
            "a separator plus gaps alone is not the footer: {footer}"
        );
    }

    /// BUG-026: the chrome the cap subtracts is measured from the live style,
    /// not hard-coded, so it accounts for the title bar.
    #[test]
    fn sign_card_window_chrome_includes_the_title_bar() {
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput::default());
        let chrome = sign_card_window_chrome(&ctx);
        let _ = ctx.end_pass();

        let margin = ctx.style().spacing.window_margin;
        assert!(
            chrome >= f32::from(margin.top + margin.bottom) * 2.0,
            "the chrome must include the frame margins: {chrome}"
        );
        assert!(
            chrome > SIGN_CARD_SCREEN_MARGIN / 2.0,
            "a title bar plus margins is tens of points, not a rounding error: {chrome}"
        );
    }

    #[test]
    fn sign_card_help_controls_open_the_request_signature_topic() {
        let mut harness = sign_card_harness();
        harness.get_by_label("Certificate identity help").click();
        harness.run();
        assert!(harness.state().help_open());
        assert_eq!(
            harness.state().help_topic(),
            Some(HelpTopic::RequestSignature),
            "the identity help reaches the certificate/PKCS#12 topic"
        );
        assert!(
            harness.state().signing.open,
            "opening Help must leave the Sign card open"
        );

        harness.state_mut().dispatch(AppCommand::CloseHelp, None);
        harness.run();
        assert!(!harness.state().help_open());
        assert_eq!(harness.state().help_topic(), None);

        harness.get_by_label("Signature request help").click();
        harness.run();
        assert!(harness.state().help_open());
        assert_eq!(
            harness.state().help_topic(),
            Some(HelpTopic::RequestSignature),
            "the request help reaches the request topic"
        );
    }

    #[test]
    fn signature_overlay_geometry_stays_inside_pages_of_different_sizes() {
        for (width, height) in [
            (612.0_f32, 792.0_f32),
            (420.0, 595.0),
            (900.0, 300.0),
            (200.0, 120.0),
        ] {
            let block = signature_block_local(width, height);
            let chip = signature_chip_local(block);

            assert!(block.x >= 0.0 && block.y >= 0.0, "{width}x{height}");
            assert!(
                block.x + block.width <= width + 0.001 && block.y + block.height <= height + 0.001,
                "block {block:?} escaped {width}x{height}"
            );
            assert!(block.width > 0.0 && block.height > 0.0);
            // On a normal page the block keeps its right/bottom margins; a
            // smaller page shrinks it instead of overflowing.
            if width >= SIGNATURE_BLOCK_WIDTH_PT + SIGNATURE_BLOCK_MARGIN_PT {
                assert!(
                    (block.x + block.width - (width - SIGNATURE_BLOCK_MARGIN_PT)).abs() < 0.001,
                    "right margin at {width}x{height}"
                );
            }
            if height >= SIGNATURE_BLOCK_HEIGHT_PT + SIGNATURE_NOTE_TOP_PT + 12.0 {
                assert!(
                    (block.y + block.height - (height - SIGNATURE_NOTE_TOP_PT - 12.0)).abs()
                        < 0.001,
                    "bottom margin at {width}x{height}"
                );
            }

            // The chip is above the block when that fits, otherwise clamped to
            // the top edge, and it shares the block's right edge when the page
            // leaves enough width.
            if block.y >= SIGNATURE_CHIP_HEIGHT_PT + 4.0 {
                assert!(
                    (chip.y + chip.height + 4.0 - block.y).abs() < 0.001,
                    "chip gap at {width}x{height}"
                );
            } else {
                assert!(chip.y.abs() < 0.001, "chip clamped at the top edge");
            }
            if block.width >= SIGNATURE_CHIP_WIDTH_PT {
                assert!(
                    (chip.x + chip.width - (block.x + block.width)).abs() < 0.001,
                    "chip right edge at {width}x{height}"
                );
            }
            assert!(chip.y + chip.height <= height + 0.001);
        }
    }

    #[test]
    fn signature_scroll_target_reveals_the_block() {
        let app = PdfxiApp::new();
        let layout = crate::canvas::CanvasLayout::new(
            crate::ViewMode::Continuous,
            crate::Zoom::FitWidth,
            crate::canvas::CanvasSize::new(900.0, 600.0),
            &[crate::canvas::PageSize::new(612.0, 792.0)],
            16.0,
            18.0,
        );
        let target = app.signature_scroll_target(&layout, 0, 600.0);
        let block = signature_block_local(612.0, 792.0);
        let mapped = layout
            .page_rect_to_canvas(0, block)
            .expect("page 0 is laid out");
        assert!(
            target > 0.0,
            "the block starts below the top of the viewport"
        );
        assert!(mapped.y >= target, "the block starts inside the viewport");
        assert!(
            mapped.y + mapped.height <= target + 600.0,
            "the block ends inside the viewport"
        );
    }

    #[test]
    fn badge_requires_a_valid_whole_file_signature() {
        for (status, bytes_match, covers_entire_file, appended) in [
            (SignatureStatus::Valid, true, true, false),
            (SignatureStatus::Valid, true, true, true),
            (SignatureStatus::Valid, true, false, false),
            (SignatureStatus::Valid, false, true, false),
            (SignatureStatus::Tampered, true, true, false),
            (SignatureStatus::Unknown, true, true, false),
        ] {
            let expected =
                status == SignatureStatus::Valid && bytes_match && covers_entire_file && !appended;
            assert_eq!(
                badge_visible_for(status, bytes_match, covers_entire_file, appended),
                expected,
                "status={status:?} bytes_match={bytes_match} \
                 covers_entire_file={covers_entire_file} appended={appended}"
            );
        }
        assert!(!badge_visible_for(
            SignatureStatus::Valid,
            false,
            true,
            true
        ));
    }

    #[test]
    fn signature_sequence_skips_names_already_in_the_document() {
        assert_eq!(next_free_signature_sequence(&[], 1), 1);
        assert_eq!(next_free_signature_sequence(&["Signature-1"], 1), 2);
        assert_eq!(
            next_free_signature_sequence(&["Signature-1", "Signature-2"], 1),
            3
        );
        assert_eq!(next_free_signature_sequence(&["Signature-1"], 2), 2);
    }

    #[test]
    fn verification_from_another_tab_is_not_badged_or_shown() {
        let mut app = PdfxiApp::new();
        let a = app.state.open_tab("sign-a.pdf");
        let b = app.state.open_tab("sign-b.pdf");
        app.dispatch(AppCommand::ActivateTab(a), None);
        app.signing.tab = Some(a);
        app.signing.verification_tab = Some(a);
        assert!(app.verification_is_for_active_tab());

        app.dispatch(AppCommand::ActivateTab(b), None);
        assert_eq!(app.state.active_tab_id(), Some(b));
        assert!(!app.verification_is_for_active_tab());
        assert!(!app.signature_badge_visible());
    }

    /// BUG-156: a document signed on its second page shows the badge there
    /// after it is closed and opened again, with the text of that signature.
    #[test]
    fn a_reopened_signature_is_shown_on_its_own_page() {
        let path = signed_synthetic_pages("second-page", 2, 1, None, "Approved by Pat");
        let mut app = PdfxiApp::new();
        app.open_document(&path);
        assert!(app.signature_badge_visible());
        assert_eq!(app.signing.signed_page, Some(1));
        assert_eq!(app.signing.signed_text, "Approved by Pat");
        assert_eq!(app.pending_signature_scroll, Some(1), "it is scrolled to");
        assert!(
            app.signing.appearance.is_empty(),
            "the next signature does not start with the old signer's text"
        );
        let id = app.state.active_tab_id().expect("tab");
        app.close_tab_by_id(id);
        app.open_document(&path);
        assert_eq!(app.signing.signed_page, Some(1));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1200.0, 900.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(6);
        assert_eq!(
            harness
                .state()
                .state
                .active_tab()
                .map(|tab| tab.current_page()),
            Some(1),
            "the viewer shows the signed page"
        );
        let _ = std::fs::remove_file(path);
    }

    /// BUG-184: every open signed document keeps its own readout.
    #[test]
    fn each_tab_keeps_its_own_signature_readout() {
        let first = signed_synthetic_pages("tab-first", 2, 1, None, "First text");
        let second = signed_synthetic_pages("tab-second", 1, 0, None, "Second text");
        let unsigned = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/text.pdf");
        let mut app = PdfxiApp::new();
        app.open_document(&first);
        let a = app.state.active_tab_id().expect("first");
        app.open_document(&unsigned);
        let b = app.state.active_tab_id().expect("unsigned");
        assert!(!app.signature_badge_visible());
        assert!(app.signing.verification.is_none());
        app.open_document(&second);
        let c = app.state.active_tab_id().expect("second");
        for (tab, shown) in [
            (a, Some((1, "First text"))),
            (b, None),
            (c, Some((0, "Second text"))),
            (a, Some((1, "First text"))),
        ] {
            app.dispatch(AppCommand::ActivateTab(tab), None);
            assert_eq!(app.signature_badge_visible(), shown.is_some());
            let readout = app
                .signing
                .signed_page
                .map(|page| (page, app.signing.signed_text.as_str()));
            assert_eq!(readout, shown);
            assert_eq!(app.signing.verification_tab, shown.map(|_| tab));
        }
        // An edit makes only the edited document's readout stale.
        let edit = |app: &mut PdfxiApp, tab| {
            app.sessions
                .get_mut(&tab)
                .expect("session")
                .edit(|document| {
                    add_text_note(document, 0, Point::new(9.0, 9.0), "New", "Pat", "new-note")
                        .map(|_| ())
                        .map_err(|error| {
                            pdfxi_document::SessionError::Io(std::io::Error::other(
                                error.to_string(),
                            ))
                        })
                })
                .expect("edited");
            app.after_session_edit(tab);
            app.refresh_signature_readout();
        };
        app.dispatch(AppCommand::ActivateTab(c), None);
        edit(&mut app, a);
        assert!(
            app.signature_badge_visible(),
            "the shown one is not touched"
        );
        app.dispatch(AppCommand::ActivateTab(a), None);
        assert!(!app.signature_badge_visible());
        app.dispatch(AppCommand::ActivateTab(c), None);
        assert!(app.signature_badge_visible(), "the other one is untouched");
        app.dispatch(AppCommand::ActivateTab(a), None);
        assert!(!app.signature_badge_visible(), "and it stays stale");
        app.close_tab_by_id(c);
        app.show_signature_readout();
        assert!(app.signing.readouts.is_empty(), "a closed tab is forgotten");
        for path in [first, second] {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn sign_command_opens_the_card_and_close_closes_it() {
        let mut app = PdfxiApp::new();
        assert!(!app.sign_dialog_open());

        // No document open: the command explains why instead of opening a card.
        app.dispatch(AppCommand::Sign, None);
        assert!(!app.sign_dialog_open());
        assert_eq!(app.status, "Open a document before signing");

        let id = app.state.open_tab("sign-test.pdf");
        app.dispatch(AppCommand::Sign, None);
        assert!(app.sign_dialog_open());
        assert_eq!(app.signing.tab, Some(id));
        assert_eq!(app.signing.page, 0);
        assert!(app.sign_signer_subject().is_none());

        app.close_sign_dialog();
        assert!(!app.sign_dialog_open());
    }

    /// BUG-013: the request fields carried only placeholder hints and the card
    /// never said what a PKCS#12 container is.
    #[test]
    fn sign_card_labels_request_fields_and_explains_pkcs12() {
        let harness = sign_card_harness_with(|app| {
            app.signing.request_recipient = "ada@example.com".to_owned();
            app.signing.request_subject = "Please sign".to_owned();
            app.signing.request_message = "Thanks".to_owned();
        });

        harness.get_by_label("Certificate signature");
        // Each request field carries a visible label directly above its editor,
        // so the placeholder is a hint rather than the only name.
        for (label, value) in [
            ("Recipient email", "ada@example.com"),
            ("Subject", "Please sign"),
            ("Message", "Thanks"),
        ] {
            let label_rect = harness
                .get_by_role_and_label(egui::accesskit::Role::Label, label)
                .rect();
            let field_rect = harness
                .query_all_by_value(value)
                .find(|node| {
                    matches!(
                        node.accesskit_node().role(),
                        egui::accesskit::Role::TextInput
                            | egui::accesskit::Role::MultilineTextInput
                    )
                })
                .unwrap_or_else(|| panic!("{label} has no text field showing {value:?}"))
                .rect();
            assert!(
                label_rect.bottom() <= field_rect.top() + 1.0,
                "{label} must sit above its field: label={label_rect:?} field={field_rect:?}"
            );
        }
        harness.get_by_label_contains("PKCS#12 (.pfx/.p12) holds your certificate and private key");
        harness.get_by_label_contains("The container password unlocks that container");
    }

    /// BUG-067: every box on the Sign card is named, shares both edges, sits
    /// under its label, and does not repeat that label as its hint.
    #[test]
    fn sign_card_boxes_share_one_width_under_their_labels() {
        use egui::accesskit::Role;
        let mut app = PdfxiApp::new();
        app.open_document(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf"),
        );
        app.dispatch(AppCommand::Sign, None);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(6);
        let mut first: Option<egui::Rect> = None;
        for (name, role) in [
            ("Container password", Role::PasswordInput),
            ("Reason", Role::TextInput),
            ("Location", Role::TextInput),
            ("Appearance", Role::MultilineTextInput),
            ("Recipient email", Role::TextInput),
            ("Subject", Role::TextInput),
            ("Message", Role::MultilineTextInput),
        ] {
            let node = harness.get_by_role_and_label(role, name);
            let field = node.rect();
            let label = harness.get_by_role_and_label(Role::Label, name).rect();
            assert!(label.bottom() <= field.top() + 1.0, "{name} is above");
            assert!(field.height() >= 32.0, "{name} is {} tall", field.height());
            let same = *first.get_or_insert(field);
            assert!((field.left() - same.left()).abs() <= 1.0, "{name} left");
            assert!((field.right() - same.right()).abs() <= 1.0, "{name} right");
            assert!(field.width() >= 380.0, "{name} is {} wide", field.width());
            let access = node.accesskit_node();
            let hint = access.placeholder().unwrap_or_default();
            assert!(
                !hint.to_lowercase().contains(&name.to_lowercase()),
                "{name} repeats its label: {hint}"
            );
            assert!((label.left() - same.left()).abs() <= 1.0, "{name} label");
        }
        let page = harness.get_by_role_and_label(Role::Label, "Page").rect();
        let number = harness.get_by_role(Role::SpinButton).rect();
        let left = first.map(|field| field.left()).unwrap_or_default();
        assert!((page.left() - left).abs() <= 1.0, "Page starts on the grid");
        assert!(
            (page.center().y - number.center().y).abs() <= 1.0,
            "Page {page:?} lines up with its number {number:?}"
        );
    }

    /// BUG-013: the only Close button sat in the same row as Sign, halfway down
    /// the card. It now sits at the bottom, under the tracked requests, and the
    /// window also carries the conventional title-bar ✕.
    #[test]
    fn sign_card_keeps_close_out_of_the_sign_row() {
        let harness = sign_card_harness();

        let sign = harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Sign")
            .rect();
        let close = harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Close")
            .rect();
        let tracked = harness.get_by_label("Tracked requests").rect();
        assert!(
            (close.center().y - sign.center().y).abs() > 1.0,
            "Close must not share the Sign row: close={close:?} sign={sign:?}"
        );
        assert!(
            close.top() > tracked.bottom(),
            "Close must sit below the tracked-requests area: \
             close={close:?} tracked={tracked:?}"
        );
        // The title-bar close affordance exists and is distinct from Close.
        let title_close = harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Close window")
            .rect();
        assert!(
            title_close.top() < sign.top(),
            "the title-bar ✕ must sit above the card content: {title_close:?}"
        );
    }

    /// The title-bar ✕ and the bottom Close both go through the deferred close
    /// path, so neither leaves the card open or the app in a half-closed state.
    #[test]
    fn sign_card_title_bar_and_bottom_close_both_close_the_card() {
        let mut bottom = sign_card_harness();
        bottom
            .get_by_role_and_label(egui::accesskit::Role::Button, "Close")
            .click();
        bottom.run();
        assert!(!bottom.state().sign_dialog_open());
        assert!(bottom.state().signing.progress.is_none());

        let mut title_bar = sign_card_harness();
        title_bar
            .get_by_role_and_label(egui::accesskit::Role::Button, "Close window")
            .click();
        title_bar.run();
        assert!(!title_bar.state().sign_dialog_open());
        assert!(title_bar.state().signing.progress.is_none());
    }

    /// The explanations the review asked for are reachable from the dialog
    /// without a separate help window.
    #[test]
    fn sign_card_explains_the_identity_and_request_fields_on_hover() {
        let mut harness = sign_card_harness();

        harness.get_by_label("Identity").hover();
        harness.run();
        harness.get_by_label_contains("The certificate and private key that sign");

        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Choose PFX...")
            .hover();
        harness.run();
        harness.get_by_label_contains("Open a PKCS#12 file (.pfx or .p12)");

        harness
            .get_by_role_and_label(egui::accesskit::Role::Label, "Recipient email")
            .hover();
        harness.run();
        harness.get_by_label_contains("The address that receives the request");
    }

    /// Sign a real fixture with the pinned PFX and prove the badge rule tracks
    /// the digest, not the presence of a signature.
    ///
    /// Ignored by default because it parses and signs a real PDF. Run with
    /// `cargo test -p pdfxi-app --features ui,pdfium --lib -- --ignored --nocapture`.
    #[test]
    #[ignore = "signs a real PDF with the pinned PFX fixture"]
    fn signed_document_verifies_and_tampering_clears_the_badge() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let pdf = root.join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let pfx = root.join("../pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx");
        let identity_bytes = std::fs::read(&pfx).expect("the PFX fixture is readable");
        let identity = SigningIdentity::from_pfx(&identity_bytes, "pdfxi-test-pfx")
            .expect("the pinned PFX imports");
        let mut session = DocumentSession::open(&pdf).expect("the fixture opens");
        #[cfg(feature = "pdfium")]
        let original_pages = session
            .document()
            .page_count()
            .expect("the fixture reports its page count");
        let appearance_text = "Digitally signed by PDFXI test";
        let media_box = session.document().page(0).expect("page 0").media_box;
        let mut candidate = session.document().clone();
        add_text_note(
            &mut candidate,
            0,
            Point::new(
                (media_box.right - 60.0) as f32,
                (media_box.bottom + 36.0) as f32,
            ),
            appearance_text,
            "PDFXI test",
            "pdfxi-signature-1",
        )
        .expect("the typed appearance is added");
        session
            .edit(|document| {
                *document = candidate;
                Ok(())
            })
            .expect("the appearance is one revision");

        session
            .sign(
                &identity,
                &SignOptions {
                    page_index: 0,
                    field_name: "Signature-1".to_owned(),
                    reason: Some("Test approval".to_owned()),
                    location: Some("Test lab".to_owned()),
                    ..SignOptions::default()
                },
            )
            .expect("the session signs");
        let verification = verify_signature(session.bytes()).expect("the signed bytes verify");
        assert_eq!(verification.status(), SignatureStatus::Valid);
        assert!(verification.bytes_match());
        assert!(badge_visible_for(
            verification.status(),
            verification.bytes_match(),
            verification.covers_entire_file(),
            verification.appended_after_signature()
        ));

        // The signed revision itself carries the typed appearance, not just
        // the in-memory draft.
        let annotations =
            pdfxi_edit::list_annotations(session.document(), 0).expect("page annotations read");
        let note = annotations
            .iter()
            .find(|annotation| annotation.id.starts_with("pdfxi-signature-"))
            .expect("the typed signature note is in the signed document");
        assert_eq!(note.contents, appearance_text);

        // An independent renderer must still open the signed bytes with the
        // original page count and a usable first page.
        #[cfg(feature = "pdfium")]
        {
            use pdfxi_render::{PageIndex, PdfiumRenderer, Renderer};
            let renderer = PdfiumRenderer::from_bytes(session.bytes().to_vec())
                .expect("PDFium opens the signed bytes");
            assert_eq!(
                renderer.page_count().expect("the signed PDF reports pages"),
                original_pages
            );
            let size = renderer
                .page_size(PageIndex::new(0))
                .expect("the signed page 0 has geometry");
            assert!(size.width_pt > 0.0 && size.height_pt > 0.0);
        }

        let [_, _, start, length] = verification.byte_range();
        assert!(
            length > 20,
            "the signed tail is large enough to flip a byte"
        );
        let mut tampered = session.bytes().to_vec();
        tampered[start + length / 2] ^= 0x01;
        let after =
            verify_signature(&tampered).expect("the tampered file still carries a signature");
        assert!(!badge_visible_for(
            after.status(),
            after.bytes_match(),
            after.covers_entire_file(),
            after.appended_after_signature()
        ));

        // The signed file already carries Signature-1, so a reopened document
        // must continue at Signature-2 instead of reusing the name.
        let reopened = DocumentSession::open_bytes(session.bytes()).expect("the signed bytes open");
        let model = read_acroform(reopened.document()).expect("the signed AcroForm reads");
        let names: Vec<&str> = model
            .fields()
            .iter()
            .filter(|field| field.kind == FormFieldKind::Signature)
            .map(|field| field.name.as_str())
            .collect();
        assert!(names.contains(&"Signature-1"), "the PoC field is present");
        assert_eq!(next_free_signature_sequence(&names, 1), 2);
    }

    /// Prove the app-level badge and readout are scoped to the signing tab.
    ///
    /// Ignored by default because it loads the real fixture and PFX.
    #[test]
    #[ignore = "signs a real PDF with the pinned PFX fixture"]
    fn signed_badge_and_readout_are_scoped_to_the_signing_tab() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let pdf = root.join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let pfx = root.join("../pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx");

        let mut app = PdfxiApp::new();
        let a = app.state.open_tab("signed-a.pdf");
        app.sessions
            .insert(a, DocumentSession::open(&pdf).expect("the fixture opens"));
        app.dispatch(AppCommand::Sign, None);
        assert!(app.sign_dialog_open());
        app.signing.pfx_path = Some(pfx);
        app.signing.password = "pdfxi-test-pfx".to_owned();
        app.load_signing_identity();
        assert!(app.sign_signer_subject().is_some());
        assert!(app.signing.password.is_empty(), "the password is cleared");

        app.dispatch(AppCommand::Sign, None);
        assert!(app.signing.error.is_none(), "{:?}", app.signing.error);
        assert!(app.signature_badge_visible());
        assert_eq!(app.signing.verification_tab, Some(a));
        assert!(app.verification_is_for_active_tab());

        let b = app.state.open_tab("other.pdf");
        assert_eq!(app.state.active_tab_id(), Some(b));
        assert!(!app.signature_badge_visible());
        assert!(!app.verification_is_for_active_tab());

        app.dispatch(AppCommand::ActivateTab(a), None);
        assert!(app.signature_badge_visible());
        assert!(app.verification_is_for_active_tab());
    }

    /// An unsigned document opens cleanly: no readout, no error, no badge.
    #[test]
    fn opening_an_unsigned_document_clears_the_signature_readout() {
        let pdf = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let mut app = PdfxiApp::new();
        app.open_document(&pdf);
        assert!(app.state.active_tab_id().is_some());
        assert!(app.signing.verification.is_none());
        assert!(app.signing.verification_tab.is_none());
        assert!(app.signing.verification_error.is_none());
        assert!(!app.signature_badge_visible());
    }

    /// A document with an unlocked `pdfxi-signature-1` Text note, as an older
    /// build wrote it: the note is present but `/F` has no Locked bit.
    fn app_with_unlocked_legacy_signature_note(tag: &str) -> (PdfxiApp, PathBuf) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let pdf = root.join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let mut document =
            pdfxi_core::Document::from_bytes(std::fs::read(&pdf).expect("read the real fixture"))
                .expect("parse the real fixture");
        add_text_note(
            &mut document,
            0,
            Point::new(80.0, 80.0),
            "Digitally signed by an older build",
            "Older build",
            "old-signature-note",
        )
        .expect("add the legacy note");
        // `Document::object` reads committed objects, not staged changes, so
        // save and reparse once before editing the note dictionary.
        let staged = document.save().expect("save the staged legacy note");
        let mut document =
            pdfxi_core::Document::from_bytes(staged).expect("reparse the staged legacy note");
        let view = pdfxi_edit::list_annotations(&document, 0)
            .expect("list the annotations")
            .into_iter()
            .find(|view| view.id == "old-signature-note")
            .expect("the legacy note is listed");
        let mut dictionary = document
            .object(view.object)
            .expect("read the note object")
            .as_dictionary()
            .expect("the note is a dictionary")
            .clone();
        dictionary.insert(
            "NM".to_owned(),
            pdfxi_core::Object::String(format!("{SIGNATURE_NOTE_PREFIX}1").into_bytes()),
        );
        // Print only: the older build wrote no Locked bit.
        dictionary.insert("F".to_owned(), pdfxi_core::Object::Integer(4));
        document
            .set_object(view.object, pdfxi_core::Object::Dictionary(dictionary))
            .expect("write the unlocked note back");
        let bytes = document.save().expect("save the legacy document");
        let dir = root.join("../../target/tmp/signing");
        std::fs::create_dir_all(&dir).expect("create the signing temp directory");
        let path = dir.join(format!("legacy-signature-{tag}-{}.pdf", std::process::id()));
        std::fs::write(&path, bytes).expect("write the legacy document");

        let mut app = PdfxiApp::new();
        app.open_document(&path);
        assert!(
            app.state.active_tab_id().is_some(),
            "the legacy document opens"
        );
        (app, path)
    }

    /// BUG-022/TASK-037: an older build's `pdfxi-signature-N` note has no
    /// `/F` Locked flag. The shell must still refuse a drag or Delete without
    /// rewriting the signed bytes, which would append a revision after the
    /// signature.
    #[test]
    fn an_unlocked_signature_note_from_an_older_build_is_refused_by_drag_and_delete() {
        let (app, path) = app_with_unlocked_legacy_signature_note("lock");
        let id = app.state.active_tab_id().expect("an active tab");
        let before = app.sessions.get(&id).expect("session").bytes().to_vec();
        let revision = app.sessions.get(&id).expect("session").revision_count();

        // The signing module's per-frame hook is what applies the view lock.
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_state(|ctx, app| app.signing_dialog_ui(ctx), app);
        harness.run();

        let app = harness.state();
        let entry = app
            .annotations()
            .iter()
            .find(|entry| entry.view.id.starts_with(SIGNATURE_NOTE_PREFIX))
            .expect("the legacy signature note is listed")
            .clone();
        assert!(
            entry.view.is_immutable(),
            "the unlocked note is locked in the annotation view"
        );
        let rect = entry.view.rect;
        let cx = (rect.x0() + rect.x1()) / 2.0;
        let cy = (rect.y0() + rect.y1()) / 2.0;
        let app = harness.state_mut();
        assert!(app.begin_comment_drag_object(0, entry.object, cx, cy));
        app.update_comment_drag(cx + 40.0, cy + 10.0);
        assert!(
            !app.finish_comment_drag(cx + 40.0, cy + 10.0),
            "the legacy signature note must not move"
        );
        assert_eq!(app.status(), "Locked comments cannot be moved");
        assert!(app.begin_comment_drag_object(0, entry.object, cx, cy));
        assert!(!app.finish_comment_drag(cx, cy));
        assert!(app.delete_selected_comment(), "the click still selects");
        assert_eq!(app.status(), "Locked comments cannot be deleted");
        assert_eq!(
            app.sessions.get(&id).expect("session").bytes(),
            before.as_slice(),
            "refusing the edit must not rewrite the signed bytes"
        );
        assert_eq!(
            app.sessions.get(&id).expect("session").revision_count(),
            revision,
            "refusing the edit must not append a revision"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// Sign the real Excel fixture exactly as the UI does and return the bytes.
    ///
    /// Shared by the open-path tests and the capture fixture so all of them
    /// produce the same two-revision signed document.
    fn signed_fixture_bytes() -> Vec<u8> {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let pdf = root.join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let pfx = root.join("../pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx");
        let identity_bytes = std::fs::read(&pfx).expect("the PFX fixture is readable");
        let identity = SigningIdentity::from_pfx(&identity_bytes, "pdfxi-test-pfx")
            .expect("the pinned PFX imports");

        let mut session = DocumentSession::open(&pdf).expect("the fixture opens");
        let media_box = session.document().page(0).expect("page 0").media_box;
        let mut candidate = session.document().clone();
        add_text_note(
            &mut candidate,
            0,
            Point::new(
                (media_box.right - 60.0) as f32,
                (media_box.bottom + 36.0) as f32,
            ),
            "Digitally signed by PDFXI test",
            "PDFXI test",
            "pdfxi-signature-1",
        )
        .expect("the typed appearance is added");
        session
            .edit(|document| {
                *document = candidate;
                Ok(())
            })
            .expect("the appearance is one revision");
        session
            .sign(
                &identity,
                &SignOptions {
                    page_index: 0,
                    field_name: "Signature-1".to_owned(),
                    reason: Some("Test approval".to_owned()),
                    location: Some("Test lab".to_owned()),
                    ..SignOptions::default()
                },
            )
            .expect("the session signs");
        session.bytes().to_vec()
    }

    /// A signed file opened through the normal path shows the chip and the
    /// verification panel without loading an identity or signing again.
    #[test]
    #[ignore = "opens a PDF signed with the pinned PFX fixture"]
    fn signature_is_verified_when_the_signed_document_opens() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dir = root.join("../../target/tmp/signing");
        std::fs::create_dir_all(&dir).expect("create the signing temp directory");
        let path = dir.join(format!("open-signed-{}.pdf", std::process::id()));
        std::fs::write(&path, signed_fixture_bytes()).expect("write the signed PDF");

        let mut app = PdfxiApp::new();
        app.open_document(&path);
        let id = app.state.active_tab_id().expect("the signed file opened");
        assert!(app.signing.verification.is_some());
        assert_eq!(app.signing.verification_tab, Some(id));
        assert!(app.signing.verification_error.is_none());
        assert!(app.signature_badge_visible());
        assert!(
            app.signing.signed_text.contains("PDFXI test"),
            "the reopened appearance comes from the document note: {:?}",
            app.signing.signed_text
        );
        assert!(!app.signing.signed_text.contains("Reader"));

        let _ = std::fs::remove_file(&path);
    }

    /// Write the persistent capture fixture under `target/tmp/signing`.
    ///
    /// Capture-only helper: it signs the real fixture with the pinned PFX and
    /// leaves `capture-signed.pdf` in place for the reviewer's screenshots.
    /// Run with
    /// `cargo test -p pdfxi-app --features ui,pdfium --lib write_signed_capture_fixture -- --ignored`.
    #[test]
    #[ignore = "writes the signed capture fixture with the pinned PFX"]
    fn write_signed_capture_fixture() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dir = root.join("../../target/tmp/signing");
        std::fs::create_dir_all(&dir).expect("create the signing temp directory");
        let path = dir.join("capture-signed.pdf");
        let bytes = signed_fixture_bytes();
        std::fs::write(&path, &bytes).expect("write the signed capture fixture");

        // Reopen the written file so the fixture is a real signed PDF, not a
        // stale copy of an in-memory buffer.
        let pdf = root.join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let original_pages = DocumentSession::open(&pdf)
            .expect("the source fixture opens")
            .document()
            .page_count()
            .expect("page count");
        let reopened = DocumentSession::open(&path).expect("the capture fixture reopens");
        assert_eq!(
            reopened.document().page_count().expect("page count"),
            original_pages
        );
        let verification = verify_signature(reopened.bytes()).expect("the fixture is signed");
        assert_eq!(verification.status(), SignatureStatus::Valid);
        assert!(verification.bytes_match());
        assert!(verification.covers_entire_file());
        eprintln!("capture fixture: {}", path.display());
    }

    #[test]
    fn chain_trust_none_is_reported_as_unverified() {
        assert_eq!(chain_trust_label(None), "identity not verified");
        assert_eq!(chain_trust_label(Some(true)), "trusted anchor");
        assert_eq!(chain_trust_label(Some(false)), "not trusted");
    }

    #[test]
    fn signing_time_formats_utc_and_falls_back_to_seconds() {
        assert_eq!(signing_time_label(Some(0)), "1970-01-01 00:00 UTC");
        assert_eq!(signing_time_label(None), "unknown");
        assert_eq!(
            signing_time_label(Some(u64::MAX)),
            format!("{} (Unix seconds)", u64::MAX)
        );
    }

    /// A unique tracker file under `target/tmp/sign-requests/`.
    fn request_temp_path(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/sign-requests");
        std::fs::create_dir_all(&dir).expect("create the request temp directory");
        dir.join(format!("signing-{}-{tag}-{unique}.tsv", std::process::id()))
    }

    /// Open the Excel fixture and point the card at a temp tracker file.
    fn app_with_request_tracker(tag: &str) -> (PdfxiApp, PathBuf, PathBuf) {
        let pdf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let mut app = PdfxiApp::new();
        app.open_document(&pdf);
        let id = app.state.active_tab_id().expect("the fixture opens");
        let document = app
            .sessions
            .get(&id)
            .and_then(|session| session.path().map(std::path::Path::to_path_buf))
            .expect("the fixture session has a path");
        let path = request_temp_path(tag);
        app.signing.tracker_path = Some(path.clone());
        app.load_sign_request_tracker();
        (app, document, path)
    }

    #[test]
    fn sending_a_signature_request_records_it_and_passes_a_mailto_url() {
        let (mut app, document, path) = app_with_request_tracker("send");
        app.signing.request_recipient = "ada@example.com".to_owned();
        let mut seen = None;
        let result = app.send_signature_request_with(|url| {
            seen = Some(url.to_owned());
            Ok(())
        });
        assert!(result.is_ok(), "unexpected error: {result:?}");
        let url = seen.expect("the launcher receives the mailto URL");
        assert!(url.starts_with("mailto:ada@example.com?subject="));
        assert!(url.contains("Signature%20requested"));

        let loaded = SignRequestTracker::load(path.clone());
        assert_eq!(loaded.all().len(), 1);
        assert_eq!(loaded.pending().count(), 1);
        assert_eq!(loaded.all()[0].recipient(), "ada@example.com");
        assert_eq!(loaded.all()[0].document(), document.as_path());
        assert!(app.signing.request_message.is_empty());
        let _ = std::fs::remove_file(&path);
    }

    /// BUG-161: only one plain address reaches the mail program; anything else
    /// is refused before a program starts and nothing is recorded.
    #[test]
    fn a_request_goes_to_exactly_one_address() {
        let (mut app, _document, path) = app_with_request_tracker("one-address");
        for recipient in [
            "ada@example.com,eve@example.com",
            "ada@example.com?cc=eve",
            "ada",
        ] {
            app.signing.request_recipient = recipient.to_owned();
            let error = app
                .send_signature_request_with(|url| panic!("{url} was opened"))
                .expect_err("refused");
            assert!(error.starts_with("Type one email address"), "{error}");
        }
        app.signing.request_recipient = "Ada <ada@example.com>".to_owned();
        app.signing.request_message = "x".repeat(MAX_MAILTO_CHARS);
        let error = app
            .send_signature_request_with(|url| panic!("{} characters were opened", url.len()))
            .expect_err("too long");
        assert!(error.contains("too long"), "{error}");
        assert!(!path.exists(), "a refused request is not recorded");

        app.signing.request_subject = "Terms & \"more\"".to_owned();
        app.signing.request_message = "50% off? a=b".to_owned();
        let mut seen = String::new();
        app.send_signature_request_with(|url| {
            seen = url.to_owned();
            Ok(())
        })
        .expect("sent");
        assert!(
            seen.starts_with(
                "mailto:ada@example.com?subject=Terms%20%26%20%22more%22&body=50%25%20off%3F%20a%3Db"
            ),
            "{seen}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_failed_mail_launch_records_nothing_and_reports_an_error() {
        let (mut app, _document, path) = app_with_request_tracker("launch-fail");
        app.signing.request_recipient = "ada@example.com".to_owned();
        let result =
            app.send_signature_request_with(|_| Err(std::io::Error::other("no mail client")));
        assert!(result.is_err());
        assert!(app.signing.tracker_error.is_some());
        assert_eq!(
            app.signing.tracker.as_ref().expect("tracker").all().len(),
            0
        );
        assert!(!path.exists(), "a failed launch writes no tracker file");
    }

    /// BUG-160: a real signed return under a new name. The test certificate has
    /// no address, so the app asks instead of guessing, and closes one request.
    #[test]
    fn a_returned_signed_copy_closes_only_the_confirmed_request() {
        let returned = signed_synthetic_document("bug160", None);
        let signed = std::fs::read(&returned).expect("signed copy");
        let original = returned.with_file_name(format!("bug160-{}.pdf", std::process::id()));
        // The unsigned source is the first revision of the signed copy.
        let end = signed
            .windows(5)
            .position(|window| window == b"%%EOF")
            .expect("first revision")
            + 5;
        std::fs::write(&original, &signed[..end]).expect("original");

        let mut app = PdfxiApp::new();
        let path = request_temp_path("bug160");
        app.signing.tracker_path = Some(path.clone());
        app.open_document(&original);
        for recipient in ["ada@example.com", "grace@example.com"] {
            app.signing.request_recipient = recipient.to_owned();
            app.send_signature_request_with(|_| Ok(()))
                .expect("recorded");
        }
        app.open_document(&returned);
        assert_eq!(app.signing.unclear_returns, [1, 2]);
        assert_eq!(app.signing.unclear_tab, app.state.active_tab_id());
        let pending = |app: &PdfxiApp| {
            app.signing
                .tracker
                .as_ref()
                .expect("list")
                .pending()
                .count()
        };
        assert_eq!(pending(&app), 2, "nothing is marked without a decision");

        assert!(app.confirm_signed_request(2));
        assert!(app.signing.unclear_returns.is_empty());
        let saved = SignRequestTracker::load(path.clone());
        let status: Vec<_> = saved.all().iter().map(|request| request.status()).collect();
        assert_eq!(
            status,
            [SignRequestStatus::Pending, SignRequestStatus::Signed]
        );

        // A failed save is reported and the request stays pending.
        std::fs::remove_file(&path).expect("tracker");
        std::fs::create_dir(&path).expect("block the tracker path");
        assert!(!app.confirm_signed_request(1));
        assert!(app.signing.tracker_error.is_some());
        assert_eq!(pending(&app), 1);
        std::fs::remove_dir(&path).expect("unblock");
        for file in [original, returned] {
            std::fs::remove_file(file).expect("cleanup");
        }
    }

    /// Offscreen pictures for the BUG-160 visual review.
    #[test]
    fn unclear_return_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_RETURN_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                for state in ["unclear", "marked", "refused"] {
                    let (mut app, _document, path) = app_with_request_tracker("pictures");
                    app.set_theme_for_picture(theme);
                    for recipient in ["ada@example.com", "grace@example.com"] {
                        app.signing.request_recipient = recipient.to_owned();
                        app.send_signature_request_with(|_| Ok(()))
                            .expect("recorded");
                    }
                    app.signing.open = true;
                    app.signing.unclear_returns = vec![1, 2];
                    app.signing.unclear_tab = app.state.active_tab_id();
                    if state == "marked" {
                        assert!(app.confirm_signed_request(1));
                    }
                    if state == "refused" {
                        app.signing.unclear_returns.clear();
                        app.signing.request_recipient =
                            "ada@example.com, eve@example.com".to_owned();
                        app.send_signature_request_with(|_| Ok(()))
                            .expect_err("two addresses");
                    }
                    let mut hovered = 0;
                    let frame = draw_with_scale(
                        &mut app,
                        egui::vec2(width as f32, 760.0),
                        Some(egui::pos2(if width == 640 { 400.0 } else { 600.0 }, 300.0)),
                        1.0,
                        &mut |app, ctx| {
                            if ctx.input(|i| i.pointer.hover_pos().is_some()) {
                                // The refusal is above the tracked requests.
                                hovered += 1;
                                let back = state == "refused" && hovered == 3;
                                let step = if back { 150.0 } else { -2000.0 };
                                ctx.input_mut(|i| {
                                    i.smooth_scroll_delta.y = if hovered > 3 && state == "refused" {
                                        0.0
                                    } else {
                                        step
                                    };
                                });
                            }
                            app.frame_ui(ctx);
                        },
                    );
                    write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }

    /// Offscreen pictures for the BUG-156 and BUG-184 visual review.
    #[test]
    fn signature_page_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_BADGE_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        let signed = signed_synthetic_pages("pictures", 2, 1, None, "Approved by Pat");
        let unsigned = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/text.pdf");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                for state in ["reopened", "other-tab", "back"] {
                    let mut app = PdfxiApp::new();
                    app.set_theme_for_picture(theme);
                    app.open_document(&signed);
                    let first = app.state.active_tab_id().expect("signed tab");
                    let size = egui::vec2(width as f32, 760.0);
                    if state != "reopened" {
                        // The signed file is seen before the next one opens.
                        draw_with_scale(&mut app, size, None, 1.0, &mut |app, ctx| {
                            app.frame_ui(ctx);
                        });
                        app.open_document(&unsigned);
                    }
                    if state == "back" {
                        app.dispatch(AppCommand::ActivateTab(first), None);
                    }
                    let frame = draw_with_scale(&mut app, size, None, 1.0, &mut |app, ctx| {
                        app.frame_ui(ctx);
                    });
                    write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
                }
            }
        }
        let _ = std::fs::remove_file(signed);
    }

    // -----------------------------------------------------------------------
    // T-0462 / BUG-040 and BUG-046
    // -----------------------------------------------------------------------

    /// A signing appearance that is longer than both the block's 36-character
    /// first line and the label's 41-character preview, so the two painted
    /// strings can never be confused.
    const LONG_APPEARANCE: &str = "Digitally signed by PDFXI geometry check for BUG-046 layout";

    /// Sign a synthetic one-page document and return the written file.
    ///
    /// `rotation` is the page's own `/Rotate`; the signing flow places the
    /// typed appearance note in the bottom-right corner of the MediaBox exactly
    /// as [`PdfxiApp::sign_document`] does.
    fn signed_synthetic_document(tag: &str, rotation: Option<i64>) -> PathBuf {
        signed_synthetic_pages(tag, 1, 0, rotation, LONG_APPEARANCE)
    }

    /// The same for a document with `pages` pages, signed on `page`.
    fn signed_synthetic_pages(
        tag: &str,
        pages: usize,
        page: usize,
        rotation: Option<i64>,
        text: &str,
    ) -> PathBuf {
        use crate::ui::shell::session::test_support;
        use pdfxi_core::Document;
        use pdfxi_core::pages::PagePlan;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let pfx = root.join("../pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx");
        let identity = SigningIdentity::from_pfx(
            &std::fs::read(&pfx).expect("the PFX fixture is readable"),
            "pdfxi-test-pfx",
        )
        .expect("the pinned PFX imports");
        let mut bytes = test_support::pdf_with_boxes([0, 0, 612, 792], None, rotation);
        for _ in 1..pages {
            let next = Document::from_bytes(test_support::pdf_with_boxes(
                [0, 0, 612, 792],
                None,
                rotation,
            ))
            .expect("one more page");
            bytes = Document::from_bytes(bytes)
                .expect("the pages so far")
                .apply_page_plan(&PagePlan::merge(vec![next]))
                .expect("the pages are joined");
        }
        let mut session = DocumentSession::open_bytes(&bytes).expect("the synthetic page opens");
        let mut candidate = session.document().clone();
        add_text_note(
            &mut candidate,
            page,
            Point::new(552.0, 36.0),
            text,
            "PDFXI test",
            "pdfxi-signature-1",
        )
        .expect("the typed appearance is added");
        session
            .edit(|document| {
                *document = candidate;
                Ok(())
            })
            .expect("the appearance is one revision");
        session
            .sign(
                &identity,
                &SignOptions {
                    page_index: page,
                    field_name: "Signature-1".to_owned(),
                    ..SignOptions::default()
                },
            )
            .expect("the session signs");
        let dir = root.join("../../target/tmp/signing");
        std::fs::create_dir_all(&dir).expect("create the signing temp directory");
        let path = dir.join(format!("t0462-{tag}-{}.pdf", std::process::id()));
        std::fs::write(&path, session.bytes()).expect("write the signed file");
        path
    }

    /// The canvas preview a comment label draws for `contents`, mirroring the
    /// comments overlay's truncation.
    fn snippet_of(contents: &str) -> String {
        let flat = contents.split_whitespace().collect::<Vec<_>>().join(" ");
        if flat.chars().count() <= 42 {
            return flat;
        }
        let mut trimmed: String = flat.chars().take(41).collect();
        trimmed.push('…');
        trimmed
    }

    /// Open a signed synthetic document and return the app and the file path.
    fn app_with_signed_synthetic(tag: &str, rotation: Option<i64>) -> (PdfxiApp, PathBuf) {
        let path = signed_synthetic_document(tag, rotation);
        let mut app = PdfxiApp::new();
        app.open_document(&path);
        assert!(
            app.signing.verification.is_some(),
            "the signed file verifies"
        );
        assert!(app.signature_badge_visible(), "the E-signed badge is shown");
        (app, path)
    }

    /// Sign a synthetic page whose typed appearance note already has a reply.
    ///
    /// A reply under a locked root cannot be created through the shell (replying
    /// is refused once the root is locked), so the fixture builds it in the
    /// document before signing.
    fn signed_synthetic_with_reply(tag: &str) -> (PdfxiApp, PathBuf) {
        use crate::ui::shell::session::test_support;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let pfx = root.join("../pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx");
        let identity = SigningIdentity::from_pfx(
            &std::fs::read(&pfx).expect("the PFX fixture is readable"),
            "pdfxi-test-pfx",
        )
        .expect("the pinned PFX imports");
        let bytes = test_support::pdf_with_boxes([0, 0, 612, 792], None, None);
        let mut session = DocumentSession::open_bytes(&bytes).expect("the synthetic page opens");
        let mut candidate = session.document().clone();
        add_text_note(
            &mut candidate,
            0,
            Point::new(552.0, 36.0),
            LONG_APPEARANCE,
            "PDFXI test",
            "pdfxi-signature-1",
        )
        .expect("the typed appearance is added");
        pdfxi_edit::reply_to(
            &mut candidate,
            0,
            "pdfxi-signature-1",
            "a reply under the locked root",
            "Reviewer",
        )
        .expect("the reply is added");
        session
            .edit(|document| {
                *document = candidate;
                Ok(())
            })
            .expect("the appearance and reply are one revision");
        session
            .sign(
                &identity,
                &SignOptions {
                    page_index: 0,
                    field_name: "Signature-1".to_owned(),
                    ..SignOptions::default()
                },
            )
            .expect("the session signs");
        let dir = root.join("../../target/tmp/signing");
        std::fs::create_dir_all(&dir).expect("create the signing temp directory");
        let path = dir.join(format!("t0462-{tag}-{}.pdf", std::process::id()));
        std::fs::write(&path, session.bytes()).expect("write the signed file");
        let mut app = PdfxiApp::new();
        app.open_document(&path);
        assert!(app.signature_badge_visible(), "the signed file verifies");
        (app, path)
    }

    /// The canvas layout an overlay test draws through.
    fn overlay_layout(width_pt: f32, height_pt: f32, zoom: f32) -> crate::canvas::CanvasLayout {
        crate::canvas::CanvasLayout::standard(
            crate::ViewMode::SinglePage,
            crate::Zoom::custom(zoom),
            crate::canvas::CanvasSize::new(1000.0, 900.0),
            &[crate::PageSize::new(width_pt, height_pt)],
        )
    }

    /// Every text run painted through a canvas overlay, with its galley rect.
    fn painted_texts(harness: &Harness<'_, PdfxiApp>) -> Vec<(String, egui::Rect)> {
        harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.job.text.clone(),
                    egui::Rect::from_min_size(text.pos, text.galley.size()),
                )),
                _ => None,
            })
            .collect()
    }

    /// Every text run whose painter clip is not inside `rect`.
    #[cfg(feature = "pdfium")]
    fn texts_escaping_clip(harness: &Harness<'_, PdfxiApp>, rect: egui::Rect) -> Vec<String> {
        harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text)
                    if !rect.contains_rect(clipped.clip_rect)
                        || !clipped.clip_rect.contains_rect(rect) =>
                {
                    Some(format!(
                        "{:?} clip {:?} outside {rect:?}",
                        text.galley.job.text, clipped.clip_rect
                    ))
                }
                _ => None,
            })
            .collect()
    }

    /// A harness that paints one canvas overlay pass at the page origin.
    fn overlay_harness(
        app: PdfxiApp,
        layout: crate::canvas::CanvasLayout,
        badge: bool,
        overlay: bool,
    ) -> Harness<'static, PdfxiApp> {
        Harness::builder()
            .with_size(egui::vec2(1000.0, 900.0))
            .build_state(
                move |ctx, app| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            if overlay {
                                app.comment_overlay_ui(ui, &layout, egui::Pos2::ZERO, 0.0);
                            }
                            if badge {
                                app.signature_badge_ui(ui, &layout, egui::Pos2::ZERO, 0.0);
                            }
                        });
                },
                app,
            )
    }

    /// BUG-040: a `/Widget` signature field is not a review comment and must
    /// not be a Comments row, while the typed appearance note is.
    #[test]
    fn a_signed_document_lists_only_comment_rows() {
        let (app, path) = app_with_signed_synthetic("comment-rows", None);
        let widgets = app
            .annotations()
            .iter()
            .filter(|entry| {
                entry
                    .view
                    .subtype
                    .as_pdf_name()
                    .eq_ignore_ascii_case("Widget")
            })
            .count();
        assert_eq!(widgets, 0, "a /Widget field must not be a comment row");
        assert_eq!(
            app.annotation_count(),
            1,
            "only the typed note is a comment"
        );
        assert_eq!(app.comments_badge(), Some(1));
        let note = app
            .annotations()
            .iter()
            .find(|entry| entry.view.id.starts_with(SIGNATURE_NOTE_PREFIX))
            .expect("the typed appearance note is listed");
        assert!(
            note.view.is_immutable(),
            "the signature note is locked at creation"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// BUG-040: ticking Resolved on a locked signature row must refuse with a
    /// status, append no revision, leave the signed bytes alone and keep the
    /// E-signed badge. The refusal must not need a frame: no harness is built
    /// here, so the per-frame `lock_legacy_signature_notes` hook never runs.
    #[test]
    fn resolved_on_a_signed_document_refuses_and_keeps_the_badge() {
        let (mut app, path) = app_with_signed_synthetic("resolved", None);
        let id = app.state.active_tab_id().expect("the signed file opened");
        let before_bytes = app.sessions[&id].bytes().to_vec();
        let before_revisions = app.sessions[&id].revision_count();
        let before_undo = app.can_undo();
        let before_dirty = app.sessions[&id].is_dirty();
        let note = app
            .annotations()
            .iter()
            .find(|entry| entry.view.id.starts_with(SIGNATURE_NOTE_PREFIX))
            .cloned()
            .expect("the typed appearance note is listed");
        let handle = annotation_handle(note.page, note.object);

        app.set_annotation_resolved(note.page, &handle, true);
        assert_eq!(
            app.status(),
            "Locked comments cannot be changed",
            "a locked row must refuse Resolved with a clear status"
        );
        assert!(
            app.comments_error()
                .is_some_and(|message| message.to_lowercase().contains("locked")),
            "the refusal explains itself: {:?}",
            app.comments_error()
        );
        assert_eq!(app.sessions[&id].bytes(), before_bytes, "bytes unchanged");
        assert_eq!(
            app.sessions[&id].revision_count(),
            before_revisions,
            "no revision appended"
        );
        assert_eq!(app.can_undo(), before_undo, "undo state unchanged");
        assert_eq!(
            app.sessions[&id].is_dirty(),
            before_dirty,
            "the document stays clean"
        );
        assert!(
            app.signature_badge_visible(),
            "the E-signed badge survives a refused Resolved"
        );

        // A content edit and a reply are refused the same way.
        app.update_annotation_contents(note.page, &handle, "changed by a test");
        assert_eq!(app.status(), "Locked comments cannot be changed");
        assert_eq!(app.sessions[&id].bytes(), before_bytes, "bytes unchanged");
        app.reply_to_annotation(note.page, &handle, "a reply that must not land");
        assert_eq!(app.sessions[&id].revision_count(), before_revisions);
        assert!(app.signature_badge_visible());

        let _ = std::fs::remove_file(&path);
    }

    /// BUG-040: a legacy `pdfxi-signature-N` note written without `/F` Locked
    /// must still refuse a Resolved tick before any frame has drawn the lock.
    #[test]
    fn a_legacy_signature_note_refuses_resolved_before_a_frame() {
        let (mut app, path) = app_with_unlocked_legacy_signature_note("resolved-no-frame");
        let id = app.state.active_tab_id().expect("an active tab");
        let before_bytes = app.sessions[&id].bytes().to_vec();
        let before_revisions = app.sessions[&id].revision_count();
        let note = app
            .annotations()
            .iter()
            .find(|entry| entry.view.id.starts_with(SIGNATURE_NOTE_PREFIX))
            .cloned()
            .expect("the legacy signature note is listed");
        assert!(
            !note.view.is_immutable(),
            "precondition: the per-frame lock has not run yet"
        );
        let handle = annotation_handle(note.page, note.object);

        app.set_annotation_resolved(note.page, &handle, true);

        assert_eq!(app.status(), "Locked comments cannot be changed");
        assert_eq!(app.sessions[&id].bytes(), before_bytes, "bytes unchanged");
        assert_eq!(app.sessions[&id].revision_count(), before_revisions);
        let _ = std::fs::remove_file(&path);
    }

    /// BUG-046: the chip must draw its check mark with vector lines. The
    /// bundled font has no `✓`, so a text glyph showed as an empty square.
    #[test]
    fn the_signature_chip_draws_a_vector_check_mark() {
        let (app, path) = app_with_signed_synthetic("chip-glyph", None);
        let layout = overlay_layout(612.0, 792.0, 1.0);
        let mut harness = overlay_harness(app, layout, true, false);
        harness.run_steps(2);

        let texts = painted_texts(&harness);
        assert!(
            texts.iter().all(|(text, _)| !text.contains('✓')),
            "no missing-glyph character may be painted: {texts:?}"
        );
        assert!(
            texts.iter().any(|(text, _)| text.contains("E-signed")),
            "the chip keeps its readable label: {texts:?}"
        );
        // The icon pen draws a stroked path as its segments plus round discs,
        // so the vector check is a pair of white line segments with white
        // vertex discs - never a text glyph.
        let shapes = &harness.output().shapes;
        let check_segments = shapes
            .iter()
            .filter(|clipped| {
                matches!(&clipped.shape, egui::Shape::LineSegment { stroke, .. }
                    if stroke.color == egui::Color32::WHITE)
            })
            .count();
        let check_discs = shapes
            .iter()
            .filter(|clipped| {
                matches!(&clipped.shape, egui::Shape::Circle(circle)
                    if circle.fill == egui::Color32::WHITE)
            })
            .count();
        assert!(
            check_segments >= 2 && check_discs >= 1,
            "the check mark is drawn as a vector path, not a font glyph \
             ({check_segments} segments, {check_discs} discs)"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// BUG-046: the canvas label of the signature note covered the signature
    /// block. While the block is drawn, the note's comment label stays hidden.
    #[test]
    fn the_signature_note_does_not_get_a_comment_label_over_the_block() {
        let (app, path) = app_with_signed_synthetic("label-hidden", None);
        let label = snippet_of(LONG_APPEARANCE);
        let layout = overlay_layout(612.0, 792.0, 1.0);
        let mut harness = overlay_harness(app, layout, true, true);
        harness.run_steps(2);

        let texts = painted_texts(&harness);
        assert!(
            texts.iter().all(|(text, _)| text != &label),
            "the signature note's comment label {label:?} must not be painted"
        );
        // The block itself still shows the appearance, truncated to its line.
        assert!(
            texts
                .iter()
                .any(|(text, _)| text.starts_with("Digitally signed by PDFXI")),
            "the signature block keeps its appearance line: {texts:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// BUG-046: the block moves off a signature note icon that shares its
    /// corner, and stays put when the note is elsewhere.
    #[test]
    fn the_signature_block_shifts_clear_of_the_note_icon() {
        let (width, height) = (612.0_f32, 792.0_f32);
        let block = signature_block_local(width, height);
        let to_rect = |rect: crate::canvas::CanvasRect| {
            egui::Rect::from_min_size(
                egui::pos2(rect.x, rect.y),
                egui::vec2(rect.width, rect.height),
            )
        };
        let note = crate::canvas::CanvasRect::new(block.x + 20.0, block.y + 10.0, 24.0, 24.0);
        let moved = signature_block_clear_of(block, note, width, height);
        assert_ne!(moved, block, "an overlapping note forces a shift");
        assert!(
            !to_rect(moved).intersects(to_rect(note)),
            "the shifted block {moved:?} still covers the note {note:?}"
        );
        assert!(
            moved.x >= 0.0
                && moved.y >= 0.0
                && moved.x + moved.width <= width
                && moved.y + moved.height <= height,
            "the shifted block stays inside the page: {moved:?}"
        );

        let far = crate::canvas::CanvasRect::new(0.0, 0.0, 24.0, 24.0);
        assert_eq!(
            signature_block_clear_of(block, far, width, height),
            block,
            "a note away from the block never moves it"
        );
    }

    /// BUG-046: the block's fonts follow the on-screen scale, so a low zoom
    /// cannot paint a full-size title into a few-point-tall box.
    #[test]
    fn signature_block_fonts_follow_the_screen_scale() {
        assert_eq!(signature_block_fonts(1.0), (10.0, 8.5));
        let (title, detail) = signature_block_fonts(0.25);
        assert!(title < 10.0 && detail < 8.5, "low zoom shrinks the text");
        assert!(title >= 1.0 && detail >= 1.0, "the text keeps a floor");
        let (clamped_title, _) = signature_block_fonts(4.0);
        assert_eq!(clamped_title, 10.0, "a zoomed-in block never grows past 1x");
    }

    /// BUG-040 review: every row of a locked thread refuses Resolved, including
    /// a reply row whose own flags are clear but whose thread root is locked.
    #[test]
    fn a_reply_row_under_a_locked_root_cannot_be_resolved_from_the_panel() {
        let (app, path) = signed_synthetic_with_reply("panel-locked-reply");
        assert_eq!(
            app.annotation_count(),
            2,
            "the locked root and its reply are comment rows"
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(
                |ui, app| app.comments_panel_ui(ui, crate::design::Palette::for_mode(app.theme)),
                app,
            );
        harness.run_steps(2);
        let boxes: Vec<_> = harness
            .query_all_by_role(egui::accesskit::Role::CheckBox)
            .collect();
        assert_eq!(boxes.len(), 2, "one Resolved control per comment row");
        assert!(
            boxes.iter().all(|node| node.accesskit_node().is_disabled()),
            "every row of a locked thread must refuse Resolved"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// BUG-046: at low zoom the fixed-size block fonts overflowed the block.
    /// Every painted run must be scaled or clipped to the block, on a rotated
    /// page too. Needs the native renderer for the measured page size.
    #[cfg(feature = "pdfium")]
    #[test]
    fn signature_block_text_stays_inside_the_block_at_low_zoom() {
        for rotation in [None, Some(90)] {
            let tag = match rotation {
                None => "low-zoom",
                Some(_) => "low-zoom-rotated",
            };
            let (app, path) = app_with_signed_synthetic(tag, rotation);
            let page = app.signing.page;
            let page_size = app.page_sizes[page];
            let zoom = 0.25;
            let layout = overlay_layout(page_size.width_pt, page_size.height_pt, zoom);
            let block = signature_block_local(page_size.width_pt, page_size.height_pt);
            let mapped = layout
                .page_rect_to_canvas(page, block)
                .expect("the block maps through the page");
            let block_rect = egui::Rect::from_min_size(
                egui::pos2(mapped.x, mapped.y),
                egui::vec2(mapped.width, mapped.height),
            );
            let mut harness = overlay_harness(app, layout, true, false);
            harness.run_steps(2);

            let escaping = texts_escaping_clip(&harness, block_rect);
            assert!(
                escaping.is_empty(),
                "rotation {rotation:?}: block text escapes the block {block_rect:?}: {escaping:?}"
            );
            let _ = std::fs::remove_file(&path);
        }
    }
}
