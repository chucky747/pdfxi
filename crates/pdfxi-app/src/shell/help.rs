//! Help window: genuine local guide sections, task topics and the bundled docs folder.

use crate::design::Palette;
use crate::design::typography::TypeRole;
use crate::ui::{AppCommand, PdfxiApp};

/// The "Privacy: what leaves this machine" help section.
///
/// Kept as one string so the wording can be tested against the live assistant
/// design (ADR 0013): the assistant connects only on demand and sends the
/// question plus a bounded, fenced document excerpt to the local service.
pub(crate) const PRIVACY_TEXT: &str = "The library, recent files, stars and display name are local files. The AI assistant is \
     live and connects only when you ask it to. Each question is sent with a bounded excerpt of \
     the open document (at most 24,000 characters, with the page range) to the local OpenCode \
     service, and to no other network destination. The assistant session has no shell, file or \
     network tools, and the excerpt is marked as untrusted data. You can disconnect at any time \
     from the assistant panel.";

/// The keyboard list shown in the Help window.
///
/// One string so the window, the tests and the user guide cannot drift apart on
/// the `F1` entry.
pub(crate) const KEYBOARD_SHORTCUTS_TEXT: &str = "F1 help, Ctrl+Shift+L app log, Ctrl+N open, Ctrl+F find, \
     Ctrl+W close the tab, Ctrl+Tab switch tabs, Ctrl+0 fit page, Ctrl+1 actual size, \
     Ctrl+2 fit width, Ctrl+= / Ctrl+- zoom, Ctrl+R rotate, Ctrl+Shift+R rotate back.";

/// The "Themes and window controls" help section.
pub(crate) const THEMES_TEXT: &str = "The gear menu switches between light, dark and the system theme, and \
     between Windows and macOS caption buttons. The choice is remembered.";

/// A task-oriented help topic, reachable from the Help window and from a dialog.
///
/// The topics are short workflow descriptions, not reference pages: each one
/// names the key controls a user needs for that job. [`HelpTopic::ALL`] is the
/// single ordering the window and the tests share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTopic {
    /// Opening, saving and closing a document.
    GettingStarted,
    /// Editing page text without changing the page first.
    EditText,
    /// Placing, moving and deleting a page comment.
    Comments,
    /// Placing a typed, drawn or image signature.
    PlaceSignature,
    /// Requesting a signature and supplying a certificate identity.
    RequestSignature,
    /// Filling, resetting and flattening AcroForm fields.
    Forms,
    /// Removing content with redaction, and sanitizing a document.
    Redact,
}

impl HelpTopic {
    /// Every topic, in the order the Help window lists them.
    pub const ALL: [Self; 7] = [
        Self::GettingStarted,
        Self::EditText,
        Self::Comments,
        Self::PlaceSignature,
        Self::RequestSignature,
        Self::Forms,
        Self::Redact,
    ];

    /// Stable identifier, used by tests and by the user-guide anchors.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::GettingStarted => "getting-started",
            Self::EditText => "edit-text",
            Self::Comments => "comments",
            Self::PlaceSignature => "place-signature",
            Self::RequestSignature => "request-signature",
            Self::Forms => "forms",
            Self::Redact => "redact",
        }
    }

    /// Heading shown in the Help window.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::GettingStarted => "Getting started",
            Self::EditText => "Task: edit text",
            Self::Comments => "Task: comment on a page",
            Self::PlaceSignature => "Task: place a signature",
            Self::RequestSignature => "Task: request a signature",
            Self::Forms => "Task: fill a form",
            Self::Redact => "Task: redact",
        }
    }

    /// Concise task text: the workflow and its key controls.
    #[must_use]
    pub const fn body(self) -> &'static str {
        match self {
            Self::GettingStarted => {
                "Open a PDF from Home, Files, Recent, Starred or the Open button; \
                 you can also drop a file on the window. Each document gets its own tab, and \
                 Save writes back to the same file while Save As writes a copy."
            }
            Self::EditText => {
                "Open Edit PDF, choose Edit text, then click a line on the page; the words \
                 become an editable box, one row for each line, and Apply text writes the lines you \
                 changed. Entering edit \
                 text changes nothing by itself: the original fonts, spacing, colours and \
                 highlight annotations stay until you apply an edit. A page with a real text \
                 layer is edited directly and never sent to OCR. Text drawn inside a form XObject \
                 is not editable in place: the status says so, because that text has no editable \
                 run model and a click cannot open the editor. Automatic OCR runs only on a page \
                 that paints just image XObjects: a scan wrapped in a form XObject, a page with a \
                 background fill or other vector art, and a page whose content cannot be \
                 inspected are refused, and the status names Recognize text and Make page \
                 editable (that replaces the page content); a blank page has nothing to preserve. \
                 Drag to move an object, drag a corner to resize it, and Delete removes the \
                 selected object."
            }
            Self::Comments => {
                "Choose the comment tool and move over the page: the pointer becomes a crosshair \
                 and a translucent marker previews where the note will land. Click to open Add \
                 comment, type the text and press Save; the note is drawn with a short readable \
                 preview. Drag a placed note to move it, click it to select it, and press Delete \
                 (or use Delete in its thread) to remove only that comment. The thread also \
                 carries replies, Resolve/Reopen and Edit; Escape or another tool puts the \
                 comment tool away."
            }
            Self::PlaceSignature => {
                "Open Place signature and pick Type, Draw or Image. Move over the page before you \
                 click: a ghost rectangle shows where the signature will land, and a click places \
                 it there. Type a name and press Place typed signature, draw in the box and press \
                 Place drawn signature, or choose an image file and press Place image signature. \
                 After placing, drag the stamp or ink on the page to move it; Escape or a tool \
                 switch puts placement away."
            }
            Self::RequestSignature => {
                "Open Request signature, fill Recipient email, Subject and Message, then press \
                 Send request: PDFXI prepares the document and opens your own mail client with \
                 the request. Signing a document yourself needs a certificate: choose a PKCS#12 \
                 container (.pfx or .p12, the usual Windows PFX name) that holds your certificate \
                 and private key, type its container password, press Load identity and then Sign. \
                 Requests you sent are listed under Tracked requests with their status, and \
                 nothing is uploaded: the request travels through your mail client."
            }
            Self::Forms => {
                "Open Fill & Sign to see the AcroForm fields on the page; click a field to edit it \
                 or press Tab and Shift+Tab to move between fields. Enter commits a text or choice \
                 edit and Escape cancels it, while a read-only field refuses the edit and says \
                 why. Reset restores every mutable field to its default value as one undoable \
                 step, and Flatten merges the appearances into the page and removes the form after \
                 a confirmation. Form data can be exported and imported as FDF or XFDF."
            }
            Self::Redact => {
                "Select the text to remove on the page, then press Redact current selection in the \
                 Redact and sanitize card. Redaction removes the marked content from the file; it \
                 is not a cover, and PDFXI re-extracts text and page images afterwards and writes \
                 no output when the verification is not clean. Sanitize separately strips \
                 metadata, XMP, attachments and JavaScript with the same verified rewrite. \
                 Encrypted documents must be decrypted first."
            }
        }
    }
}

impl PdfxiApp {
    /// Shut the Help window and forget its topic and pending scroll.
    ///
    /// Every close path uses this: the window's own X button, `CloseHelp`,
    /// entering presentation mode and leaving it. Clearing the topic keeps a
    /// later plain `F1`/OpenHelp at the top instead of re-opening an old task.
    pub(crate) fn close_help(&mut self) {
        self.help_open = false;
        self.help_topic = None;
        self.help_scroll_pending = false;
    }

    /// Open the Help window with `topic` scrolled to and highlighted.
    ///
    /// This is the single entry point every dialog Help control uses. It sets
    /// both the open flag and the topic, so a topic can never be left selected
    /// while the window is shut.
    pub(crate) fn open_help_topic(&mut self, topic: HelpTopic) {
        self.dispatch(AppCommand::OpenHelp, None);
        self.help_topic = Some(topic);
        self.help_scroll_pending = true;
    }

    /// Draw the help window while it is open.
    pub(crate) fn help_window_ui(&mut self, ctx: &egui::Context) {
        if !self.help_open {
            return;
        }
        let palette = Palette::for_mode(self.theme);
        let accent = palette.accent;
        let mut open = self.help_open;
        // Scrolling is requested once, on the frame the topic was opened, so the
        // scroll area stays usable afterwards.
        let scroll_pending = std::mem::take(&mut self.help_scroll_pending);
        let mut scrolled = false;
        // BUG-016: the window is bounded and scrolls, and the task topics come
        // before the long privacy text, so opening Help shows the topics
        // without hunting for a scrollbar. BUG-071: the bound is the page rect,
        // so Help never covers the rail, title bar or bottom bar.
        let page = super::widgets::page_card_area(ctx);
        let body_height = super::widgets::card_body_height(page, 80.0);
        let narrow = page.width() < 240.0;
        let window = egui::Window::new(if narrow { "Help" } else { "PDFXI help" })
            .id(egui::Id::new("PDFXI help"))
            .open(&mut open)
            .resizable(true)
            .collapsible(false)
            .default_pos(page.min)
            .default_width(super::widgets::card_window_width(page))
            .max_width(super::widgets::card_window_width(page))
            .max_height(page.height())
            .constrain_to(page)
            .show(ctx, |ui| {
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                super::widgets::card_scroll("help-body", body_height).show(ui, |ui| {
                    let starting = HelpTopic::GettingStarted;
                    ui.label(TypeRole::Body.strong_in(ui, starting.title()));
                    ui.label(starting.body());

                    ui.separator();
                    ui.label(TypeRole::Body.strong_in(ui, "Task topics"));
                    for topic in HelpTopic::ALL {
                        if topic == HelpTopic::GettingStarted {
                            // The opening section above already covers it.
                            continue;
                        }
                        let active = self.help_topic == Some(topic);
                        let title = TypeRole::Body.strong_in(ui, topic.title());
                        let title = if active { title.color(accent) } else { title };
                        let mut header = egui::CollapsingHeader::new(title)
                            .id_salt(topic.id())
                            .default_open(active);
                        if active {
                            header = header.open(Some(true));
                        }
                        let response = header.show(ui, |ui| {
                            ui.label(topic.body());
                        });
                        if active && scroll_pending && !scrolled {
                            response
                                .header_response
                                .scroll_to_me(Some(egui::Align::Center));
                            scrolled = true;
                        }
                    }

                    ui.separator();
                    for (title, body) in [
                        ("Keyboard shortcuts", KEYBOARD_SHORTCUTS_TEXT),
                        ("Themes and window controls", THEMES_TEXT),
                    ] {
                        ui.label(TypeRole::Body.strong_in(ui, title));
                        ui.label(body);
                        ui.add_space(6.0);
                    }
                    // The long privacy paragraph is reference material, not
                    // a task, so it starts collapsed and cannot push the
                    // task topics out of the opening view.
                    let privacy = egui::CollapsingHeader::new(if narrow {
                        "Privacy"
                    } else {
                        "Privacy: what leaves this machine"
                    })
                    .id_salt("privacy")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.label(PRIVACY_TEXT);
                    });
                    if narrow {
                        super::widgets::accessible_name(
                            &privacy.header_response,
                            "Privacy: what leaves this machine",
                        );
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    // The full label sets the window's minimum width in a wide
                    // page. A narrow page needs the short label, or the two
                    // buttons make the card wider than the page itself.
                    let guide = if narrow { "Guide" } else { "Open user guide" };
                    let log = if narrow { "Log" } else { "App log" };
                    let guide_button = super::widgets::shell_button(
                        ui,
                        palette,
                        guide,
                        crate::design::ButtonKind::Normal,
                    );
                    if narrow {
                        super::widgets::accessible_name(&guide_button, "Open user guide");
                    }
                    if guide_button.clicked() {
                        self.dispatch(AppCommand::OpenUserGuide, Some(ui.ctx()));
                    }
                    let log_button = super::widgets::shell_button(
                        ui,
                        palette,
                        log,
                        crate::design::ButtonKind::Normal,
                    );
                    if narrow {
                        super::widgets::accessible_name(&log_button, "App log");
                    }
                    if log_button.clicked() {
                        self.dispatch(AppCommand::OpenAppLog, Some(ui.ctx()));
                    }
                });
            });
        if narrow && let Some(window) = &window {
            super::widgets::accessible_window_name(&window.response, "PDFXI help");
        }
        if !open {
            self.close_help();
        } else {
            self.help_open = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn privacy_text_describes_the_live_bounded_excerpt_path() {
        let text = PRIVACY_TEXT.to_ascii_lowercase();
        for phrase in [
            "is live",
            "connects only when you ask",
            "24,000 characters",
            "page range",
            "local opencode service",
            "no other network destination",
            "no shell, file or network tools",
            "disconnect at any time",
        ] {
            assert!(text.contains(phrase), "privacy text is missing {phrase:?}");
        }
        assert!(
            !text.contains("not enabled in this build"),
            "the assistant is live; the old placeholder wording must be gone"
        );
        assert!(!text.contains("nothing leaves this machine today"));
    }

    /// DESIGN.md 10 / anti-pattern 14: shortcut copy names the real binding.
    /// The shell opens on Ctrl+N; the old Ctrl+O hint was stale.
    #[test]
    fn shortcut_copy_names_the_real_open_binding() {
        assert!(
            KEYBOARD_SHORTCUTS_TEXT.contains("Ctrl+N open"),
            "the Help list must name Ctrl+N: {KEYBOARD_SHORTCUTS_TEXT}"
        );
        assert!(
            !KEYBOARD_SHORTCUTS_TEXT.contains("Ctrl+O"),
            "the stale Ctrl+O hint must be gone: {KEYBOARD_SHORTCUTS_TEXT}"
        );
    }

    /// The Help window renders every topic the dialogs link to, and lists F1.
    #[test]
    fn help_window_lists_every_task_topic_and_the_f1_shortcut() {
        let mut app = PdfxiApp::new();
        app.open_help_topic(HelpTopic::Comments);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 720.0))
            .build_state(|ctx, app| app.help_window_ui(ctx), app);
        harness.run();

        for topic in HelpTopic::ALL {
            harness.get_by_label(topic.title());
        }
        harness.get_by_label_contains("F1 help");
        harness.get_by_label_contains("crosshair");
        harness.get_by_label("Task topics");
        harness.get_by_label("Open user guide");
        harness.get_by_label("App log");
        assert_eq!(
            harness.state().help_topic(),
            Some(HelpTopic::Comments),
            "the topic opened by the dialog stays highlighted"
        );
    }

    /// Each task body names the controls a user needs for that workflow.
    #[test]
    fn task_topics_name_the_workflow_and_its_key_controls() {
        fn body(topic: HelpTopic) -> String {
            topic.body().to_ascii_lowercase()
        }
        fn assert_phrases(topic: HelpTopic, phrases: &[&str]) {
            let text = body(topic);
            for phrase in phrases {
                assert!(
                    text.contains(phrase),
                    "{:?} is missing {phrase:?}",
                    topic.title()
                );
            }
        }

        // BUG-010: edit text is non-destructive; a text page is edited directly
        // and only an image-only page may start automatic OCR.
        assert_phrases(
            HelpTopic::EditText,
            &[
                "edit text",
                "changes nothing by itself",
                "highlight",
                "real text layer",
                "form xobject",
                "not editable in place",
                "background fill",
                "blank page",
                "recognize text",
                "make page editable",
                "replaces the page content",
                "delete",
            ],
        );
        // BUG-011: crosshair, preview, drag and Delete.
        assert_phrases(
            HelpTopic::Comments,
            &["crosshair", "preview", "drag", "delete", "add comment"],
        );
        // BUG-012: click placement with a preview, then a post-placement drag.
        assert_phrases(
            HelpTopic::PlaceSignature,
            &[
                "ghost rectangle",
                "places it there",
                "place typed signature",
                "place drawn signature",
                "drag",
            ],
        );
        // BUG-013: the request wording and the PKCS#12/PFX identity.
        assert_phrases(
            HelpTopic::RequestSignature,
            &[
                "request signature",
                "pkcs#12",
                ".pfx",
                "certificate",
                "container password",
                "tracked requests",
            ],
        );
        assert_phrases(
            HelpTopic::Forms,
            &["fill & sign", "tab", "reset", "flatten", "fdf"],
        );
        // Redaction removes content and must not be described as a cover.
        assert_phrases(
            HelpTopic::Redact,
            &[
                "redact current selection",
                "removes the marked content",
                "not a cover",
                "sanitize",
            ],
        );
    }

    #[test]
    fn every_task_topic_has_a_unique_stable_id() {
        let mut ids = std::collections::BTreeSet::new();
        for topic in HelpTopic::ALL {
            assert!(ids.insert(topic.id()), "duplicate id {:?}", topic.id());
            assert!(
                topic
                    .id()
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '-'),
                "{:?} is not anchor-safe",
                topic.id()
            );
            let starting = topic == HelpTopic::GettingStarted;
            assert_eq!(
                topic.title().starts_with("Task: "),
                !starting,
                "{:?} must be a task heading",
                topic.title()
            );
        }
    }
}
