//! Comments and markup: rail badge, side panel, page popup, note and highlight.
//!
//! All PDF mutation goes through `pdfxi_edit::document_annotations` on a clone
//! of the active session's document, which is then committed as one
//! `DocumentSession::edit`. That makes every action undoable and saved with the
//! document, and it keeps the shell free of annotation semantics.

use pdfxi_edit::{
    AnnotationKind, AnnotationState, AnnotationSubtype, AnnotationView, NOTE_ICON_SIZE, Point,
    Rect, add_highlight, add_squiggly, add_strikeout, add_text_note, add_underline,
    delete_annotation, list_annotations, move_annotation, reply_to, set_state, update_contents,
};
use pdfxi_security::Permission;

use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

use crate::canvas::{CanvasLayout, CanvasRect};
use crate::design::{Icon, Palette, icon};
use crate::ui::{AppCommand, HelpTopic, PdfxiApp, screen_to_canvas};

/// One annotation in the open document, with its zero-based page.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotationEntry {
    /// Zero-based page that owns the annotation.
    pub page: usize,
    /// The annotation as the library reads it.
    pub view: AnnotationView,
}

/// The text-markup tools the shell can apply to a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkupKind {
    /// Translucent yellow highlight.
    Highlight,
    /// A line under the text.
    Underline,
    /// A line through the text.
    Strikeout,
    /// A wavy line under the text.
    Squiggly,
}

impl MarkupKind {
    /// Button and hint label.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Highlight => "Highlight",
            Self::Underline => "Underline",
            Self::Strikeout => "Strikeout",
            Self::Squiggly => "Squiggly",
        }
    }

    /// Past-tense status fragment used after a successful edit.
    const fn done_label(self) -> &'static str {
        match self {
            Self::Highlight => "Highlighted",
            Self::Underline => "Underlined",
            Self::Strikeout => "Struck out",
            Self::Squiggly => "Squiggled",
        }
    }

    /// Apply this markup to `quads` on `page`, using the library writers.
    fn apply(
        self,
        document: &mut pdfxi_core::Document,
        page: usize,
        quads: &[Rect],
        contents: &str,
        author: &str,
    ) -> Result<pdfxi_edit::AnnotationRef, pdfxi_edit::AnnotationEditError> {
        match self {
            Self::Highlight => add_highlight(document, page, quads, contents, author),
            Self::Underline => add_underline(document, page, quads, contents, author),
            Self::Strikeout => add_strikeout(document, page, quads, contents, author),
            Self::Squiggly => add_squiggly(document, page, quads, contents, author),
        }
    }
}

/// A pending note placement typed by the user.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NoteDraft {
    /// Page the note will land on.
    pub page: usize,
    /// PDF user-space point (bottom-left origin).
    pub x: f32,
    /// PDF user-space point (bottom-left origin).
    pub y: f32,
    /// Comment text being typed.
    pub text: String,
}

/// A note, stamp or ink annotation being dragged on the page.
///
/// The anchor and the current pointer are both PDF user-space points
/// (bottom-left origin), so the committed delta is independent of zoom, scroll
/// and page rotation.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CommentDrag {
    /// Page that owns the annotation.
    pub page: usize,
    /// Annotation `/NM` identifier.
    pub id: String,
    /// Pointer position at the press, in PDF user space.
    pub origin_x: f32,
    /// Pointer position at the press, in PDF user space.
    pub origin_y: f32,
    /// Latest pointer position, in PDF user space.
    pub current_x: f32,
    /// Latest pointer position, in PDF user space.
    pub current_y: f32,
}

/// Comments state owned by the shell.
#[derive(Default)]
pub(crate) struct CommentsUiState {
    pub(crate) entries: Vec<AnnotationEntry>,
    pub(crate) selected: Option<(usize, String)>,
    pub(crate) popup_open: bool,
    pub(crate) reply_text: String,
    pub(crate) editing: bool,
    pub(crate) edit_text: String,
    pub(crate) note_draft: Option<NoteDraft>,
    pub(crate) note_tool: bool,
    pub(crate) drag: Option<CommentDrag>,
    pub(crate) hint: Option<String>,
    pub(crate) error: Option<String>,
    next_id: u64,
}

impl CommentsUiState {
    /// Clear everything tied to the previous document.
    fn reset_document(&mut self) {
        self.entries.clear();
        self.selected = None;
        self.popup_open = false;
        self.reply_text.clear();
        self.editing = false;
        self.edit_text.clear();
        self.note_draft = None;
        self.note_tool = false;
        self.drag = None;
    }
}

fn is_resolved(view: &AnnotationView) -> bool {
    matches!(
        view.state.as_deref(),
        Some("Accepted" | "Completed" | "Marked")
    )
}

fn subtype_label(subtype: &AnnotationSubtype) -> &str {
    match subtype {
        AnnotationSubtype::Text => "Note",
        AnnotationSubtype::Highlight => "Highlight",
        AnnotationSubtype::Other(name) => name.as_str(),
    }
}

fn subtype_icon(subtype: &AnnotationSubtype) -> Icon {
    match subtype {
        AnnotationSubtype::Highlight => Icon::Highlight,
        _ => Icon::Comment,
    }
}

fn snippet(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= 42 {
        return flat;
    }
    let mut trimmed: String = flat.chars().take(41).collect();
    trimmed.push('…');
    trimmed
}

/// Slack, in PDF points, added around an annotation rectangle for hit tests.
///
/// A note icon is 24 points square, but a thin ink stroke can have a rectangle
/// only a point or two high; the slack keeps such annotations clickable.
const COMMENT_HIT_SLOP: f32 = 2.0;

/// The label drawn beside a note icon on the canvas.
///
/// The full text is always available through the hover tooltip; this is the
/// short, single-line preview. An annotation with no `/Contents` still gets a
/// legible label instead of an empty box.
fn comment_label(contents: &str) -> String {
    let preview = snippet(contents);
    if preview.is_empty() {
        "(no text)".to_owned()
    } else {
        preview
    }
}

/// Whether an entry is a sticky-note comment (a `/Text` annotation).
fn is_note_entry(entry: &AnnotationEntry) -> bool {
    entry.view.subtype == AnnotationSubtype::Text
}

/// Whether a comment annotation can be selected and dragged on the canvas.
///
/// Notes, stamps and ink are the kinds the canvas draws a marker for. Text
/// markup (highlights and friends) is selected through the panel instead, so a
/// page click does not accidentally grab a paragraph of quads.
fn is_draggable_entry(entry: &AnnotationEntry) -> bool {
    matches!(
        entry.view.kind,
        Some(AnnotationKind::Note | AnnotationKind::Stamp | AnnotationKind::Pencil)
    )
}

/// The cursor to show for the comment tool.
///
/// The crosshair is set only while the note tool is armed and the pointer is
/// over a page, which is exactly when the ghost marker is drawn. Because egui
/// resets the cursor every frame, an unarmed tool cannot leave a stuck
/// crosshair behind.
#[must_use]
pub fn comment_cursor(note_tool_active: bool, over_page: bool) -> Option<egui::CursorIcon> {
    (note_tool_active && over_page).then_some(egui::CursorIcon::Crosshair)
}

/// Whether a canvas press belongs to the text-selection tool.
///
/// An armed comment tool owns the press: the same primary press must not also
/// start a text selection under the note that is about to be placed.
#[must_use]
pub fn text_tool_owns_press(
    edit_active: bool,
    note_tool_active: bool,
    tool: crate::Toolset,
) -> bool {
    !edit_active && !note_tool_active && tool == crate::Toolset::TextSelection
}

/// Clamp a drag delta so the annotation stays inside the page.
///
/// An annotation wider or taller than the page cannot stay fully inside; its
/// delta is then zero rather than an inverted clamp range.
fn clamp_comment_delta(
    rect: Rect,
    page_width: f32,
    page_height: f32,
    dx: f32,
    dy: f32,
) -> (f32, f32) {
    let clamp = |delta: f32, low: f32, high: f32| {
        if high >= low && delta.is_finite() {
            delta.clamp(low, high)
        } else {
            0.0
        }
    };
    (
        clamp(dx, -rect.x0(), page_width - rect.x1()),
        clamp(dy, -rect.y0(), page_height - rect.y1()),
    )
}

/// A parsed `/M` value: zoned when the PDF carries an offset, wall time when it
/// does not.
enum PdfDate {
    Zoned {
        date: Date,
        time: Time,
        offset_seconds: i32,
    },
    Wall {
        date: Date,
        time: Time,
    },
}

/// Format a PDF date string for people.
///
/// `D:YYYYMMDDHHmmSS` followed by `Z`, `+HH'mm'`, `-HH'mm'` or nothing is
/// accepted; zoned values are converted to local time (falling back to the
/// recorded offset when the platform cannot report one). A string that cannot
/// be parsed is returned unchanged, so an unusual producer never hides its
/// date.
fn display_date(raw: &str) -> String {
    const FORMAT: &[time::format_description::FormatItem<'static>] =
        time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]");
    match parse_pdf_date(raw) {
        Some(PdfDate::Zoned {
            date,
            time,
            offset_seconds,
        }) => {
            let offset = UtcOffset::from_whole_seconds(offset_seconds).unwrap_or(UtcOffset::UTC);
            let local = UtcOffset::current_local_offset().unwrap_or(offset);
            OffsetDateTime::new_in_offset(date, time, offset)
                .to_offset(local)
                .format(FORMAT)
                .unwrap_or_else(|_| raw.to_owned())
        }
        Some(PdfDate::Wall { date, time }) => PrimitiveDateTime::new(date, time)
            .format(FORMAT)
            .unwrap_or_else(|_| raw.to_owned()),
        None => raw.to_owned(),
    }
}

fn parse_pdf_date(raw: &str) -> Option<PdfDate> {
    let trimmed = raw.trim();
    let body = trimmed.strip_prefix("D:").unwrap_or(trimmed);
    let year: i32 = body.get(0..4)?.parse().ok()?;
    let month: u8 = body.get(4..6)?.parse().ok()?;
    let day: u8 = body.get(6..8)?.parse().ok()?;
    let hour: u8 = body
        .get(8..10)
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let minute: u8 = body
        .get(10..12)
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let second: u8 = body
        .get(12..14)
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let date = Date::from_calendar_date(year, Month::try_from(month).ok()?, day).ok()?;
    let time = Time::from_hms(hour, minute, second).ok()?;
    match parse_pdf_offset(body.get(14..).unwrap_or("")) {
        Some(offset_seconds) => Some(PdfDate::Zoned {
            date,
            time,
            offset_seconds,
        }),
        None => Some(PdfDate::Wall { date, time }),
    }
}

fn parse_pdf_offset(rest: &str) -> Option<i32> {
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    if rest.starts_with(['Z', 'z']) {
        return Some(0);
    }
    let sign = match rest.as_bytes().first() {
        Some(b'+') => 1,
        Some(b'-') => -1,
        _ => return None,
    };
    let digits: String = rest
        .get(1..)
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let hours: i32 = digits.get(0..2)?.parse().ok()?;
    let minutes: i32 = digits
        .get(2..4)
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 3600 + minutes * 60))
}

impl PdfxiApp {
    /// The number of times the canvas renderer has been reloaded.
    ///
    /// A change means the canvas source was rebuilt from the session's current
    /// bytes, so every raster and texture from the previous generation is
    /// stale. Tests use it to prove an annotation edit reaches the canvas
    /// without a save or reopen.
    #[must_use]
    pub fn render_generation(&self) -> u64 {
        self.render_generation
    }

    /// Number of annotations in the open document (the rail badge).
    #[must_use]
    pub fn annotation_count(&self) -> usize {
        self.comments.entries.len()
    }

    /// Every annotation in the open document, in page then document order.
    #[must_use]
    pub fn annotations(&self) -> &[AnnotationEntry] {
        &self.comments.entries
    }

    /// The annotation whose popup is open, if any.
    #[must_use]
    pub fn selected_annotation(&self) -> Option<(usize, &AnnotationView)> {
        let (page, id) = self.comments.selected.as_ref()?;
        self.comments
            .entries
            .iter()
            .find(|entry| entry.page == *page && entry.view.id == *id)
            .map(|entry| (entry.page, &entry.view))
    }

    /// Whether the note-placement tool is armed.
    #[must_use]
    pub fn note_tool_active(&self) -> bool {
        self.comments.note_tool
    }

    /// Whether a note draft is waiting for Save or Cancel.
    #[must_use]
    pub fn note_draft_open(&self) -> bool {
        self.comments.note_draft.is_some()
    }

    /// The last hint shown by a markup action.
    #[must_use]
    pub fn comments_hint(&self) -> Option<&str> {
        self.comments.hint.as_deref()
    }

    /// The last annotation error, if any.
    #[must_use]
    pub fn comments_error(&self) -> Option<&str> {
        self.comments.error.as_deref()
    }

    /// Re-read every page's annotations from the active session.
    ///
    /// Called after open, tab switch, undo/redo and every annotation change, so
    /// the badge and panel never show state the document no longer has.
    pub fn refresh_annotations(&mut self) {
        let Some(id) = self.state.active_tab_id() else {
            self.comments.reset_document();
            return;
        };
        let Some(session) = self.sessions.get(&id) else {
            self.comments.reset_document();
            return;
        };
        let page_count = session.document().page_count().unwrap_or(0);
        let mut entries = Vec::new();
        for page in 0..page_count {
            match list_annotations(session.document(), page) {
                Ok(views) => {
                    entries.extend(views.into_iter().map(|view| AnnotationEntry { page, view }))
                }
                Err(error) => {
                    self.comments.error = Some(error.to_string());
                }
            }
        }
        self.comments.entries = entries;
        if let Some((page, id)) = self.comments.selected.clone()
            && !self
                .comments
                .entries
                .iter()
                .any(|entry| entry.page == page && entry.view.id == id)
        {
            self.comments.selected = None;
            self.comments.popup_open = false;
        }
    }

    /// Arm the note tool; the next canvas click opens the note draft.
    pub(crate) fn start_note_tool(&mut self) {
        if self.state.active_tab().is_none() {
            self.comments.hint = Some("Open a document before adding a comment.".to_owned());
            self.status = "Open a document before adding a comment".to_owned();
            return;
        }
        self.comments.note_tool = true;
        self.comments.drag = None;
        self.comments.hint = Some("Click a page to place a comment.".to_owned());
        self.status = "Comment: click a page to place a note".to_owned();
    }

    /// Begin a note draft at a page-local point (bottom-left PDF origin).
    ///
    /// This is the public entry point the canvas uses after a click and that a
    /// harness can call directly; it creates no annotation until
    /// `SaveNoteDraft` runs.
    pub fn begin_note_draft_at(&mut self, page: usize, x: f32, y: f32) {
        self.comments.note_draft = Some(NoteDraft {
            page,
            x,
            y,
            text: String::new(),
        });
        self.comments.note_tool = false;
        self.comments.hint = None;
    }

    /// Save the open note draft as an annotation.
    pub(crate) fn save_note_draft(&mut self) {
        let Some(draft) = self.comments.note_draft.take() else {
            return;
        };
        let contents = draft.text.trim().to_owned();
        if contents.is_empty() {
            self.comments.error = Some("A comment needs some text.".to_owned());
            self.comments.note_draft = Some(draft);
            return;
        }
        match self.add_note(draft.page, draft.x, draft.y, &contents) {
            Ok(()) => {
                self.comments.error = None;
                self.comments.hint = None;
                self.status = "Comment added".to_owned();
            }
            Err(error) => {
                self.comments.error = Some(error);
                self.comments.note_draft = Some(draft);
            }
        }
    }

    /// Replace the draft text (the note window binds this field directly).
    pub fn set_note_draft_text(&mut self, text: String) {
        if let Some(draft) = &mut self.comments.note_draft {
            draft.text = text;
        }
    }

    /// The note draft text, or `None` when no draft is open.
    #[must_use]
    pub fn note_draft_text(&self) -> Option<&str> {
        self.comments
            .note_draft
            .as_ref()
            .map(|draft| draft.text.as_str())
    }

    /// Discard the note draft.
    pub(crate) fn cancel_note_draft(&mut self) {
        self.comments.note_draft = None;
        self.comments.note_tool = false;
    }

    /// Add a highlight over the current text selection.
    ///
    /// Without a selection nothing is created and a short hint explains how to
    /// make one.
    pub(crate) fn highlight_selection(&mut self) {
        self.markup_selection(MarkupKind::Highlight);
    }

    /// Add text markup of `kind` over the current selection.
    pub(crate) fn markup_selection(&mut self, kind: MarkupKind) {
        let groups = self.selection_quads();
        if groups.is_empty() {
            self.comments.hint = Some(format!(
                "Select text on the page first, then choose {}.",
                kind.label()
            ));
            self.status = format!("Select text before choosing {}", kind.label());
            return;
        }
        let author = self.settings.display_name.clone();
        let result = (|| -> Result<usize, String> {
            let (id, mut candidate) = self.annotation_target()?;
            let mut added = 0usize;
            for (page, quads) in &groups {
                kind.apply(&mut candidate, *page, quads, "", &author)
                    .map_err(|error| error.to_string())?;
                added += 1;
            }
            self.commit_annotation(id, candidate, added)
        })();
        match result {
            Ok(added) => {
                self.comments.error = None;
                self.comments.hint = None;
                self.selection.clear();
                self.status = format!("{} {added} page(s)", kind.done_label());
            }
            Err(error) => self.comments.error = Some(error),
        }
    }

    /// Scroll to and open the popup for one annotation.
    pub(crate) fn open_annotation_popup(&mut self, page: usize, id: &str) {
        self.comments.selected = Some((page, id.to_owned()));
        self.comments.popup_open = true;
        self.comments.editing = false;
        self.comments.reply_text.clear();
        self.pending_page_scroll = Some(page);
    }

    /// Close the annotation popup.
    pub(crate) fn close_annotation_popup(&mut self) {
        self.comments.popup_open = false;
        self.comments.selected = None;
        self.comments.editing = false;
    }

    /// Reply in the open thread.
    pub(crate) fn reply_to_annotation(&mut self, page: usize, id: &str, contents: &str) {
        let contents = contents.trim();
        if contents.is_empty() {
            return;
        }
        let author = self.settings.display_name.clone();
        let result = (|| -> Result<(), String> {
            let (tab, mut candidate) = self.annotation_target()?;
            reply_to(&mut candidate, page, id, contents, &author)
                .map_err(|error| error.to_string())?;
            self.commit_annotation(tab, candidate, ())
        })();
        match result {
            Ok(()) => {
                self.comments.reply_text.clear();
                self.comments.error = None;
                self.status = "Reply added".to_owned();
            }
            Err(error) => self.comments.error = Some(error),
        }
    }

    /// Resolve or reopen a comment.
    pub(crate) fn set_annotation_resolved(&mut self, page: usize, id: &str, resolved: bool) {
        let state = if resolved {
            AnnotationState::Accepted
        } else {
            AnnotationState::Unmarked
        };
        let result = (|| -> Result<(), String> {
            let (tab, mut candidate) = self.annotation_target()?;
            set_state(&mut candidate, page, id, state).map_err(|error| error.to_string())?;
            self.commit_annotation(tab, candidate, ())
        })();
        match result {
            Ok(()) => {
                self.comments.error = None;
                self.status = if resolved {
                    "Comment resolved".to_owned()
                } else {
                    "Comment reopened".to_owned()
                };
            }
            Err(error) => self.comments.error = Some(error),
        }
    }

    /// Replace a comment's text.
    pub(crate) fn update_annotation_contents(&mut self, page: usize, id: &str, contents: &str) {
        let result = (|| -> Result<(), String> {
            let (tab, mut candidate) = self.annotation_target()?;
            update_contents(&mut candidate, page, id, contents)
                .map_err(|error| error.to_string())?;
            self.commit_annotation(tab, candidate, ())
        })();
        match result {
            Ok(()) => {
                self.comments.editing = false;
                self.comments.error = None;
                self.status = "Comment updated".to_owned();
            }
            Err(error) => self.comments.error = Some(error),
        }
    }

    /// Delete an annotation and its replies.
    pub(crate) fn delete_annotation(&mut self, page: usize, id: &str) {
        let replies: Vec<String> = self
            .comments
            .entries
            .iter()
            .filter(|entry| entry.page == page)
            .filter(|entry| entry.view.parent_id.as_deref() == Some(id))
            .map(|entry| entry.view.id.clone())
            .collect();
        let result = (|| -> Result<(), String> {
            let (tab, mut candidate) = self.annotation_target()?;
            delete_annotation(&mut candidate, page, id).map_err(|error| error.to_string())?;
            for reply in &replies {
                delete_annotation(&mut candidate, page, reply)
                    .map_err(|error| error.to_string())?;
            }
            self.commit_annotation(tab, candidate, ())
        })();
        match result {
            Ok(()) => {
                self.comments.error = None;
                self.comments.popup_open = false;
                self.comments.selected = None;
                self.status = "Comment deleted".to_owned();
            }
            Err(error) => self.comments.error = Some(error),
        }
    }

    /// The topmost note, stamp or ink annotation at a PDF point on `page`.
    ///
    /// `x` and `y` are PDF user-space points (bottom-left origin). Annotations
    /// are tested from the end of the page's `/Annots` array, which is the paint
    /// order, so the annotation drawn on top wins. A small slack makes thin ink
    /// strokes clickable.
    #[must_use]
    pub fn comment_hit_test(&self, page: usize, x: f32, y: f32) -> Option<String> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        self.comments
            .entries
            .iter()
            .rev()
            .filter(|entry| entry.page == page && is_draggable_entry(entry))
            .find(|entry| {
                let rect = entry.view.rect;
                x >= rect.x0() - COMMENT_HIT_SLOP
                    && x <= rect.x1() + COMMENT_HIT_SLOP
                    && y >= rect.y0() - COMMENT_HIT_SLOP
                    && y <= rect.y1() + COMMENT_HIT_SLOP
            })
            .map(|entry| entry.view.id.clone())
    }

    /// Select an annotation and anchor a drag at a PDF point.
    ///
    /// Returns `false` when the identifier is not on the page, so a canvas press
    /// on empty space is distinguishable from a press on a marker.
    pub fn begin_comment_drag(&mut self, page: usize, id: &str, x: f32, y: f32) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        if !self
            .comments
            .entries
            .iter()
            .any(|entry| entry.page == page && entry.view.id == id && is_draggable_entry(entry))
        {
            return false;
        }
        self.comments.selected = Some((page, id.to_owned()));
        self.comments.popup_open = false;
        self.comments.drag = Some(CommentDrag {
            page,
            id: id.to_owned(),
            origin_x: x,
            origin_y: y,
            current_x: x,
            current_y: y,
        });
        true
    }

    /// Advance the in-flight drag to a PDF point.
    pub(crate) fn update_comment_drag(&mut self, x: f32, y: f32) {
        if let Some(drag) = self.comments.drag.as_mut()
            && x.is_finite()
            && y.is_finite()
        {
            drag.current_x = x;
            drag.current_y = y;
        }
    }

    /// Whether a comment drag is in flight.
    #[must_use]
    pub fn comment_drag_active(&self) -> bool {
        self.comments.drag.is_some()
    }

    /// The latest pointer position of an in-flight drag, in PDF user space.
    pub(crate) fn comment_drag_pointer(&self) -> Option<(f32, f32)> {
        self.comments
            .drag
            .as_ref()
            .map(|drag| (drag.current_x, drag.current_y))
    }

    /// Finish a drag at a PDF point, committing one undoable session edit.
    ///
    /// The net delta is clamped to the page, then applied through
    /// `PdfxiApp::move_annotation`. A release that did not move the pointer by
    /// at least half a point only selects the annotation. Returns `true` when a
    /// move was committed.
    pub fn finish_comment_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(drag) = self.comments.drag.take() else {
            return false;
        };
        let (x, y) = if x.is_finite() && y.is_finite() {
            (x, y)
        } else {
            (drag.current_x, drag.current_y)
        };
        let dx = x - drag.origin_x;
        let dy = y - drag.origin_y;
        if dx.abs() < 0.5 && dy.abs() < 0.5 {
            self.comments.selected = Some((drag.page, drag.id));
            return false;
        }
        let (page_width, page_height) = self
            .page_sizes
            .get(drag.page)
            .map_or((612.0, 792.0), |size| (size.width_pt, size.height_pt));
        let rect = self
            .comments
            .entries
            .iter()
            .find(|entry| entry.page == drag.page && entry.view.id == drag.id)
            .map(|entry| entry.view.rect);
        let (dx, dy) = rect.map_or((dx, dy), |rect| {
            clamp_comment_delta(rect, page_width, page_height, dx, dy)
        });
        match self.move_annotation(drag.page, &drag.id, dx, dy) {
            Ok(()) => {
                self.comments.error = None;
                self.status = "Comment moved".to_owned();
                true
            }
            Err(error) => {
                self.comments.error = Some(error);
                false
            }
        }
    }

    /// Clear the canvas comment selection and the thread popup.
    pub(crate) fn clear_comment_selection(&mut self) {
        self.comments.drag = None;
        self.comments.selected = None;
        self.comments.popup_open = false;
        self.comments.editing = false;
    }

    /// Disarm the note tool and drop every in-flight comment interaction.
    ///
    /// Called from Escape and from a tool switch, so neither a crosshair nor a
    /// half-finished drag can survive a mode change.
    pub(crate) fn clear_comment_interaction(&mut self) {
        self.comments.note_tool = false;
        self.clear_comment_selection();
    }

    /// Delete the canvas-selected comment through the existing library path.
    ///
    /// Returns `false` when nothing is selected.
    pub(crate) fn delete_selected_comment(&mut self) -> bool {
        let Some((page, id)) = self.comments.selected.clone() else {
            return false;
        };
        self.delete_annotation(page, &id);
        true
    }

    /// Move an annotation as one undoable session edit.
    ///
    /// The active session's document is cloned, mutated by
    /// [`pdfxi_edit::move_annotation`], then committed once so Undo restores the
    /// previous position in a single step.
    pub(crate) fn move_annotation(
        &mut self,
        page: usize,
        id: &str,
        dx: f32,
        dy: f32,
    ) -> Result<(), String> {
        let (tab, mut candidate) = self.annotation_target()?;
        move_annotation(&mut candidate, page, id, dx, dy).map_err(|error| error.to_string())?;
        self.commit_annotation(tab, candidate, ())
    }

    /// Clone the active document for a library mutation.
    fn annotation_target(&self) -> Result<(crate::TabId, pdfxi_core::Document), String> {
        let Some(id) = self.state.active_tab_id() else {
            return Err("Open a document first".to_owned());
        };
        if self.read_only_tabs.contains(&id) {
            return Err("The document permissions do not allow changes".to_owned());
        }
        let Some(session) = self.sessions.get(&id) else {
            return Err("The document has no open session".to_owned());
        };
        if let Some(report) = session.decryption_report()
            && !report.permissions.allows(Permission::ANNOTATE)
        {
            return Err("The document permissions do not allow comments".to_owned());
        }
        Ok((id, session.document().clone()))
    }

    /// Commit the mutated clone as one undoable session edit.
    fn commit_annotation<T>(
        &mut self,
        id: crate::TabId,
        candidate: pdfxi_core::Document,
        value: T,
    ) -> Result<T, String> {
        let result = self
            .sessions
            .get_mut(&id)
            .ok_or_else(|| "The document has no open session".to_owned())?
            .edit(|document| {
                *document = candidate;
                Ok(value)
            });
        match result {
            Ok(value) => {
                self.after_session_edit(id);
                Ok(value)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    fn next_annotation_id(&mut self, prefix: &str) -> String {
        self.comments.next_id = self.comments.next_id.wrapping_add(1);
        format!("pdfxi-{prefix}-{}", self.comments.next_id)
    }

    pub(crate) fn add_note(
        &mut self,
        page: usize,
        x: f32,
        y: f32,
        contents: &str,
    ) -> Result<(), String> {
        let author = self.settings.display_name.clone();
        let note_id = self.next_annotation_id("note");
        let (id, mut candidate) = self.annotation_target()?;
        add_text_note(
            &mut candidate,
            page,
            Point::new(x, y),
            contents,
            &author,
            &note_id,
        )
        .map_err(|error| error.to_string())?;
        self.commit_annotation(id, candidate, ())
    }

    /// Selected spans converted to page-local PDF rectangles, grouped by page.
    pub(crate) fn selection_quads(&self) -> Vec<(usize, Vec<Rect>)> {
        let Some(selection) = self.selection.selection() else {
            return Vec::new();
        };
        if selection.is_empty() {
            return Vec::new();
        }
        let page_height = |page: usize| {
            self.page_sizes
                .get(page)
                .map_or(792.0, |size| size.height_pt)
        };
        let mut groups = Vec::new();
        for page_index in selection.start.page..=selection.end.page {
            let Some(page) = self
                .text_pages
                .iter()
                .find(|page| page.page_number() == page_index)
            else {
                continue;
            };
            let start = if page_index == selection.start.page {
                selection.start.offset
            } else {
                0
            };
            let end = if page_index == selection.end.page {
                selection.end.offset
            } else {
                usize::MAX
            };
            let height = page_height(page_index);
            let mut cursor = 0usize;
            let mut quads = Vec::new();
            for span in page.spans() {
                let span_start = cursor;
                let span_end = cursor + span.text.chars().count();
                cursor = span_end;
                if span_end <= start || span_start >= end || span.width <= 0.0 || span.height <= 0.0
                {
                    continue;
                }
                let x0 = span.x;
                let x1 = span.x + span.width;
                let y0 = height - (span.y + span.height);
                let y1 = height - span.y;
                if let Ok(rect) = Rect::new(x0, y0, x1, y1) {
                    quads.push(rect);
                }
            }
            if !quads.is_empty() {
                groups.push((page_index, quads));
            }
        }
        groups
    }

    /// The Comments rail badge: the real annotation count.
    pub(crate) fn comments_badge(&self) -> Option<usize> {
        let count = self.annotation_count();
        (count > 0).then_some(count)
    }

    /// Side-panel list, grouped by page.
    pub(crate) fn comments_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        // Keep the list inside the fixed panel width: a long comment must not
        // widen the side panel and push the canvas off-screen.
        ui.set_max_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Comments").size(15.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{}", self.annotation_count()))
                        .color(palette.text_muted),
                );
            });
        });
        if let Some(hint) = self.comments.hint.clone() {
            ui.label(egui::RichText::new(hint).color(palette.text_muted));
        }
        if let Some(error) = self.comments.error.clone() {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if self.state.active_tab().is_none() {
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Open a document to review comments.").weak());
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for kind in [
                MarkupKind::Highlight,
                MarkupKind::Underline,
                MarkupKind::Strikeout,
                MarkupKind::Squiggly,
            ] {
                if ui.small_button(kind.label()).clicked() {
                    let command = match kind {
                        MarkupKind::Highlight => AppCommand::AddHighlight,
                        MarkupKind::Underline => AppCommand::AddUnderline,
                        MarkupKind::Strikeout => AppCommand::AddStrikeout,
                        MarkupKind::Squiggly => AppCommand::AddSquiggly,
                    };
                    self.dispatch(command, Some(ui.ctx()));
                }
            }
        });
        ui.add_space(4.0);
        let entries = self.comments.entries.clone();
        if entries.is_empty() {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "No comments in this document. Choose Comment in the command bar, then click a page.",
                )
                .color(palette.text_muted),
            );
            return;
        }
        let mut last_page = None;
        for entry in &entries {
            if last_page != Some(entry.page) {
                last_page = Some(entry.page);
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("Page {}", entry.page + 1))
                        .size(11.0)
                        .color(palette.text_muted),
                );
            }
            let selected = self
                .comments
                .selected
                .as_ref()
                .is_some_and(|(page, id)| *page == entry.page && *id == entry.view.id);
            ui.horizontal(|ui| {
                let glyph = subtype_icon(&entry.view.subtype);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                icon(ui.painter(), rect, glyph, palette.text_muted);
                let label = format!(
                    "{}  {}",
                    subtype_label(&entry.view.subtype),
                    snippet(&entry.view.contents)
                );
                let mut text = egui::RichText::new(label);
                if selected {
                    text = text.background_color(palette.accent_soft);
                }
                let response = ui.add(
                    egui::Label::new(text)
                        .truncate()
                        .sense(egui::Sense::click()),
                );
                if response.clicked() {
                    self.dispatch(
                        AppCommand::OpenAnnotation {
                            page: entry.page,
                            id: entry.view.id.clone(),
                        },
                        Some(ui.ctx()),
                    );
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{}  {}",
                        entry.view.author,
                        entry
                            .view
                            .date
                            .as_deref()
                            .map(display_date)
                            .unwrap_or_default()
                    ))
                    .size(10.0)
                    .color(palette.text_muted),
                );
            });
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let mut resolved = is_resolved(&entry.view);
                if ui.checkbox(&mut resolved, "Resolved").changed() {
                    self.dispatch(
                        AppCommand::SetAnnotationResolved {
                            page: entry.page,
                            id: entry.view.id.clone(),
                            resolved,
                        },
                        Some(ui.ctx()),
                    );
                }
                if ui.small_button("Delete").clicked() {
                    self.dispatch(
                        AppCommand::DeleteAnnotation {
                            page: entry.page,
                            id: entry.view.id.clone(),
                        },
                        Some(ui.ctx()),
                    );
                }
            });
            ui.add_space(4.0);
        }
    }

    /// Note draft window.
    pub(crate) fn note_draft_ui(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.comments.note_draft.take() else {
            return;
        };
        let mut save = false;
        let mut cancel = false;
        let mut help = false;
        egui::Window::new("Add comment")
            .collapsible(false)
            .resizable(true)
            .default_width(300.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(format!("Page {}", draft.page + 1));
                ui.add(
                    egui::TextEdit::multiline(&mut draft.text)
                        .hint_text("Write a comment")
                        .desired_rows(4)
                        .desired_width(280.0),
                );
                if let Some(error) = &self.comments.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        save = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                    if ui.button("Comment help").clicked() {
                        help = true;
                    }
                });
            });
        if save {
            self.comments.note_draft = Some(draft);
            self.dispatch(AppCommand::SaveNoteDraft, Some(ctx));
        } else if cancel {
            self.dispatch(AppCommand::CancelNoteDraft, Some(ctx));
        } else {
            self.comments.note_draft = Some(draft);
            if help {
                // Help opens above this card and leaves the draft untouched.
                self.open_help_topic(HelpTopic::Comments);
            }
        }
    }

    /// Draw the comment overlay above the page rasters and below the popup.
    ///
    /// While the note tool is armed a crosshair cursor and a ghost note marker
    /// follow the pointer, clamped inside the page. Every note gets a small
    /// rounded label beside its baked-in icon with a truncated preview, and the
    /// full text on hover. The selected marker gets an accent outline, and an
    /// in-flight drag translates that outline, the label and a translucent
    /// marker by the pointer delta until the release commits the move.
    pub(crate) fn comment_overlay_ui(
        &self,
        ui: &egui::Ui,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
    ) {
        let palette = Palette::for_mode(self.theme);
        let hover = ui.input(|input| input.pointer.hover_pos());

        // Ghost insertion marker: the same 24-point square the library writes,
        // kept fully inside the page so the preview shows the real landing spot.
        if self.note_tool_active()
            && let Some(pos) = hover
        {
            let point = screen_to_canvas(pos, origin, self.scroll_x - pad_x, self.scroll_y);
            if let Some((page, x_pt, y_down_pt)) = layout.page_point(point)
                && let Some(size) = self.page_sizes.get(page)
            {
                if let Some(cursor) = comment_cursor(true, true) {
                    ui.ctx().set_cursor_icon(cursor);
                }
                let extent = NOTE_ICON_SIZE;
                let x = x_pt.clamp(0.0, (size.width_pt - extent).max(0.0));
                let y_down = y_down_pt.clamp(0.0, (size.height_pt - extent).max(0.0));
                if let Some(marker) = self.page_local_screen_rect(
                    layout,
                    origin,
                    pad_x,
                    page,
                    CanvasRect::new(x, y_down, extent, extent),
                ) {
                    let clip = self.page_screen_rect(layout, origin, pad_x, page);
                    ui.painter()
                        .with_clip_rect(clip.intersect(ui.clip_rect()))
                        .rect(
                            marker,
                            3.0,
                            egui::Color32::from_rgba_unmultiplied(255, 209, 26, 80),
                            egui::Stroke::new(1.5_f32, palette.accent),
                            egui::StrokeKind::Outside,
                        );
                }
            }
        }

        let drag = self.comments.drag.as_ref();
        for entry in &self.comments.entries {
            if !is_draggable_entry(entry) {
                continue;
            }
            let page_height = self
                .page_sizes
                .get(entry.page)
                .map_or(792.0, |size| size.height_pt);
            let (offset_x, offset_y) = drag
                .filter(|drag| drag.page == entry.page && drag.id == entry.view.id)
                .map_or((0.0, 0.0), |drag| {
                    (
                        drag.current_x - drag.origin_x,
                        drag.current_y - drag.origin_y,
                    )
                });
            let rect = entry.view.rect;
            let local = CanvasRect::new(
                rect.x0() + offset_x,
                page_height - rect.y1() - offset_y,
                rect.width(),
                rect.height(),
            );
            let Some(icon) = self.page_local_screen_rect(layout, origin, pad_x, entry.page, local)
            else {
                continue;
            };
            let clip = self
                .page_screen_rect(layout, origin, pad_x, entry.page)
                .intersect(ui.clip_rect());
            let painter = ui.painter().with_clip_rect(clip);
            let selected = self
                .comments
                .selected
                .as_ref()
                .is_some_and(|(page, id)| *page == entry.page && *id == entry.view.id);
            let dragging = offset_x != 0.0 || offset_y != 0.0;
            if dragging {
                // The page raster still shows the icon where it was; this
                // translucent marker shows where the release will put it.
                painter.rect_filled(
                    icon,
                    3.0,
                    egui::Color32::from_rgba_unmultiplied(255, 209, 26, 90),
                );
            }
            if selected || dragging {
                painter.rect_stroke(
                    icon.expand(1.0),
                    3.0,
                    egui::Stroke::new(2.0_f32, palette.accent),
                    egui::StrokeKind::Outside,
                );
            }
            if !is_note_entry(entry) {
                continue;
            }
            let label = comment_label(&entry.view.contents);
            let galley =
                painter.layout_no_wrap(label, egui::FontId::proportional(11.0), palette.text);
            let label_size = galley.size();
            let page_rect = self.page_screen_rect(layout, origin, pad_x, entry.page);
            let preferred = icon.right() + 4.0;
            let label_left = if preferred + label_size.x + 10.0 <= page_rect.right() {
                preferred
            } else {
                (icon.left() - 4.0 - label_size.x - 10.0).max(page_rect.left())
            };
            let label_rect = egui::Rect::from_min_size(
                egui::pos2(label_left, icon.top()),
                egui::vec2(label_size.x + 10.0, label_size.y + 6.0),
            );
            painter.rect(
                label_rect,
                5.0,
                palette.surface,
                egui::Stroke::new(1.0_f32, palette.border),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                egui::pos2(label_rect.left() + 5.0, label_rect.top() + 3.0),
                galley,
                palette.text,
            );
            let response = ui.interact(
                label_rect,
                ui.id()
                    .with(("comment-label", entry.page, entry.view.id.as_str())),
                egui::Sense::hover(),
            );
            response.on_hover_text(&entry.view.contents);
        }
    }

    /// Map a page-local rectangle (top-left origin) into screen coordinates.
    pub(crate) fn page_local_screen_rect(
        &self,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
        page: usize,
        local: CanvasRect,
    ) -> Option<egui::Rect> {
        let mapped = layout.page_rect_to_canvas(page, local)?;
        Some(egui::Rect::from_min_size(
            egui::pos2(
                origin.x + mapped.x - self.scroll_x + pad_x,
                origin.y + mapped.y - self.scroll_y,
            ),
            egui::vec2(mapped.width, mapped.height),
        ))
    }

    /// The screen rectangle of a laid-out page, used to clip overlay drawing.
    pub(crate) fn page_screen_rect(
        &self,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
        page: usize,
    ) -> egui::Rect {
        layout.pages().get(page).map_or_else(
            || egui::Rect::from_min_size(origin, egui::vec2(0.0, 0.0)),
            |geometry| {
                egui::Rect::from_min_size(
                    egui::pos2(
                        origin.x + geometry.rect.x - self.scroll_x + pad_x,
                        origin.y + geometry.rect.y - self.scroll_y,
                    ),
                    egui::vec2(geometry.rect.width, geometry.rect.height),
                )
            },
        )
    }

    /// Comment thread popup anchored near the annotation on the canvas.
    pub(crate) fn annotation_popup_ui(
        &mut self,
        ui: &mut egui::Ui,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
    ) {
        if !self.comments.popup_open {
            return;
        }
        let ctx = ui.ctx().clone();
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.dispatch(AppCommand::CloseAnnotationPopup, Some(&ctx));
            return;
        }
        let Some((page, view)) = self
            .selected_annotation()
            .map(|(page, view)| (page, view.clone()))
        else {
            return;
        };
        let height = self
            .page_sizes
            .get(page)
            .map_or(792.0, |size| size.height_pt);
        let local = CanvasRect::new(
            view.rect.x0(),
            height - view.rect.y1(),
            view.rect.x1() - view.rect.x0(),
            view.rect.y1() - view.rect.y0(),
        );
        let Some(mapped) = layout.page_rect_to_canvas(page, local) else {
            return;
        };
        let anchor = egui::pos2(
            origin.x + mapped.x - self.scroll_x + pad_x + mapped.width + 8.0,
            origin.y + mapped.y - self.scroll_y,
        );
        let screen = ctx.content_rect();
        let mut position = anchor;
        if position.x + 368.0 > screen.right() {
            position.x = (screen.right() - 368.0).max(screen.left() + 8.0);
        }
        position.y = position.y.clamp(
            screen.top() + 8.0,
            (screen.bottom() - 160.0).max(screen.top() + 8.0),
        );
        let replies: Vec<AnnotationView> = self
            .comments
            .entries
            .iter()
            .filter(|entry| entry.page == page)
            .filter(|entry| entry.view.parent_id.as_deref() == Some(view.id.as_str()))
            .map(|entry| entry.view.clone())
            .collect();
        let mut open = true;
        egui::Window::new(format!("Comment - {}", view.author))
            .fixed_pos(position)
            .max_width(360.0)
            .max_height((screen.height() - 32.0).max(160.0))
            .resizable(false)
            .open(&mut open)
            .show(&ctx, |ui| {
                ui.set_max_width(360.0);
                ui.label(egui::RichText::new(&view.contents).strong());
                ui.label(
                    egui::RichText::new(format!(
                        "{}  {}",
                        view.author,
                        view.date.as_deref().map(display_date).unwrap_or_default()
                    ))
                    .size(10.0)
                    .weak(),
                );
                ui.separator();
                for reply in &replies {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&reply.author).strong());
                        ui.label(egui::RichText::new(&reply.contents));
                    });
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.comments.reply_text)
                        .hint_text("Reply")
                        .desired_width(ui.available_width()),
                );
                ui.horizontal(|ui| {
                    if ui.button("Reply").clicked() {
                        self.dispatch(
                            AppCommand::ReplyToAnnotation {
                                page,
                                id: view.id.clone(),
                                contents: self.comments.reply_text.clone(),
                            },
                            Some(ui.ctx()),
                        );
                    }
                    let resolved = is_resolved(&view);
                    if ui
                        .button(if resolved { "Reopen" } else { "Resolve" })
                        .clicked()
                    {
                        self.dispatch(
                            AppCommand::SetAnnotationResolved {
                                page,
                                id: view.id.clone(),
                                resolved: !resolved,
                            },
                            Some(ui.ctx()),
                        );
                    }
                    if ui.button("Edit").clicked() {
                        self.comments.editing = true;
                        self.comments.edit_text = view.contents.clone();
                    }
                    if ui.button("Delete").clicked() {
                        self.dispatch(
                            AppCommand::DeleteAnnotation {
                                page,
                                id: view.id.clone(),
                            },
                            Some(ui.ctx()),
                        );
                    }
                    if ui.button("Comment help").clicked() {
                        self.open_help_topic(HelpTopic::Comments);
                    }
                });
                if self.comments.editing {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.comments.edit_text)
                            .desired_rows(3)
                            .desired_width(ui.available_width()),
                    );
                    if ui.button("Save edit").clicked() {
                        self.dispatch(
                            AppCommand::UpdateAnnotation {
                                page,
                                id: view.id.clone(),
                                contents: self.comments.edit_text.clone(),
                            },
                            Some(ui.ctx()),
                        );
                    }
                }
            });
        if !open {
            self.dispatch(AppCommand::CloseAnnotationPopup, Some(&ctx));
        }
    }
}

/// Map a clicked page point (top-left, y-down) to a PDF user-space note point.
#[must_use]
pub fn note_point(page_height_pt: f32, x_pt: f32, y_down_pt: f32) -> Point {
    Point::new(x_pt, page_height_pt - y_down_pt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_point_flips_the_page_axis() {
        let point = note_point(792.0, 72.0, 100.0);
        assert_eq!(point.x, 72.0);
        assert_eq!(point.y, 692.0);
    }

    #[test]
    fn pdf_dates_format_humanly_and_keep_unparsable_text() {
        // No timezone: keep the recorded wall time.
        assert_eq!(display_date("D:20261120222352"), "2026-11-20 22:23");
        // Zoned values convert to local time; compare against an independent
        // conversion so the test is not tied to this machine's zone.
        let expected = |offset_seconds: i32| {
            let date =
                time::Date::from_calendar_date(2026, time::Month::November, 20).expect("date");
            let clock = time::Time::from_hms(22, 23, 52).expect("time");
            let offset = time::UtcOffset::from_whole_seconds(offset_seconds).expect("offset");
            let local = time::UtcOffset::current_local_offset().unwrap_or(offset);
            time::OffsetDateTime::new_in_offset(date, clock, offset)
                .to_offset(local)
                .format(&time::macros::format_description!(
                    "[year]-[month]-[day] [hour]:[minute]"
                ))
                .expect("format")
        };
        assert_eq!(display_date("D:20261120222352Z"), expected(0));
        assert_eq!(display_date("D:20261120222352+02'00'"), expected(2 * 3600));
        // Malformed values are shown unchanged, never hidden.
        assert_eq!(display_date("D:2026"), "D:2026");
        assert_eq!(display_date("not a date"), "not a date");
    }

    #[test]
    fn snippets_collapse_whitespace_and_truncate() {
        assert_eq!(snippet("  a\n b  "), "a b");
        let long = "word ".repeat(20);
        let short = snippet(&long);
        assert!(short.ends_with('…'));
        assert_eq!(short.chars().count(), 42);
    }

    #[test]
    fn overlay_labels_stay_short_for_short_and_long_notes() {
        assert_eq!(comment_label("  Short note  "), "Short note");
        let label = comment_label(&"word ".repeat(20));
        assert!(label.ends_with('…'));
        assert_eq!(label.chars().count(), 42);
        assert_eq!(comment_label("   "), "(no text)");
    }

    #[test]
    fn crosshair_is_shown_only_over_a_page_with_the_note_tool() {
        assert_eq!(
            comment_cursor(true, true),
            Some(egui::CursorIcon::Crosshair)
        );
        assert_eq!(comment_cursor(true, false), None);
        assert_eq!(comment_cursor(false, true), None);
        assert_eq!(comment_cursor(false, false), None);
    }

    #[test]
    fn an_armed_note_tool_takes_the_press_from_text_selection() {
        use crate::Toolset;
        assert!(text_tool_owns_press(false, false, Toolset::TextSelection));
        assert!(!text_tool_owns_press(false, true, Toolset::TextSelection));
        assert!(!text_tool_owns_press(true, false, Toolset::TextSelection));
        assert!(!text_tool_owns_press(false, false, Toolset::Select));
    }

    #[test]
    fn drag_delta_is_clamped_inside_the_page() {
        let marker = Rect::new(10.0, 10.0, 110.0, 110.0).expect("rect");
        assert_eq!(
            clamp_comment_delta(marker, 612.0, 792.0, -50.0, -50.0),
            (-10.0, -10.0)
        );
        assert_eq!(
            clamp_comment_delta(marker, 612.0, 792.0, 1000.0, 1000.0),
            (502.0, 682.0)
        );
        // An annotation larger than the page cannot stay inside; its delta is
        // zero instead of an inverted clamp range.
        let oversized = Rect::new(-10.0, -10.0, 700.0, 900.0).expect("rect");
        assert_eq!(
            clamp_comment_delta(oversized, 612.0, 792.0, 20.0, 20.0),
            (0.0, 0.0)
        );
    }
}

#[cfg(all(test, feature = "pdfium"))]
mod integration_tests {
    use super::*;
    use crate::selection::TextAnchor;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::path::PathBuf;

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pdfxi-t0242-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn open_excel() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&fixture()),
            crate::OpenOutcome::Opened { .. }
        ));
        app
    }

    #[test]
    fn add_comment_card_has_a_named_help_control_that_opens_the_comments_topic() {
        let mut app = open_excel();
        app.begin_note_draft_at(0, 72.0, 500.0);
        assert!(app.note_draft_open());

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_state(|ctx, app| app.note_draft_ui(ctx), app);
        harness.run();
        harness.get_by_label("Comment help").click();
        harness.run();

        assert!(harness.state().help_open());
        assert_eq!(harness.state().help_topic(), Some(HelpTopic::Comments));
        assert!(
            harness.state().note_draft_open(),
            "opening Help must leave the pending comment alone"
        );
    }

    #[test]
    fn comment_thread_has_a_named_help_control_that_opens_the_comments_topic() {
        let mut app = open_excel();
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 72.0,
                y: 500.0,
                contents: "Root comment".to_owned(),
            },
            None,
        );
        let id = app.annotations()[0].view.id.clone();
        app.open_annotation_popup(0, &id);
        assert!(app.comments.popup_open);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_state(
                |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let layout = CanvasLayout::new(
                            crate::ViewMode::SinglePage,
                            crate::Zoom::default(),
                            crate::CanvasSize::new(900.0, 700.0),
                            &[crate::PageSize::new(612.0, 792.0)],
                            crate::canvas::DEFAULT_GAP,
                            crate::canvas::DEFAULT_PADDING,
                        );
                        app.annotation_popup_ui(ui, &layout, egui::pos2(40.0, 40.0), 24.0);
                    });
                },
                app,
            );
        harness.run();
        harness.get_by_label("Comment help").click();
        harness.run();

        assert!(harness.state().help_open());
        assert_eq!(harness.state().help_topic(), Some(HelpTopic::Comments));
        assert!(
            harness.state().comments.popup_open,
            "opening Help must leave the thread open"
        );
    }

    #[test]
    fn note_is_created_listed_saved_and_reopened() {
        let dir = temp_dir("note");
        let saved = dir.join("annotated.pdf");
        let mut app = open_excel();
        assert_eq!(app.annotation_count(), 0);

        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 72.0,
                y: 600.0,
                contents: "Please check this figure".to_owned(),
            },
            None,
        );
        assert_eq!(app.annotation_count(), 1);
        let entry = app.annotations().first().expect("entry");
        assert_eq!(entry.page, 0);
        assert_eq!(entry.view.contents, "Please check this figure");
        assert_eq!(entry.view.author, app.display_name());
        assert_eq!(entry.view.subtype, AnnotationSubtype::Text);
        assert!(app.state().active_tab().is_some_and(|tab| tab.is_dirty()));

        app.save_active_as(&saved).expect("save");
        let reopened = pdfxi_document::DocumentSession::open(&saved).expect("reopen");
        let listed = list_annotations(reopened.document(), 0).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].contents, "Please check this figure");

        let mut viewer = PdfxiApp::new();
        assert!(matches!(
            viewer.open_document(&saved),
            crate::OpenOutcome::Opened { .. }
        ));
        assert_eq!(viewer.annotation_count(), 1);
        assert_eq!(
            viewer.annotations()[0].view.contents,
            "Please check this figure"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reply_resolve_and_delete_follow_the_badge() {
        let mut app = open_excel();
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 72.0,
                y: 500.0,
                contents: "Root comment".to_owned(),
            },
            None,
        );
        let root = app.annotations()[0].view.id.clone();
        assert_eq!(app.annotation_count(), 1);

        app.dispatch(
            AppCommand::ReplyToAnnotation {
                page: 0,
                id: root.clone(),
                contents: "Agreed".to_owned(),
            },
            None,
        );
        assert_eq!(app.annotation_count(), 2);
        let reply = app
            .annotations()
            .iter()
            .find(|entry| entry.view.parent_id.as_deref() == Some(root.as_str()))
            .expect("reply");
        assert_eq!(reply.view.contents, "Agreed");

        app.dispatch(
            AppCommand::SetAnnotationResolved {
                page: 0,
                id: root.clone(),
                resolved: true,
            },
            None,
        );
        let resolved = app
            .annotations()
            .iter()
            .find(|entry| entry.view.id == root)
            .expect("root");
        assert_eq!(resolved.view.state.as_deref(), Some("Accepted"));
        assert_eq!(app.annotation_count(), 2);

        app.dispatch(AppCommand::DeleteAnnotation { page: 0, id: root }, None);
        assert_eq!(app.annotation_count(), 0, "delete removes the thread");
    }

    #[test]
    fn markup_tools_create_underline_strikeout_and_squiggly() {
        for (command, subtype) in [
            (AppCommand::AddUnderline, "Underline"),
            (AppCommand::AddStrikeout, "StrikeOut"),
            (AppCommand::AddSquiggly, "Squiggly"),
        ] {
            let mut app = open_excel();
            assert!(!app.text_pages.is_empty(), "fixture text must be extracted");
            app.selection
                .drag(TextAnchor::new(0, 0), TextAnchor::new(0, 12));
            assert!(!app.selection_quads().is_empty());

            app.dispatch(command, None);
            assert_eq!(app.annotation_count(), 1, "{subtype}");
            let entry = app.annotations().first().expect("one annotation");
            assert_eq!(entry.view.subtype.as_pdf_name(), subtype);
            assert!(app.comments_error().is_none(), "{:?}", app.comments_error());
            assert_eq!(
                app.status(),
                format!(
                    "{} 1 page(s)",
                    match subtype {
                        "Underline" => "Underlined",
                        "StrikeOut" => "Struck out",
                        _ => "Squiggled",
                    }
                )
            );
        }
    }

    #[test]
    fn markup_without_a_selection_explains_and_adds_nothing() {
        let mut app = open_excel();
        app.selection.clear();
        app.dispatch(AppCommand::AddSquiggly, None);
        assert_eq!(app.annotation_count(), 0);
        let hint = app.comments_hint().expect("hint");
        assert!(hint.contains("Squiggly"), "{hint}");
        assert!(app.status().contains("Select text"));
    }

    #[test]
    fn highlight_uses_the_selection_quads() {
        let mut app = open_excel();
        assert!(!app.text_pages.is_empty(), "fixture text must be extracted");
        let spans = app.text_pages[0].spans().len();
        assert!(spans > 0);
        app.selection
            .drag(TextAnchor::new(0, 0), TextAnchor::new(0, 12));
        assert!(!app.selection_quads().is_empty());

        let generation = app.render_generation();
        app.dispatch(AppCommand::AddHighlight, None);
        assert_eq!(app.annotation_count(), 1);
        assert!(
            app.render_generation() > generation,
            "a highlight edit must reload the canvas source"
        );
        assert!(
            app.textures.is_empty(),
            "old page textures must be dropped after an edit"
        );
        assert!(
            app.raster_cache.is_empty(),
            "old rasters must be dropped after an edit"
        );
        let renderer = app.pdfium_renderer.as_ref().expect("canvas renderer");
        let raster = pdfxi_render::Renderer::render_page(
            renderer,
            pdfxi_render::PageIndex::new(0),
            1.0,
            &pdfxi_render::CancellationToken::new(),
            &mut |_| {},
        )
        .expect("rasterize the edited page");
        assert!(
            raster
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| { pixel[0] > 200 && pixel[1] > 200 && pixel[2] < 150 }),
            "the new highlight must be in the canvas raster, not only the thumbnail"
        );
        let entry = &app.annotations()[0];
        assert_eq!(entry.page, 0);
        assert_eq!(entry.view.subtype, AnnotationSubtype::Highlight);
        assert!(app.selection.selection().is_none_or(|s| s.is_empty()));

        let mut app_without_selection = open_excel();
        app_without_selection.dispatch(AppCommand::AddHighlight, None);
        assert_eq!(app_without_selection.annotation_count(), 0);
        assert!(app_without_selection.comments_hint().is_some());
    }

    #[test]
    fn undo_removes_a_note_from_the_panel_and_from_saved_bytes() {
        let dir = temp_dir("undo");
        let saved = dir.join("undone.pdf");
        let mut app = open_excel();
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 100.0,
                y: 400.0,
                contents: "Temporary".to_owned(),
            },
            None,
        );
        assert_eq!(app.annotation_count(), 1);

        app.undo_document().expect("undo");
        assert_eq!(app.annotation_count(), 0);
        app.save_active_as(&saved).expect("save");
        let reopened = pdfxi_document::DocumentSession::open(&saved).expect("reopen");
        assert!(
            list_annotations(reopened.document(), 0)
                .expect("list")
                .is_empty()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The whole draft flow is reachable without a canvas click: begin, type,
    /// save (one new annotation), then begin a second draft and cancel it.
    #[test]
    fn note_draft_can_be_driven_without_a_click() {
        let mut app = open_excel();
        app.begin_note_draft_at(0, 96.0, 480.0);
        assert!(app.note_draft_open());
        assert_eq!(app.note_draft_text(), Some(""));

        app.set_note_draft_text("Draft written by the harness".to_owned());
        assert_eq!(app.note_draft_text(), Some("Draft written by the harness"));
        app.dispatch(AppCommand::SaveNoteDraft, None);
        assert!(!app.note_draft_open());
        assert_eq!(app.annotation_count(), 1);
        assert_eq!(
            app.annotations()[0].view.contents,
            "Draft written by the harness"
        );

        app.begin_note_draft_at(0, 120.0, 420.0);
        assert!(app.note_draft_open());
        app.dispatch(AppCommand::CancelNoteDraft, None);
        assert!(!app.note_draft_open());
        assert_eq!(app.annotation_count(), 1, "cancel creates nothing");
    }

    /// Produce the annotated document the evidence captures open.
    ///
    /// The note, reply and highlight are created through the same public
    /// commands the UI uses; no demo flag or canned launch content exists.
    #[test]
    fn writes_annotated_document_for_captures() {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out_dir = workspace.join("target/lanes/app/t0242-capture");
        std::fs::create_dir_all(&out_dir).expect("capture folder");
        let output = out_dir.join("commented.pdf");
        let _ = std::fs::remove_file(&output);

        let mut app = open_excel();
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 96.0,
                y: 600.0,
                contents: "Please confirm the totals on this page.".to_owned(),
            },
            None,
        );
        let root = app.annotations()[0].view.id.clone();
        app.dispatch(
            AppCommand::ReplyToAnnotation {
                page: 0,
                id: root,
                contents: "Checked - the totals match.".to_owned(),
            },
            None,
        );
        app.selection
            .drag(TextAnchor::new(0, 0), TextAnchor::new(0, 18));
        app.dispatch(AppCommand::AddHighlight, None);
        assert_eq!(app.annotation_count(), 3);
        app.save_active_as(&output).expect("save capture document");
        assert!(output.is_file(), "capture document must exist");
        let reopened = pdfxi_document::DocumentSession::open(&output).expect("reopen");
        assert_eq!(
            list_annotations(reopened.document(), 0)
                .expect("list")
                .len(),
            3
        );

        // Opening the generated document is not an edit: no dirty marker and no
        // undo entry. The capture shows the tab exactly as a user receives it.
        let mut viewer = PdfxiApp::new();
        assert!(matches!(
            viewer.open_document(&output),
            crate::OpenOutcome::Opened { .. }
        ));
        assert_eq!(viewer.annotation_count(), 3);
        assert!(!viewer.can_undo(), "opening must not create a revision");
        assert!(
            !viewer
                .state()
                .active_tab()
                .is_some_and(|tab| tab.is_dirty())
        );

        // The startup deep link only opens UI state.
        let entry = viewer.annotations()[0].clone();
        viewer.dispatch(
            AppCommand::OpenAnnotation {
                page: entry.page,
                id: entry.view.id,
            },
            None,
        );
        assert!(!viewer.can_undo(), "opening a thread must not edit the PDF");

        // The saved appearance must be in the raster PDFium produces for the
        // canvas at every scale the viewer uses, not just in the thumbnail.
        let renderer =
            pdfxi_render::PdfiumRenderer::from_bytes(std::fs::read(&output).expect("bytes"))
                .expect("render saved file");
        for scale in [0.2_f32, 0.5, 1.0, 1.5] {
            let raster = pdfxi_render::Renderer::render_page(
                &renderer,
                pdfxi_render::PageIndex::new(0),
                scale,
                &pdfxi_render::CancellationToken::new(),
                &mut |_| {},
            )
            .expect("rasterize saved page");
            let has_highlight = raster
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[0] > 200 && pixel[1] > 200 && pixel[2] < 150);
            assert!(
                has_highlight,
                "saved highlight missing from the {scale} scale raster"
            );
        }
    }

    /// Create a note through the same command the palette uses.
    fn add_note_at(app: &mut PdfxiApp, page: usize, x: f32, y: f32, contents: &str) -> String {
        app.dispatch(
            AppCommand::AddNote {
                page,
                x,
                y,
                contents: contents.to_owned(),
            },
            None,
        );
        app.annotations()
            .last()
            .expect("a note was added")
            .view
            .id
            .clone()
    }

    #[test]
    fn hit_test_selects_the_topmost_note_at_its_rect() {
        let mut app = open_excel();
        let first = add_note_at(&mut app, 0, 96.0, 600.0, "First");
        let second = add_note_at(&mut app, 0, 200.0, 600.0, "Second");

        // The note rect is the 24-point icon: click its centre.
        assert_eq!(app.comment_hit_test(0, 108.0, 612.0), Some(first.clone()));
        assert_eq!(app.comment_hit_test(0, 212.0, 612.0), Some(second.clone()));
        assert_eq!(
            app.comment_hit_test(0, 500.0, 100.0),
            None,
            "empty page space selects nothing"
        );
        assert_eq!(
            app.comment_hit_test(1, 108.0, 612.0),
            None,
            "the same point on another page is not a hit"
        );

        // A note added later paints above the earlier one, so it wins.
        let top = add_note_at(&mut app, 0, 96.0, 600.0, "On top");
        assert_eq!(app.comment_hit_test(0, 108.0, 612.0), Some(top));
    }

    #[test]
    fn dragging_a_note_persists_the_new_position_after_reopen() {
        let dir = temp_dir("drag");
        let saved = dir.join("moved.pdf");
        let mut app = open_excel();
        let id = add_note_at(&mut app, 0, 100.0, 500.0, "Move me");

        assert!(app.begin_comment_drag(0, &id, 110.0, 510.0));
        assert!(app.comment_drag_active());
        app.update_comment_drag(140.0, 530.0);
        assert!(app.finish_comment_drag(140.0, 530.0));
        assert!(!app.comment_drag_active());
        let moved = app
            .annotations()
            .iter()
            .find(|entry| entry.view.id == id)
            .expect("moved note");
        assert_eq!((moved.view.rect.x0(), moved.view.rect.y0()), (130.0, 520.0));
        assert_eq!(app.status(), "Comment moved");

        app.save_active_as(&saved).expect("save");
        let reopened = pdfxi_document::DocumentSession::open(&saved).expect("reopen");
        let saved_views = list_annotations(reopened.document(), 0).expect("list");
        assert_eq!(saved_views.len(), 1);
        assert_eq!(
            (saved_views[0].rect.x0(), saved_views[0].rect.y0()),
            (130.0, 520.0)
        );

        // One drag is one undoable session edit.
        assert!(app.can_undo());
        app.undo_document().expect("undo");
        let restored = app
            .annotations()
            .iter()
            .find(|entry| entry.view.id == id)
            .expect("restored note");
        assert_eq!(
            (restored.view.rect.x0(), restored.view.rect.y0()),
            (100.0, 500.0)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_removes_only_the_selected_note() {
        let mut app = open_excel();
        let keep = add_note_at(&mut app, 0, 80.0, 640.0, "Keep me");
        let remove = add_note_at(&mut app, 0, 300.0, 400.0, "Delete me");
        assert_eq!(app.annotation_count(), 2);

        assert!(app.begin_comment_drag(0, &remove, 310.0, 410.0));
        assert!(
            !app.finish_comment_drag(310.0, 410.0),
            "a click selects without moving"
        );
        assert!(app.delete_selected_comment());
        assert_eq!(app.annotation_count(), 1);
        assert_eq!(app.annotations()[0].view.id, keep);
        assert!(app.comments_error().is_none(), "{:?}", app.comments_error());
    }

    #[test]
    fn escape_and_a_tool_switch_disarm_the_comment_tool() {
        let mut app = open_excel();
        app.dispatch(AppCommand::Comment, None);
        assert!(app.note_tool_active());
        app.dispatch(AppCommand::ClearSelection, None);
        assert!(!app.note_tool_active(), "Escape disarms the note tool");

        app.dispatch(AppCommand::Comment, None);
        assert!(app.note_tool_active());
        app.select_tool(crate::Toolset::Select);
        assert!(
            !app.note_tool_active(),
            "a tool switch disarms the note tool"
        );

        let id = add_note_at(&mut app, 0, 120.0, 560.0, "Selectable");
        assert!(app.begin_comment_drag(0, &id, 130.0, 570.0));
        assert!(app.comment_drag_active());
        app.select_tool(crate::Toolset::Hand);
        assert!(!app.comment_drag_active(), "no drag survives a tool switch");
        assert!(app.selected_annotation().is_none());
    }
}
