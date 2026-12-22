//! Comments and markup: rail badge, side panel, page popup, note and highlight.
//!
//! All PDF mutation goes through `pdfxi_edit::document_annotations` on a clone
//! of the active session's document, which is then committed as one
//! `DocumentSession::edit`. That makes every action undoable and saved with the
//! document, and it keeps the shell free of annotation semantics.

use pdfxi_core::{Dictionary, Document, Object, ObjectId};
use pdfxi_edit::document_annotations::{delete_annotation_object, move_annotation_object};
use pdfxi_edit::{
    AnnotationKind, AnnotationState, AnnotationSubtype, AnnotationView, NOTE_ICON_SIZE, Point,
    Rect, add_highlight, add_squiggly, add_strikeout, add_text_note, add_underline,
    list_annotations,
};
use pdfxi_security::Permission;

use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

use super::document_view::canvas_owns_canvas_pointer;
use super::session::PageDisplayFrame;
use crate::canvas::{CanvasLayout, CanvasRect};
use crate::design::typography::TypeRole;
use crate::design::{Icon, Palette, icon, radii};
use crate::ui::{AppCommand, HelpTopic, PdfxiApp, screen_to_canvas};

/// One annotation in the open document, with its zero-based page.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotationEntry {
    /// Zero-based page that owns the annotation.
    pub page: usize,
    /// The indirect object holding the annotation dictionary.
    ///
    /// Selection, hit testing, movement and deletion key on this value, not on
    /// `/NM`, which a file may omit or repeat.
    pub object: ObjectId,
    /// The annotation as the library reads it.
    pub view: AnnotationView,
}

/// Prefix of the opaque annotation handle a comment command carries.
const ANNOTATION_HANDLE_PREFIX: &str = "pdfxi-ann";

/// A stable command handle for one annotation: its page and object identity.
///
/// `/NM` is optional and not unique, so a comment action must never carry it.
/// The handle encodes the zero-based page, the indirect object number and its
/// generation, which is exactly what [`AnnotationEntry::object`] needs to find
/// the clicked annotation again.
pub(crate) fn annotation_handle(page: usize, object: ObjectId) -> String {
    format!(
        "{ANNOTATION_HANDLE_PREFIX}:{page}:{}:{}",
        object.number, object.generation
    )
}

/// Parse a handle produced by [`annotation_handle`].
///
/// Returns `None` for anything else, including a legacy `/NM` string, so the
/// caller can tell an object handle from a name without guessing.
fn parse_annotation_handle(handle: &str) -> Option<(usize, ObjectId)> {
    let mut parts = handle.split(':');
    if parts.next() != Some(ANNOTATION_HANDLE_PREFIX) {
        return None;
    }
    let page = parts.next()?.parse().ok()?;
    let number = parts.next()?.parse().ok()?;
    let generation = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((page, ObjectId::new(number, generation)))
}

/// Read one annotation dictionary by object from a candidate document.
fn annotation_dictionary(document: &Document, object: ObjectId) -> Result<Dictionary, String> {
    match document.object(object) {
        Ok(Object::Dictionary(dictionary)) => Ok(dictionary),
        Ok(_) => Err("The annotation is malformed".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

/// Replace `/State` and `/StateModel` on one annotation object.
///
/// The library's `set_state` addresses an annotation by `/NM`, so it cannot be
/// used for a comment the panel selected by object. The dictionary shape is the
/// same one the library writes.
fn set_state_object(
    document: &mut Document,
    object: ObjectId,
    state: AnnotationState,
) -> Result<(), String> {
    let mut dictionary = annotation_dictionary(document, object)?;
    dictionary.insert(
        "State".to_owned(),
        Object::Name(state.as_pdf_name().to_owned()),
    );
    dictionary.insert("StateModel".to_owned(), Object::Name("Review".to_owned()));
    document
        .set_object(object, Object::Dictionary(dictionary))
        .map_err(|error| error.to_string())
}

/// Replace `/Contents` and `/M` on one annotation object.
///
/// The object-addressed counterpart of the library's `update_contents`, which
/// resolves through `/NM`.
fn update_contents_object(
    document: &mut Document,
    object: ObjectId,
    contents: &str,
) -> Result<(), String> {
    let mut dictionary = annotation_dictionary(document, object)?;
    dictionary.insert(
        "Contents".to_owned(),
        Object::String(pdfxi_core::encode_text_string(contents)),
    );
    dictionary.insert(
        "M".to_owned(),
        Object::String(pdfxi_core::encode_text_string(&pdf_date_now())),
    );
    document
        .set_object(object, Object::Dictionary(dictionary))
        .map_err(|error| error.to_string())
}

/// The current UTC time as a PDF date string (`D:YYYYMMDDHHmmSSZ`).
fn pdf_date_now() -> String {
    const FORMAT: &[time::format_description::FormatItem<'static>] =
        time::macros::format_description!("[year][month][day][hour][minute][second]");
    let stamp = OffsetDateTime::now_utc().format(FORMAT).unwrap_or_default();
    format!("D:{stamp}Z")
}

/// Reparse a staged candidate so a just-written object can be read back.
///
/// [`Document::object`] resolves through the source bytes and ignores staged
/// changes, so a newly added annotation dictionary is only readable after the
/// staged revision is parsed again.
fn restage(document: &Document) -> Result<Document, String> {
    let bytes = document
        .save_incremental()
        .map_err(|error| error.to_string())?;
    Document::from_bytes(bytes).map_err(|error| error.to_string())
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
    /// Annotation object; a reply is always resolved to its thread root.
    pub object: ObjectId,
    /// Pointer position at the press, in PDF user space.
    pub origin_x: f32,
    /// Pointer position at the press, in PDF user space.
    pub origin_y: f32,
    /// Latest pointer position, in PDF user space.
    pub current_x: f32,
    /// Latest pointer position, in PDF user space.
    pub current_y: f32,
    /// Pointer position at the press, in screen points.
    pub origin_screen: Option<egui::Pos2>,
    /// Latest pointer position, in screen points.
    pub current_screen: Option<egui::Pos2>,
}

/// Comments state owned by the shell.
#[derive(Default)]
pub(crate) struct CommentsUiState {
    pub(crate) entries: Vec<AnnotationEntry>,
    /// Selected page and annotation object, never a `/NM` identifier.
    pub(crate) selected: Option<(usize, ObjectId)>,
    /// Whether a comment press owns the current pointer gesture.
    pub(crate) press_held: bool,
    pub(crate) popup_open: bool,
    /// The window rectangle of the thread popup as it was last drawn.
    ///
    /// `None` until a frame actually paints the popup. The document view uses
    /// it to tell a drawn window from stale popup state (BUG-052).
    pub(crate) popup_rect: Option<egui::Rect>,
    pub(crate) reply_text: String,
    pub(crate) editing: bool,
    pub(crate) edit_text: String,
    pub(crate) note_draft: Option<NoteDraft>,
    /// One-shot request for the note draft's text box to take the keyboard.
    ///
    /// Set when a draft opens and consumed by the card once the pointer is up
    /// and the box really holds focus, so the release of the opening click
    /// cannot hand the keyboard to the canvas instead.
    pub(crate) note_draft_focus: bool,
    /// Frames the pending focus request may still be retried.
    ///
    /// The request is bounded so a box that can never take focus (for example
    /// while another modal owns the keyboard) stops asking instead of stealing
    /// focus later from a field the user picked.
    pub(crate) note_draft_focus_frames: u8,
    pub(crate) note_tool: bool,
    pub(crate) drag: Option<CommentDrag>,
    /// Pages that reached the visible canvas in the last frame.
    ///
    /// `delete_selected_comment` accepts a selection on any of these pages, not
    /// only `DocumentTab::current_page`, so Continuous view can delete a note
    /// the user can see on a page that is not the tab's active page.
    pub(crate) visible_pages: Vec<usize>,
    pub(crate) hint: Option<String>,
    pub(crate) error: Option<String>,
    /// The label rectangles actually painted in the last frame, as
    /// `(page, object, screen rect)`.
    ///
    /// Recorded only for tests: a label layout bug is invisible to a state
    /// assertion, so the widget tests check the geometry the overlay really
    /// drew instead of recomputing it (BUG-056).
    #[cfg(test)]
    pub(crate) drawn_labels: Vec<(usize, ObjectId, egui::Rect)>,
    next_id: u64,
}

impl CommentsUiState {
    /// Clear everything tied to the previous document.
    fn reset_document(&mut self) {
        self.entries.clear();
        self.selected = None;
        self.popup_open = false;
        self.popup_rect = None;
        self.reply_text.clear();
        self.editing = false;
        self.edit_text.clear();
        self.note_draft = None;
        self.note_draft_focus = false;
        self.note_draft_focus_frames = 0;
        self.note_tool = false;
        self.drag = None;
        self.visible_pages.clear();
        self.press_held = false;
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

/// Whether the annotation's `/F` flags allow it to be drawn and hit-tested.
///
/// Hidden (bit 2) and NoView (bit 6) both suppress the annotation.
fn is_visible_entry(entry: &AnnotationEntry) -> bool {
    entry.view.is_visible()
}

/// Whether the annotation is a thread reply rather than a root.
fn is_reply_entry(entry: &AnnotationEntry) -> bool {
    entry.view.parent_object.is_some()
}

/// Prefix of the typed certificate-signature appearance note.
///
/// The only durable marker on a note written by an older build without `/F`
/// Locked. Shared with the signing module so there is one definition.
pub(crate) const SIGNATURE_NOTE_PREFIX: &str = "pdfxi-signature-";

/// Status reported when a write is refused because the comment is locked.
pub(crate) const LOCKED_COMMENT_STATUS: &str = "Locked comments cannot be changed";

/// Explanation shown on a disabled control and in the comment error line.
const LOCKED_COMMENT_HINT: &str = "Locked comments cannot be changed.";

/// Frames the Add comment box may retry its focus request before giving up.
///
/// The box opens on the press frame of a click; the request has to survive the
/// matching release, which arrives on the next displayed frame at any refresh
/// rate, and then stop. A short budget gives egui the frame it needs to move
/// focus without ever stealing the keyboard later from a field the user picked.
const NOTE_DRAFT_FOCUS_FRAMES: u8 = 8;

/// Whether the entry is the certificate-signature typed appearance note.
fn is_signature_note(entry: &AnnotationEntry) -> bool {
    entry.view.subtype == AnnotationSubtype::Text
        && entry.view.id.starts_with(SIGNATURE_NOTE_PREFIX)
}

/// Whether a listed annotation is a review comment the panel shows.
///
/// `/Link` and `/Widget` annotations are page furniture: navigation targets and
/// form fields, including a signature field's widget. `/Popup` is a thread's
/// own window, not a comment. None of them is a Comments row, so none of them
/// reaches the badge count (BUG-040).
fn is_comment_entry(view: &AnnotationView) -> bool {
    !matches!(&view.subtype, AnnotationSubtype::Other(name)
        if name.eq_ignore_ascii_case("Widget")
            || name.eq_ignore_ascii_case("Link")
            || name.eq_ignore_ascii_case("Popup"))
}

/// Screen-space movement, in points, below which a press is a click, not a drag.
///
/// A note icon is 24 points square, so a 6-point tolerance still lets a
/// deliberate small drag start while an imprecise click only selects.
const COMMENT_CLICK_TOLERANCE: f32 = 6.0;

/// The canvas label for a thread root, with a reply-count suffix.
fn thread_label(contents: &str, replies: usize) -> String {
    let mut label = comment_label(contents);
    if replies > 0 {
        let noun = if replies == 1 { "reply" } else { "replies" };
        label.push_str(&format!(" (+{replies} {noun})"));
    }
    label
}

/// Largest hover-tooltip preview, in characters.
///
/// A note can carry a production-length body, and an unbounded tooltip would
/// grow without limit and cover the page. 512 characters still show a full
/// paragraph, and the rest stays in the thread popup.
pub(crate) const COMMENT_TOOLTIP_MAX_CHARS: usize = 512;

/// The hover text for a comment label, capped with an ellipsis.
fn comment_tooltip(contents: &str) -> String {
    let mut chars = contents.chars();
    let mut preview: String = chars.by_ref().take(COMMENT_TOOLTIP_MAX_CHARS).collect();
    if chars.next().is_some() {
        preview.push('…');
    }
    preview
}

/// Gap between a note icon and its label, in screen points.
///
/// Two points is a visible hairline at 100%: the label reads as a separate chip
/// instead of touching the icon's baked-in text lines.
const COMMENT_LABEL_GAP: f32 = 2.0;

/// Place a thread label beside a note icon without covering it.
///
/// The label is an opaque chip, so it must not sit on the icon (whose baked-in
/// text line would be hidden), on an already-drawn label, or, where it can be
/// avoided cheaply, on a text-bearing area of the page. The preferred positions
/// are, in order, directly above the icon, directly below it, to its right and
/// to its left.
///
/// Each candidate is first slid horizontally inside `page` (T-0454), so a note
/// near the left edge still gets a whole-chip candidate above or below instead
/// of rejecting both and falling back onto the body text. A candidate is used
/// only when the slid rect lies wholly inside the page and does not cover the
/// icon; among those, one that avoids every rectangle in `occupied` is preferred
/// over one that does not, so a cluster of notes staggers its chips instead of
/// stacking them on a rotated page (BUG-056). Ties and the avoidable group are
/// decided by the smallest overlap with `text` (already-mapped span
/// rectangles), and the fixed order above breaks remaining ties. When no side
/// fits whole, the preferred above/below side is clamped into the page, so a
/// small page still shows a readable label; that clamped chip can cover body
/// text and is the documented trade-off.
fn place_comment_label(
    icon: egui::Rect,
    label: egui::Vec2,
    page: egui::Rect,
    text: &[egui::Rect],
    occupied: &[egui::Rect],
) -> egui::Rect {
    let width = label.x.max(0.0);
    let height = label.y.max(0.0);
    let extent = egui::vec2(width, height);
    let centered_x = icon.center().x - width / 2.0;
    let raw_candidates = [
        egui::Rect::from_min_size(
            egui::pos2(centered_x, icon.top() - COMMENT_LABEL_GAP - height),
            extent,
        ),
        egui::Rect::from_min_size(
            egui::pos2(centered_x, icon.bottom() + COMMENT_LABEL_GAP),
            extent,
        ),
        egui::Rect::from_min_size(
            egui::pos2(icon.right() + COMMENT_LABEL_GAP, icon.top()),
            extent,
        ),
        egui::Rect::from_min_size(
            egui::pos2(icon.left() - COMMENT_LABEL_GAP - width, icon.top()),
            extent,
        ),
    ];
    // Slide horizontally inside the page before choosing a side. Only `x` moves:
    // the side still has to fit vertically, and a label too wide for the page
    // cannot be made to fit by sliding.
    let max_x = (page.right() - width).max(page.left());
    let candidates = raw_candidates.map(|rect| {
        egui::Rect::from_min_size(
            egui::pos2(rect.left().clamp(page.left(), max_x), rect.top()),
            extent,
        )
    });
    let inside = |rect: egui::Rect| {
        rect.left() >= page.left()
            && rect.right() <= page.right()
            && rect.top() >= page.top()
            && rect.bottom() <= page.bottom()
    };
    let overlap = |rect: egui::Rect| {
        text.iter().fold(0.0_f32, |sum, span| {
            let hit = rect.intersect(*span);
            sum + hit.width().max(0.0) * hit.height().max(0.0)
        })
    };
    // Stable order keeps "above" the tie-break winner, so a page with no text
    // spans places the label exactly where it did before.
    let mut best: Option<(egui::Rect, f32, bool)> = None;
    for candidate in candidates {
        if !inside(candidate) || candidate.intersects(icon) {
            continue;
        }
        let blocked = occupied.iter().any(|other| candidate.intersects(*other));
        let score = overlap(candidate);
        // A free candidate always beats a blocked one; text overlap decides
        // inside each group, and the stable order breaks the remaining ties.
        let better = best.is_none_or(|(_, best_score, best_blocked)| {
            (blocked, score) < (best_blocked, best_score)
        });
        if better {
            best = Some((candidate, score, blocked));
        }
    }
    if let Some((fitting, _, _)) = best {
        return fitting;
    }
    // Nothing fits whole; keep the preferred above/below side and slide it
    // inside the page, so a small page still shows a readable label. The two
    // clamped sides are tried in order, and a side that avoids the labels
    // already drawn wins over one that covers them (BUG-056).
    let prefer_above = icon.top() - COMMENT_LABEL_GAP - height >= page.top();
    let max_y = (page.bottom() - height).max(page.top());
    let clamp = |rect: egui::Rect| {
        egui::Rect::from_min_size(
            egui::pos2(
                rect.left().clamp(page.left(), max_x),
                rect.top().clamp(page.top(), max_y),
            ),
            extent,
        )
    };
    let clamped_above = clamp(candidates[0]);
    let clamped_below = clamp(candidates[1]);
    let (first, second) = if prefer_above {
        (clamped_above, clamped_below)
    } else {
        (clamped_below, clamped_above)
    };
    let usable = |rect: egui::Rect| {
        !rect.intersects(icon) && !occupied.iter().any(|other| rect.intersects(*other))
    };
    if usable(first) {
        return first;
    }
    if usable(second) {
        return second;
    }
    let clamped = first;
    if clamped.intersects(icon) {
        let above = egui::Rect::from_min_size(
            egui::pos2(clamped.left(), icon.top() - COMMENT_LABEL_GAP - height),
            extent,
        );
        if !above.intersects(icon) && above.top() >= page.top() {
            return above;
        }
        let below = egui::Rect::from_min_size(
            egui::pos2(clamped.left(), icon.bottom() + COMMENT_LABEL_GAP),
            extent,
        );
        if !below.intersects(icon) && below.bottom() <= page.bottom() {
            return below;
        }
    }
    clamped
}

/// The page-local rectangle of an in-flight drag preview.
///
/// The drag delta is in PDF user space (`x` right, `y` up), so it is applied to
/// the stored PDF rectangle and the *moved* rectangle is mapped through the
/// page's [`PageDisplayFrame`]. Adding the delta to a page-local rectangle
/// instead would be wrong on a page with an intrinsic `/Rotate` (T-0454): a
/// quarter turn swaps the axes, so the outline would travel across the page
/// while the commit travelled along it.
fn comment_drag_preview_local(
    frame: PageDisplayFrame,
    rect: Rect,
    dx: f32,
    dy: f32,
) -> Option<CanvasRect> {
    let moved = Rect::new(
        rect.x0() + dx,
        rect.y0() + dy,
        rect.x1() + dx,
        rect.y1() + dy,
    )
    .ok()?;
    frame.pdf_rect_to_local(moved)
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

/// Clamp a drag delta so the annotation stays inside the visible page.
///
/// An annotation wider or taller than the visible page cannot stay fully
/// inside; its delta is then zero rather than an inverted clamp range. The
/// bounds are the CropBox intersected with the MediaBox, so a cropped page
/// clamps against `50..562` rather than the full `0..612` medium.
fn clamp_comment_delta(rect: Rect, visible: Rect, dx: f32, dy: f32) -> (f32, f32) {
    let clamp = |delta: f32, low: f32, high: f32| {
        if high >= low && delta.is_finite() {
            delta.clamp(low, high)
        } else {
            0.0
        }
    };
    (
        clamp(dx, visible.x0() - rect.x0(), visible.x1() - rect.x1()),
        clamp(dy, visible.y0() - rect.y0(), visible.y1() - rect.y1()),
    )
}

/// The page-local icon rectangle a note placed at `(x_down, y_down)` occupies.
///
/// The annotation library anchors a sticky note at its icon's **lower-left**
/// corner, so the click point is the bottom of the 24-point icon, not its top.
/// The rectangle is slid inward at the page edges, and the same helper feeds the
/// ghost marker and the committed note so the preview cannot drift from the
/// result.
#[must_use]
pub(crate) fn note_icon_local(
    page_width_pt: f32,
    page_height_pt: f32,
    x_down_pt: f32,
    y_down_pt: f32,
) -> CanvasRect {
    let extent = NOTE_ICON_SIZE;
    let x = x_down_pt.clamp(0.0, (page_width_pt - extent).max(0.0));
    let bottom = y_down_pt.clamp(extent.min(page_height_pt), page_height_pt.max(0.0));
    let y = (bottom - extent).max(0.0);
    CanvasRect::new(x, y, extent, extent)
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
        let (page, object) = self.comments.selected?;
        self.entry_by_object(page, object)
            .map(|entry| (entry.page, &entry.view))
    }

    /// The entry for one page object, if it is still listed.
    fn entry_by_object(&self, page: usize, object: ObjectId) -> Option<&AnnotationEntry> {
        self.comments
            .entries
            .iter()
            .find(|entry| entry.page == page && entry.object == object)
    }

    /// Resolve a reply's object to its thread root on the same page.
    ///
    /// `/IRT` links replies by object, so the walk does not depend on `/NM`.
    /// A missing root, or a malformed cycle, resolves to the object itself.
    fn thread_root_object(&self, page: usize, object: ObjectId) -> ObjectId {
        let mut current = object;
        for _ in 0..64 {
            let Some(entry) = self.entry_by_object(page, current) else {
                return current;
            };
            let Some(parent) = entry.view.parent_object else {
                return current;
            };
            if self.entry_by_object(page, parent).is_none() {
                return current;
            }
            current = parent;
        }
        current
    }

    /// How many replies hang under the root object on `page`.
    fn reply_count(&self, page: usize, root: ObjectId) -> usize {
        self.comments
            .entries
            .iter()
            .filter(|entry| entry.page == page && entry.view.parent_object == Some(root))
            .count()
    }

    /// Whether a comment entry's page is laid out and reaches the visible canvas.
    ///
    /// The overlay culls anything else: a page index that is no longer in the
    /// layout (a stale entry after a document change) or a page scrolled wholly
    /// outside `clip` claims neither a marker, a label nor a hover-tooltip
    /// interaction.
    fn comment_entry_in_view(
        &self,
        layout: &CanvasLayout,
        entry: &AnnotationEntry,
        origin: egui::Pos2,
        pad_x: f32,
        clip: egui::Rect,
    ) -> bool {
        layout.pages().get(entry.page).is_some()
            && self
                .page_screen_rect(layout, origin, pad_x, entry.page)
                .intersects(clip)
    }

    /// Record which pages the canvas currently shows.
    ///
    /// Called once per rendered canvas frame with the same layout and clip the
    /// overlay uses, so `Delete` can tell a note on a visible page from one that
    /// is scrolled out of view. The list is replaced rather than merged: a page
    /// that left the viewport in this frame is no longer visible.
    pub(crate) fn record_visible_comment_pages(
        &mut self,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
        clip: egui::Rect,
    ) {
        self.comments.visible_pages = layout
            .pages()
            .iter()
            .filter(|geometry| {
                self.page_screen_rect(layout, origin, pad_x, geometry.page)
                    .intersects(clip)
            })
            .map(|geometry| geometry.page)
            .collect();
    }

    /// One label per visible, draggable thread root on the canvas.
    ///
    /// Replies are never returned as independent labels; a root with replies
    /// carries a `(+N reply|replies)` suffix in its text.
    #[must_use]
    pub fn visible_comment_labels(&self) -> Vec<(usize, ObjectId, String)> {
        self.comments
            .entries
            .iter()
            .filter(|entry| {
                is_draggable_entry(entry) && is_visible_entry(entry) && !is_reply_entry(entry)
            })
            .map(|entry| {
                (
                    entry.page,
                    entry.object,
                    thread_label(
                        &entry.view.contents,
                        self.reply_count(entry.page, entry.object),
                    ),
                )
            })
            .collect()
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
                    entries.extend(views.into_iter().filter(is_comment_entry).map(|view| {
                        AnnotationEntry {
                            page,
                            object: view.object,
                            view,
                        }
                    }))
                }
                Err(error) => {
                    self.comments.error = Some(error.to_string());
                }
            }
        }
        self.comments.entries = entries;
        if let Some((page, object)) = self.comments.selected
            && !self
                .comments
                .entries
                .iter()
                .any(|entry| entry.page == page && entry.object == object)
        {
            self.comments.selected = None;
            self.comments.popup_open = false;
            self.comments.popup_rect = None;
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
        // The Comment tool's next click and the note drag it produces must not
        // compete with an open thread window (BUG-052).
        self.close_annotation_popup();
        self.comments.hint = Some("Click a page to place a comment.".to_owned());
        self.status = "Comment: click a page to place a note".to_owned();
    }

    /// Begin a note draft at a PDF user-space point (bottom-left origin).
    ///
    /// This is the public entry point the annotation flow uses once a pointer
    /// has been mapped; it creates no annotation until `SaveNoteDraft` runs.
    /// Callers with page-local coordinates should use
    /// `Self::begin_note_draft_at_pointer` so the MediaBox origin and the
    /// icon's lower-left anchor are applied once.
    pub fn begin_note_draft_at(&mut self, page: usize, x: f32, y: f32) {
        self.comments.note_draft = Some(NoteDraft {
            page,
            x,
            y,
            text: String::new(),
        });
        self.comments.note_draft_focus = true;
        self.comments.note_draft_focus_frames = NOTE_DRAFT_FOCUS_FRAMES;
        self.comments.note_tool = false;
        self.comments.hint = None;
    }

    /// Begin a note draft for a page-local pointer (top-left origin, `y` down).
    ///
    /// Applies [`note_icon_local`] and then [`Self::page_local_rect_to_pdf`], so
    /// an offset CropBox and a page's own `/Rotate` commit exactly the icon
    /// rectangle the ghost draws. Mapping the whole rectangle, not just one
    /// corner, keeps the library's lower-left anchor from mirroring the icon on
    /// a quarter-turned page.
    pub(crate) fn begin_note_draft_at_pointer(&mut self, page: usize, x_down: f32, y_down: f32) {
        let Some(size) = self.page_sizes.get(page).copied() else {
            return;
        };
        let icon = note_icon_local(size.width_pt, size.height_pt, x_down, y_down);
        // The library places the icon's lower-left corner at the point.
        let Some(rect) = self.page_local_rect_to_pdf(page, icon) else {
            return;
        };
        self.begin_note_draft_at(page, rect.x0(), rect.y0());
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

    /// Whether writes to this comment must be refused.
    ///
    /// A `/F` ReadOnly or Locked flag refuses every write. A legacy
    /// `pdfxi-signature-N` note written without the flag is refused the same
    /// way: rewriting the signed bytes to add the flag would append a revision
    /// after the signature and clear the E-signed badge. The id test runs at
    /// action time, so the refusal never depends on a frame having drawn
    /// `lock_legacy_signature_notes` (BUG-040).
    fn entry_is_locked(entry: &AnnotationEntry) -> bool {
        entry.view.is_immutable() || is_signature_note(entry)
    }

    /// Whether `object` or its thread root is locked against writes.
    fn comment_target_locked(&self, page: usize, object: ObjectId) -> bool {
        let root = self.thread_root_object(page, object);
        [object, root].into_iter().any(|object| {
            self.entry_by_object(page, object)
                .is_some_and(Self::entry_is_locked)
        })
    }

    /// Resolve a command handle to one annotation object on `page`.
    ///
    /// An object handle from [`annotation_handle`] wins and is never allowed to
    /// fall back to a name: a stale handle resolves to nothing. A plain string
    /// is only accepted for the dispatch-coverage harness, which predates the
    /// handle, and is turned into the matching entry's object before any
    /// action runs.
    fn annotation_object(&self, page: usize, handle: &str) -> Option<ObjectId> {
        if let Some((handle_page, object)) = parse_annotation_handle(handle) {
            if handle_page != page {
                return None;
            }
            return self.entry_by_object(page, object).map(|entry| entry.object);
        }
        self.comments
            .entries
            .iter()
            .find(|entry| entry.page == page && entry.view.id == handle)
            .map(|entry| entry.object)
    }

    /// Scroll to and open the popup for one annotation handle.
    pub(crate) fn open_annotation_popup(&mut self, page: usize, handle: &str) {
        let Some(object) = self.annotation_object(page, handle) else {
            return;
        };
        let root = self.thread_root_object(page, object);
        self.comments.selected = Some((page, root));
        self.comments.popup_open = true;
        self.comments.popup_rect = None;
        self.comments.editing = false;
        self.comments.reply_text.clear();
        self.pending_page_scroll = Some(page);
    }

    /// Close the annotation popup.
    pub(crate) fn close_annotation_popup(&mut self) {
        self.comments.popup_open = false;
        self.comments.popup_rect = None;
        self.comments.selected = None;
        self.comments.editing = false;
    }

    /// Reply to the thread that owns the annotation handle.
    pub(crate) fn reply_to_annotation(&mut self, page: usize, handle: &str, contents: &str) {
        let contents = contents.trim();
        if contents.is_empty() {
            return;
        }
        let Some(object) = self.annotation_object(page, handle) else {
            self.comments.error = Some("The comment is no longer in the document".to_owned());
            return;
        };
        let root = self.thread_root_object(page, object);
        if self.comment_target_locked(page, object) {
            self.comments.error = Some(LOCKED_COMMENT_HINT.to_owned());
            self.status = LOCKED_COMMENT_STATUS.to_owned();
            return;
        }
        match self.reply_to_object(page, root, contents) {
            Ok(()) => {
                self.comments.reply_text.clear();
                self.comments.error = None;
                self.status = "Reply added".to_owned();
            }
            Err(error) => self.comments.error = Some(error),
        }
    }

    /// Resolve or reopen the annotation that owns the handle.
    ///
    /// The view is addressed by object, not `/NM`, so a reply row toggles that
    /// reply's own `/State` instead of its thread root's (T-0454). A root row
    /// still sets the root's state; the review badge follows the root.
    pub(crate) fn set_annotation_resolved(&mut self, page: usize, handle: &str, resolved: bool) {
        let state = if resolved {
            AnnotationState::Accepted
        } else {
            AnnotationState::Unmarked
        };
        let Some(object) = self.annotation_object(page, handle) else {
            self.comments.error = Some("The comment is no longer in the document".to_owned());
            return;
        };
        if self.comment_target_locked(page, object) {
            self.comments.error = Some(LOCKED_COMMENT_HINT.to_owned());
            self.status = LOCKED_COMMENT_STATUS.to_owned();
            return;
        }
        let result = (|| -> Result<(), String> {
            let (tab, mut candidate) = self.annotation_target()?;
            set_state_object(&mut candidate, object, state)?;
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

    /// Replace the text of the thread that owns the annotation handle.
    pub(crate) fn update_annotation_contents(&mut self, page: usize, handle: &str, contents: &str) {
        let Some(object) = self.annotation_object(page, handle) else {
            self.comments.error = Some("The comment is no longer in the document".to_owned());
            return;
        };
        if self.comment_target_locked(page, object) {
            self.comments.error = Some(LOCKED_COMMENT_HINT.to_owned());
            self.status = LOCKED_COMMENT_STATUS.to_owned();
            return;
        }
        let root = self.thread_root_object(page, object);
        let result = (|| -> Result<(), String> {
            let (tab, mut candidate) = self.annotation_target()?;
            update_contents_object(&mut candidate, root, contents)?;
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

    /// Delete the annotation that owns the handle.
    ///
    /// The handle is resolved to the annotation object, never to `/NM`. The
    /// library removes the addressed object and every `/IRT` reply below it in
    /// one edit, so a root row deletes the whole thread while a reply row
    /// deletes only that reply (and its `/Popup`) and leaves the root and the
    /// other replies intact (T-0454). A locked or read-only target refuses with
    /// a status and appends no revision.
    pub(crate) fn delete_annotation(&mut self, page: usize, handle: &str) {
        let Some(object) = self.annotation_object(page, handle) else {
            self.comments.error = Some("The comment is no longer in the document".to_owned());
            return;
        };
        if self.comment_target_locked(page, object) {
            self.comments.error = Some("This comment is locked and cannot be deleted.".to_owned());
            self.status = "Locked comments cannot be deleted".to_owned();
            return;
        }
        let result = self.delete_comment_object(page, object);
        match result {
            Ok(()) => {
                self.comments.error = None;
                self.comments.popup_open = false;
                self.comments.popup_rect = None;
                self.comments.selected = None;
                self.status = "Comment deleted".to_owned();
            }
            Err(error) => {
                self.status = "Comment could not be deleted".to_owned();
                self.comments.error = Some(error);
            }
        }
    }

    /// Add a reply note linked to `root` by its `/IRT` object reference.
    ///
    /// The library's `reply_to` addresses its parent by `/NM`, which may be
    /// missing or repeated, so the shell adds the note through the public
    /// writer and links it to the root object itself. The note is anchored at
    /// the root rectangle's lower-left corner, so a note thread keeps an exact
    /// overlap and a markup reply sits at the start of its highlight.
    fn reply_to_object(
        &mut self,
        page: usize,
        root: ObjectId,
        contents: &str,
    ) -> Result<(), String> {
        let Some(entry) = self.entry_by_object(page, root) else {
            return Err("The comment is no longer in the document".to_owned());
        };
        if Self::entry_is_locked(entry) {
            return Err("This comment is locked and cannot be replied to.".to_owned());
        }
        let rect = entry.view.rect;
        let author = self.settings.display_name.clone();
        let note_id = self.next_annotation_id(page, "reply");
        let (tab, mut candidate) = self.annotation_target()?;
        let created = add_text_note(
            &mut candidate,
            page,
            Point::new(rect.x0(), rect.y0()),
            contents,
            &author,
            &note_id,
        )
        .map_err(|error| error.to_string())?;
        // `Document::object` reads the source bytes, not the staged changes, so
        // the new note is reparsed before its dictionary is linked to the root.
        let mut staged = restage(&candidate)?;
        let mut dictionary = annotation_dictionary(&staged, created.object)?;
        dictionary.insert("IRT".to_owned(), Object::Reference(root));
        dictionary.insert("RT".to_owned(), Object::Name("R".to_owned()));
        staged
            .set_object(created.object, Object::Dictionary(dictionary))
            .map_err(|error| error.to_string())?;
        self.commit_annotation(tab, staged, ())
    }

    /// The topmost visible note, stamp or ink annotation at a PDF point.
    ///
    /// `x` and `y` are PDF user-space points (bottom-left origin). Annotations
    /// are tested from the end of the page's `/Annots` array, which is the paint
    /// order, so the annotation drawn on top wins. Hidden and NoView
    /// annotations are skipped, and a reply resolves to its thread root, so a
    /// reply can never be an independent hit target.
    #[must_use]
    pub fn comment_hit_test_object(&self, page: usize, x: f32, y: f32) -> Option<ObjectId> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        self.comments
            .entries
            .iter()
            .rev()
            .filter(|entry| {
                entry.page == page && is_draggable_entry(entry) && is_visible_entry(entry)
            })
            .find(|entry| {
                let rect = entry.view.rect;
                x >= rect.x0() - COMMENT_HIT_SLOP
                    && x <= rect.x1() + COMMENT_HIT_SLOP
                    && y >= rect.y0() - COMMENT_HIT_SLOP
                    && y <= rect.y1() + COMMENT_HIT_SLOP
            })
            .map(|entry| self.thread_root_object(page, entry.object))
    }

    /// The `/NM` of the thread root under a point, for compatibility.
    ///
    /// Prefer [`Self::comment_hit_test_object`]; a missing `/NM` returns an
    /// empty string and a duplicated one is ambiguous by definition.
    #[must_use]
    pub fn comment_hit_test(&self, page: usize, x: f32, y: f32) -> Option<String> {
        let object = self.comment_hit_test_object(page, x, y)?;
        self.entry_by_object(page, object)
            .map(|entry| entry.view.id.clone())
    }

    /// Select an annotation thread by identifier and anchor a drag.
    ///
    /// The identifier only locates the entry; selection and the drag use the
    /// thread root's object.
    pub fn begin_comment_drag(&mut self, page: usize, id: &str, x: f32, y: f32) -> bool {
        let Some(object) = self
            .comments
            .entries
            .iter()
            .find(|entry| entry.page == page && entry.view.id == id)
            .map(|entry| entry.object)
        else {
            return false;
        };
        self.begin_comment_drag_object(page, object, x, y)
    }

    /// Select an annotation thread by object and anchor a drag.
    ///
    /// Returns `false` when the object is not a draggable, visible annotation on
    /// the page, so a canvas press on empty space is distinguishable.
    pub fn begin_comment_drag_object(
        &mut self,
        page: usize,
        object: ObjectId,
        x: f32,
        y: f32,
    ) -> bool {
        self.begin_comment_drag_object_at_screen(page, object, x, y, None)
    }

    /// Select an annotation thread by object and anchor a screen-aware drag.
    ///
    /// `screen` is the press position in screen points; a release within
    /// [`COMMENT_CLICK_TOLERANCE`] of it selects without moving, however far the
    /// pointer travelled in PDF space at the current zoom.
    pub(crate) fn begin_comment_drag_object_at_screen(
        &mut self,
        page: usize,
        object: ObjectId,
        x: f32,
        y: f32,
        screen: Option<egui::Pos2>,
    ) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let root = self.thread_root_object(page, object);
        let Some(entry) = self.entry_by_object(page, root) else {
            return false;
        };
        if !is_draggable_entry(entry) || !is_visible_entry(entry) {
            return false;
        }
        self.comments.selected = Some((page, root));
        self.comments.popup_open = false;
        self.comments.popup_rect = None;
        self.comments.drag = Some(CommentDrag {
            page,
            object: root,
            origin_x: x,
            origin_y: y,
            current_x: x,
            current_y: y,
            origin_screen: screen,
            current_screen: screen,
        });
        true
    }

    /// Advance the in-flight drag to a PDF point.
    ///
    /// Compatibility helper for harnesses that drive a drag without a screen
    /// position; the canvas uses [`Self::update_comment_drag_at_screen`].
    #[allow(dead_code)]
    pub(crate) fn update_comment_drag(&mut self, x: f32, y: f32) {
        self.update_comment_drag_at_screen(x, y, None);
    }

    /// Advance the in-flight drag to a PDF point and a screen position.
    pub(crate) fn update_comment_drag_at_screen(
        &mut self,
        x: f32,
        y: f32,
        screen: Option<egui::Pos2>,
    ) {
        if let Some(drag) = self.comments.drag.as_mut() {
            if x.is_finite() && y.is_finite() {
                drag.current_x = x;
                drag.current_y = y;
            }
            if let Some(screen) = screen {
                drag.current_screen = Some(screen);
            }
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

    /// The PDF-space delta the in-flight drag draws as its preview.
    ///
    /// The overlay paints this delta, so it is the same value
    /// [`Self::finish_comment_drag_at_screen`] commits: clamped to the page's
    /// visible CropBox. A press that is still inside the 6-point click
    /// tolerance has not started a drag, so it previews nothing and the marker
    /// stays at its stored rectangle. Returns `None` when no drag on `page` is
    /// moving `object`, or when the gesture is still a click.
    pub(crate) fn comment_drag_preview_delta(
        &self,
        page: usize,
        object: ObjectId,
    ) -> Option<(f32, f32)> {
        let drag = self.comments.drag.as_ref()?;
        if drag.page != page || drag.object != object {
            return None;
        }
        let screen_delta = drag
            .origin_screen
            .zip(drag.current_screen)
            .map(|(origin, current)| (current - origin).length());
        if screen_delta.is_some_and(|delta| delta < COMMENT_CLICK_TOLERANCE) {
            // A wiggle under the tolerance still ends as a click, so the
            // preview must not move; the release commits nothing either.
            return None;
        }
        let (dx, dy) = (
            drag.current_x - drag.origin_x,
            drag.current_y - drag.origin_y,
        );
        if screen_delta.is_none() && dx.abs() < 0.5 && dy.abs() < 0.5 {
            return None;
        }
        let entry = self.entry_by_object(page, object)?;
        Some(self.clamped_comment_delta(page, entry.view.rect, dx, dy))
    }

    /// Clamp a PDF-space drag delta to the page's visible CropBox.
    ///
    /// The canvas lays out PDFium's CropBox, so a comment must not slide into
    /// the cropped-away margin. A page whose crop cannot be read falls back to
    /// the measured page extents so a drag still has a bounded range.
    fn clamped_comment_delta(&self, page: usize, rect: Rect, dx: f32, dy: f32) -> (f32, f32) {
        let (fallback_w, fallback_h) = self
            .page_sizes
            .get(page)
            .map_or((612.0, 792.0), |size| (size.width_pt, size.height_pt));
        let visible = self
            .page_crop_rect(page)
            .unwrap_or_else(|| Rect::saturating(0.0, 0.0, fallback_w, fallback_h));
        clamp_comment_delta(rect, visible, dx, dy)
    }

    /// Finish a drag at a PDF point, committing one undoable session edit.
    ///
    /// This is the screen-less compatibility entry point; a drag started with
    /// `Self::begin_comment_drag_object_at_screen` still compares the stored
    /// screen positions.
    pub fn finish_comment_drag(&mut self, x: f32, y: f32) -> bool {
        self.finish_comment_drag_at_screen(x, y, None)
    }

    /// Finish a drag with the release position in screen points.
    ///
    /// A press that moved less than [`COMMENT_CLICK_TOLERANCE`] in screen space
    /// only selects the thread. Otherwise the PDF delta is clamped to the page
    /// and committed through the object-addressed library move, so a thread
    /// root carries every reply with it.
    pub(crate) fn finish_comment_drag_at_screen(
        &mut self,
        x: f32,
        y: f32,
        screen: Option<egui::Pos2>,
    ) -> bool {
        let Some(mut drag) = self.comments.drag.take() else {
            return false;
        };
        if let Some(screen) = screen {
            drag.current_screen = Some(screen);
        }
        let (x, y) = if x.is_finite() && y.is_finite() {
            (x, y)
        } else {
            (drag.current_x, drag.current_y)
        };
        let screen_delta = drag
            .origin_screen
            .zip(drag.current_screen)
            .map(|(origin, current)| (current - origin).length());
        if screen_delta.is_some_and(|delta| delta < COMMENT_CLICK_TOLERANCE) {
            self.comments.selected = Some((drag.page, drag.object));
            return false;
        }
        let dx = x - drag.origin_x;
        let dy = y - drag.origin_y;
        if screen_delta.is_none() && dx.abs() < 0.5 && dy.abs() < 0.5 {
            self.comments.selected = Some((drag.page, drag.object));
            return false;
        }
        let Some(entry) = self.entry_by_object(drag.page, drag.object) else {
            return false;
        };
        if Self::entry_is_locked(entry) {
            self.comments.selected = Some((drag.page, drag.object));
            self.comments.error = Some("This comment is locked and cannot be moved.".to_owned());
            self.status = "Locked comments cannot be moved".to_owned();
            return false;
        }
        let rect = entry.view.rect;
        let (dx, dy) = self.clamped_comment_delta(drag.page, rect, dx, dy);
        match self.move_annotation_object(drag.page, drag.object, dx, dy) {
            Ok(()) => {
                self.comments.selected = Some((drag.page, drag.object));
                self.comments.error = None;
                self.status = "Comment moved".to_owned();
                true
            }
            Err(error) => {
                self.comments.selected = Some((drag.page, drag.object));
                self.comments.error = Some(error);
                self.status = "Comment could not be moved".to_owned();
                false
            }
        }
    }

    /// Clear the canvas comment selection and the thread popup.
    pub(crate) fn clear_comment_selection(&mut self) {
        self.comments.drag = None;
        self.comments.selected = None;
        self.comments.popup_open = false;
        self.comments.popup_rect = None;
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

    /// Drop every piece of comment UI that belongs to the document that was
    /// showing before the active document changed.
    ///
    /// A comment window, a drag, a reply or edit draft, a note draft and the
    /// armed note tool all name a page and an object of one document. Object
    /// numbers repeat across files, so re-reading the new document's
    /// annotations would otherwise re-resolve them onto a different annotation
    /// (BUG-039). The listed entries themselves are rebuilt by
    /// [`Self::refresh_annotations`], so this never touches them.
    pub(crate) fn clear_comment_for_document_change(&mut self) {
        self.comments.selected = None;
        self.comments.popup_open = false;
        self.comments.popup_rect = None;
        self.comments.drag = None;
        self.comments.press_held = false;
        self.comments.editing = false;
        self.comments.edit_text.clear();
        self.comments.reply_text.clear();
        self.comments.note_draft = None;
        self.comments.note_draft_focus = false;
        self.comments.note_draft_focus_frames = 0;
        self.comments.note_tool = false;
    }

    /// Delete the canvas-selected comment thread through its object.
    ///
    /// Mutates when the selection belongs to a page the canvas currently shows:
    /// the tab's `current_page` or any page that reached the visible canvas in
    /// the last frame ([`CommentsUiState::visible_pages`]). Continuous view lays
    /// out two or more pages at once, so a note the user can see must be
    /// deletable even when another page owns the active-page indicator.
    ///
    /// A selection on a page that is truly off-screen is refused and **kept**:
    /// the thread is still valid and becomes deletable again as soon as the user
    /// scrolls back, so Delete no longer silently drops a selection just because
    /// the current page differs. The keyboard path is additionally gated on the
    /// canvas owning the pointer (T-0430/BUG-018), so Delete over a card, the
    /// Help window or a toolbar never reaches this method.
    ///
    /// Returns `false` when nothing is selected or the selection is off-screen. A
    /// locked or read-only thread stays in the document, keeps its selection and
    /// reports a status; no revision is appended.
    pub(crate) fn delete_selected_comment(&mut self) -> bool {
        let Some((page, object)) = self.comments.selected else {
            return false;
        };
        let active_page = self.state.active_tab().map(|tab| tab.current_page());
        let page_is_visible =
            active_page == Some(page) || self.comments.visible_pages.contains(&page);
        if !page_is_visible {
            self.status = "Delete removes only a comment on a visible page".to_owned();
            return false;
        }
        if self.comment_target_locked(page, object) {
            self.comments.error = Some("This comment is locked and cannot be deleted.".to_owned());
            self.status = "Locked comments cannot be deleted".to_owned();
            return true;
        }
        let root = self.thread_root_object(page, object);
        match self.delete_comment_object(page, root) {
            Ok(()) => {
                self.comments.error = None;
                self.comments.popup_open = false;
                self.comments.popup_rect = None;
                self.comments.selected = None;
                self.status = "Comment deleted".to_owned();
            }
            Err(error) => {
                self.status = "Comment could not be deleted".to_owned();
                self.comments.error = Some(error);
            }
        }
        true
    }

    /// Remove one annotation object thread as one undoable session edit.
    fn delete_comment_object(&mut self, page: usize, object: ObjectId) -> Result<(), String> {
        let (tab, mut candidate) = self.annotation_target()?;
        delete_annotation_object(&mut candidate, page, object)
            .map_err(|error| error.to_string())?;
        self.commit_annotation(tab, candidate, ())
    }

    /// Move one annotation object thread as one undoable session edit.
    ///
    /// The library translates the root, every `/IRT` reply and each `/Popup` by
    /// the same delta, so one drag is one revision and the thread stays whole.
    /// Locked and read-only annotations return the typed library error and
    /// append no revision.
    pub(crate) fn move_annotation_object(
        &mut self,
        page: usize,
        object: ObjectId,
        dx: f32,
        dy: f32,
    ) -> Result<(), String> {
        let (tab, mut candidate) = self.annotation_target()?;
        move_annotation_object(&mut candidate, page, object, dx, dy)
            .map_err(|error| error.to_string())?;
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

    /// Allocate the next unused `pdfxi-<prefix>-N` name on `page`.
    ///
    /// The counter is only a hint: a reopened document may already contain the
    /// names a fresh counter would produce, and the library refuses a duplicate
    /// `/NM` on the page. Every existing annotation name on the page is skipped,
    /// so adding a note or a reply after a save/reopen always gets a free name
    /// (T-0454). The search is bounded by the page's annotation count.
    fn next_annotation_id(&mut self, page: usize, prefix: &str) -> String {
        let mut index = self.comments.next_id.max(1);
        loop {
            let candidate = format!("pdfxi-{prefix}-{index}");
            let in_use = self
                .comments
                .entries
                .iter()
                .any(|entry| entry.page == page && entry.view.id == candidate);
            if !in_use {
                self.comments.next_id = index;
                return candidate;
            }
            index = index.wrapping_add(1).max(1);
        }
    }

    pub(crate) fn add_note(
        &mut self,
        page: usize,
        x: f32,
        y: f32,
        contents: &str,
    ) -> Result<(), String> {
        let author = self.settings.display_name.clone();
        let note_id = self.next_annotation_id(page, "note");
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
                let Some(rect) = self.page_local_rect_to_pdf(
                    page_index,
                    CanvasRect::new(span.x, span.y, span.width, span.height),
                ) else {
                    continue;
                };
                quads.push(rect);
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
            ui.label(TypeRole::Title.rich_in(ui, "Comments"));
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
                if super::widgets::shell_small_button(ui, kind.label()).clicked() {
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
                        .font(TypeRole::MonoData.font_id_in(ui))
                        .color(palette.text_muted),
                );
            }
            let selected = self
                .comments
                .selected
                .is_some_and(|(page, object)| page == entry.page && object == entry.object);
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
                            id: annotation_handle(entry.page, entry.object),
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
                    .font(TypeRole::MonoData.font_id_sized_in(ui, 10.0))
                    .color(palette.text_muted),
                );
            });
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let locked = self.comment_target_locked(entry.page, entry.object);
                let mut resolved = is_resolved(&entry.view);
                let checkbox =
                    ui.add_enabled(!locked, egui::Checkbox::new(&mut resolved, "Resolved"));
                let checkbox = if locked {
                    checkbox.on_disabled_hover_text(crate::ui::shell::widgets::tooltip_text(
                        ui,
                        LOCKED_COMMENT_HINT,
                    ))
                } else {
                    checkbox
                };
                if checkbox.changed() {
                    self.dispatch(
                        AppCommand::SetAnnotationResolved {
                            page: entry.page,
                            id: annotation_handle(entry.page, entry.object),
                            resolved,
                        },
                        Some(ui.ctx()),
                    );
                }
                if super::widgets::shell_small_button(ui, "Delete").clicked() {
                    self.dispatch(
                        AppCommand::DeleteAnnotation {
                            page: entry.page,
                            id: annotation_handle(entry.page, entry.object),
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
        let palette = Palette::for_mode(self.theme);
        let mut save = false;
        let mut cancel = false;
        let mut help = false;
        let page = super::widgets::page_card_area(ctx);
        let body_height = super::widgets::card_body_height(page, 90.0);
        egui::Window::new("Add comment")
            .collapsible(false)
            .resizable(true)
            .default_width(300.0_f32.min(super::widgets::card_window_width(page)))
            .max_width(super::widgets::card_window_width(page))
            .max_height(page.height())
            .order(egui::Order::Middle)
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(super::widgets::page_area(ctx).center())
            .constrain_to(page)
            .show(ctx, |ui| {
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                super::widgets::card_scroll("note-draft-body", body_height).show(ui, |ui| {
                    ui.label(format!("Page {}", draft.page + 1));
                    let text_box = ui.add(
                        crate::ui::shell::widgets::text_area(&mut draft.text)
                            .hint_text("Write a comment")
                            .desired_rows(4)
                            .desired_width((ui.available_width() - 8.0).max(80.0)),
                    );
                    // BUG-045 (reopened by T-0467): the card opens on the *press*
                    // frame, and a focus request made there is lost again when the
                    // matching release lands on the canvas as a click. The request
                    // therefore stays pending while the pointer is down, is retried
                    // on the frames after the release, and stops the moment the box
                    // really holds focus. It is also bounded, so it can never steal
                    // the keyboard later from a field the user picked.
                    text_box.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Comment text")
                    });
                    if self.comments.note_draft_focus {
                        let pointer_down = ui.ctx().input(|input| input.pointer.any_down());
                        if text_box.has_focus() {
                            self.comments.note_draft_focus = false;
                        } else if !pointer_down && self.comments.note_draft_focus_frames > 0 {
                            self.comments.note_draft_focus_frames -= 1;
                            text_box.request_focus();
                            if self.comments.note_draft_focus_frames == 0 {
                                self.comments.note_draft_focus = false;
                            }
                        }
                    }
                    if let Some(error) = &self.comments.error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if super::widgets::shell_button(
                        ui,
                        palette,
                        "Save",
                        crate::design::ButtonKind::Main,
                    )
                    .clicked()
                    {
                        save = true;
                    }
                    if super::widgets::shell_button(
                        ui,
                        palette,
                        "Cancel",
                        crate::design::ButtonKind::Normal,
                    )
                    .clicked()
                    {
                        cancel = true;
                    }
                    if super::widgets::shell_button(
                        ui,
                        palette,
                        "Comment help",
                        crate::design::ButtonKind::Normal,
                    )
                    .clicked()
                    {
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
        &mut self,
        ui: &egui::Ui,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
    ) {
        #[cfg(test)]
        self.comments.drawn_labels.clear();
        let palette = Palette::for_mode(self.theme);
        // BUG-018/BUG-032: the ghost marker and its crosshair belong to the
        // visible canvas, so a position an overlay window owns (Help, a card)
        // or a shell bar/panel outside the visible canvas (BUG-032) gets
        // neither. The annotation labels and the drag outline below are
        // document content and paint either way.
        let hover = ui
            .input(|input| input.pointer.hover_pos())
            .filter(|pos| canvas_owns_canvas_pointer(ui, Some(*pos)));

        // Ghost insertion marker: the same 24-point square the library writes,
        // kept fully inside the page so the preview shows the real landing spot.
        // The library anchors the icon at its lower-left corner, so the marker
        // rises from the pointer instead of hanging below it.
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
                let marker_local = note_icon_local(size.width_pt, size.height_pt, x_pt, y_down_pt);
                if let Some(marker) =
                    self.page_local_screen_rect(layout, origin, pad_x, page, marker_local)
                {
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

        let view_clip = ui.clip_rect();
        // One display frame per page per frame: the overlay maps every stored
        // annotation on a page through the same CropBox and intrinsic rotation.
        let mut frames: std::collections::HashMap<usize, Option<PageDisplayFrame>> =
            std::collections::HashMap::new();
        // Text-bearing rectangles per page, built once and reused by every note
        // label on that page, so a dense page does not remap its spans per note.
        let mut text_rects: std::collections::HashMap<usize, Vec<egui::Rect>> =
            std::collections::HashMap::new();
        // Label chips already painted this frame. Later labels steer around
        // them, in entry order, so a cluster of notes staggers its chips
        // instead of stacking them (BUG-056).
        let mut placed_labels: Vec<egui::Rect> = Vec::new();
        for entry in &self.comments.entries {
            // A reply is not an independent handle: only the thread root draws a
            // marker or label, and hidden/NoView annotations draw nothing. A
            // page that is no longer laid out, or is scrolled out of view, is
            // culled before it can claim a marker, label or tooltip.
            if !is_draggable_entry(entry)
                || !is_visible_entry(entry)
                || is_reply_entry(entry)
                || !self.comment_entry_in_view(layout, entry, origin, pad_x, view_clip)
            {
                continue;
            }
            // BUG-034/T-0445: the preview and the release share one clamped
            // delta, so a drag past the page edge shows exactly where it lands.
            let (offset_x, offset_y) = self
                .comment_drag_preview_delta(entry.page, entry.object)
                .unwrap_or((0.0, 0.0));
            let rect = entry.view.rect;
            let frame = *frames
                .entry(entry.page)
                .or_insert_with(|| self.page_display_frame(entry.page));
            // T-0454: move the PDF rectangle first and map the result through
            // the page's display frame. Adding the delta to an already
            // page-local rectangle is only right for `/Rotate 0`: on a quarter
            // turn the PDF axes are swapped, so the outline used to move across
            // the page while the commit moved along it.
            let Some(local) =
                frame.and_then(|frame| comment_drag_preview_local(frame, rect, offset_x, offset_y))
            else {
                continue;
            };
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
                .is_some_and(|(page, object)| page == entry.page && object == entry.object);
            let dragging = offset_x != 0.0 || offset_y != 0.0;
            if dragging {
                // The page raster still shows the icon where it was; this
                // translucent marker shows where the release will put it.
                painter.rect_filled(
                    icon,
                    radii::corner(radii::R1),
                    egui::Color32::from_rgba_unmultiplied(255, 209, 26, 90),
                );
            }
            if selected || dragging {
                painter.rect_stroke(
                    icon.expand(1.0),
                    radii::corner(radii::R1),
                    egui::Stroke::new(2.0_f32, palette.accent),
                    egui::StrokeKind::Outside,
                );
            }
            if !is_note_entry(entry) {
                continue;
            }
            if self.signature_note_hides_comment_label(entry) {
                // The certificate-signature block owns this corner: its own
                // label would cover the block (BUG-046).
                continue;
            }
            let replies = self.reply_count(entry.page, entry.object);
            let label = thread_label(&entry.view.contents, replies);
            let galley =
                painter.layout_no_wrap(label, TypeRole::Label.font_id_in(ui), palette.text);
            let label_size = galley.size();
            let page_rect = self.page_screen_rect(layout, origin, pad_x, entry.page);
            let extent = egui::vec2(label_size.x + 10.0, label_size.y + 6.0);
            let spans = text_rects
                .entry(entry.page)
                .or_insert_with(|| self.page_text_screen_rects(layout, origin, pad_x, entry.page));
            let label_rect = place_comment_label(icon, extent, page_rect, spans, &placed_labels);
            placed_labels.push(label_rect);
            #[cfg(test)]
            self.comments
                .drawn_labels
                .push((entry.page, entry.object, label_rect));
            if !label_rect.intersects(view_clip) {
                continue;
            }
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
                    .with(("comment-label", entry.page, entry.object.number)),
                egui::Sense::hover(),
            );
            super::widgets::shell_tooltip(response, ui, comment_tooltip(&entry.view.contents));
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

    /// Screen rectangles of the extracted text spans on `page`.
    ///
    /// The spans are already in memory (`self.text_pages`) for text selection,
    /// so using them to steer a comment label off body text costs one mapping
    /// pass per page per frame and only runs for pages that draw a note label.
    fn page_text_screen_rects(
        &self,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
        page: usize,
    ) -> Vec<egui::Rect> {
        let Some(text_page) = self
            .text_pages
            .iter()
            .find(|text_page| text_page.page_number() == page)
        else {
            return Vec::new();
        };
        text_page
            .spans()
            .iter()
            .filter(|span| span.width > 0.0 && span.height > 0.0)
            .filter_map(|span| {
                self.page_local_screen_rect(
                    layout,
                    origin,
                    pad_x,
                    page,
                    CanvasRect::new(span.x, span.y, span.width, span.height),
                )
            })
            .collect()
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
        // BUG-071 round 6: a comment thread is its own `egui::Window`, so the
        // disabled canvas Ui does not reach its controls. Hide the window while
        // a question owns the frame, but keep `popup_open` so it comes back
        // when the question is answered; otherwise AccessKit could Delete the
        // annotation behind the question.
        if self.modal_open().is_some() {
            return;
        }
        let ctx = ui.ctx().clone();
        let palette = Palette::for_mode(self.theme);
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.dispatch(AppCommand::CloseAnnotationPopup, Some(&ctx));
            return;
        }
        let Some((page, view)) = self
            .selected_annotation()
            .map(|(page, view)| (page, view.clone()))
        else {
            // Nothing to draw: a stale popup must not keep owning the pointer
            // (BUG-052).
            self.close_annotation_popup();
            return;
        };
        let Some(local) = self.page_pdf_rect_to_local(page, view.rect) else {
            self.close_annotation_popup();
            return;
        };
        let Some(mapped) = layout.page_rect_to_canvas(page, local) else {
            self.close_annotation_popup();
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
            .filter(|entry| entry.view.parent_object == Some(view.object))
            .map(|entry| entry.view.clone())
            .collect();
        let mut open = true;
        let area = super::widgets::page_card_area(&ctx);
        let response = egui::Window::new(format!("Comment - {}", view.author))
            .fixed_pos(position)
            .constrain_to(area)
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
                    .font(TypeRole::MonoData.font_id_sized_in(ui, 10.0))
                    .weak(),
                );
                ui.separator();
                let locked = self.comment_target_locked(page, view.object);
                for reply in &replies {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&reply.author).strong());
                        ui.label(egui::RichText::new(&reply.contents));
                    });
                }
                let reply_field = ui.add_enabled(
                    !locked,
                    crate::ui::shell::widgets::text_box(&mut self.comments.reply_text)
                        .hint_text("Reply")
                        .desired_width(ui.available_width()),
                );
                if locked {
                    let _ = reply_field.on_disabled_hover_text(
                        crate::ui::shell::widgets::tooltip_text(ui, LOCKED_COMMENT_HINT),
                    );
                }
                ui.horizontal(|ui| {
                    let reply_button = ui.add_enabled(!locked, egui::Button::new("Reply"));
                    let reply_button = if locked {
                        reply_button.on_disabled_hover_text(
                            crate::ui::shell::widgets::tooltip_text(ui, LOCKED_COMMENT_HINT),
                        )
                    } else {
                        reply_button
                    };
                    if reply_button.clicked() {
                        self.dispatch(
                            AppCommand::ReplyToAnnotation {
                                page,
                                id: annotation_handle(page, view.object),
                                contents: self.comments.reply_text.clone(),
                            },
                            Some(ui.ctx()),
                        );
                    }
                    let resolved = is_resolved(&view);
                    let resolve_button = ui.add_enabled(
                        !locked,
                        egui::Button::new(if resolved { "Reopen" } else { "Resolve" }),
                    );
                    let resolve_button = if locked {
                        resolve_button.on_disabled_hover_text(
                            crate::ui::shell::widgets::tooltip_text(ui, LOCKED_COMMENT_HINT),
                        )
                    } else {
                        resolve_button
                    };
                    if resolve_button.clicked() {
                        self.dispatch(
                            AppCommand::SetAnnotationResolved {
                                page,
                                id: annotation_handle(page, view.object),
                                resolved: !resolved,
                            },
                            Some(ui.ctx()),
                        );
                    }
                    let edit_button = ui
                        .add_enabled_ui(!locked, |ui| {
                            super::widgets::shell_compact_button(
                                ui,
                                palette,
                                "Edit",
                                crate::design::ButtonKind::Normal,
                            )
                        })
                        .inner;
                    let edit_button = if locked {
                        edit_button.on_disabled_hover_text(crate::ui::shell::widgets::tooltip_text(
                            ui,
                            LOCKED_COMMENT_HINT,
                        ))
                    } else {
                        edit_button
                    };
                    if edit_button.clicked() {
                        self.comments.editing = true;
                        self.comments.edit_text = view.contents.clone();
                    }
                    if super::widgets::shell_compact_button(
                        ui,
                        palette,
                        "Delete",
                        crate::design::ButtonKind::Normal,
                    )
                    .clicked()
                    {
                        self.dispatch(
                            AppCommand::DeleteAnnotation {
                                page,
                                id: annotation_handle(page, view.object),
                            },
                            Some(ui.ctx()),
                        );
                    }
                    if super::widgets::shell_compact_button(
                        ui,
                        palette,
                        "Comment help",
                        crate::design::ButtonKind::Normal,
                    )
                    .clicked()
                    {
                        self.open_help_topic(HelpTopic::Comments);
                    }
                });
                if self.comments.editing {
                    ui.add(
                        crate::ui::shell::widgets::text_area(&mut self.comments.edit_text)
                            .desired_rows(3)
                            .desired_width(ui.available_width()),
                    );
                    if super::widgets::shell_compact_button(
                        ui,
                        palette,
                        "Save edit",
                        crate::design::ButtonKind::Main,
                    )
                    .clicked()
                    {
                        self.dispatch(
                            AppCommand::UpdateAnnotation {
                                page,
                                id: annotation_handle(page, view.object),
                                contents: self.comments.edit_text.clone(),
                            },
                            Some(ui.ctx()),
                        );
                    }
                }
            });
        self.comments.popup_rect = response.map(|response| response.response.rect);
        if !open {
            self.dispatch(AppCommand::CloseAnnotationPopup, Some(&ctx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_icon_is_anchored_at_its_lower_left_corner() {
        // A click at (72, 100) on a 612x792 page: the icon rises 24 points
        // above the pointer, with its bottom edge on the pointer.
        let icon = note_icon_local(612.0, 792.0, 72.0, 100.0);
        assert!((icon.x - 72.0).abs() < 0.001);
        assert!((icon.y - 76.0).abs() < 0.001);
        assert!((icon.bottom() - 100.0).abs() < 0.001);
        assert!((icon.width - NOTE_ICON_SIZE).abs() < 0.001);
        // The icon is slid inward at the page edges.
        let corner = note_icon_local(612.0, 792.0, 612.0, 792.0);
        assert!((corner.x - 588.0).abs() < 0.001);
        assert!((corner.bottom() - 792.0).abs() < 0.001);
    }

    /// T-0432/BUG-024: the note ghost and the saved annotation must be the same
    /// rectangle. The library anchors the icon at its lower-left corner and the
    /// page can have an offset MediaBox; both are applied once.
    #[test]
    fn note_ghost_and_saved_note_rect_match_on_a_offset_media_box() {
        use crate::ui::shell::session::test_support;
        for (x_down, y_down) in [(100.0_f32, 200.0_f32), (612.0, 792.0)] {
            let (mut app, _id) = test_support::app_with_media(
                test_support::OFFSET_MEDIA,
                crate::Zoom::custom(1.0),
                crate::Rotation::Deg0,
            );
            let size = app.page_sizes.first().copied().expect("one measured page");
            let ghost = note_icon_local(size.width_pt, size.height_pt, x_down, y_down);

            app.begin_note_draft_at_pointer(0, x_down, y_down);
            assert!(app.note_draft_open(), "the pointer opens a draft");
            app.set_note_draft_text("Ghost check".to_owned());
            app.dispatch(AppCommand::SaveNoteDraft, None);
            assert_eq!(app.annotation_count(), 1, "{:?}", app.comments_error());

            let rect = app.annotations()[0].view.rect;
            let saved_local = app
                .page_pdf_rect_to_local(0, rect)
                .expect("the saved note maps back");
            let near = |a: f32, b: f32| (a - b).abs() < 0.02;
            assert!(
                near(saved_local.x, ghost.x)
                    && near(saved_local.y, ghost.y)
                    && near(saved_local.width, ghost.width)
                    && near(saved_local.height, ghost.height),
                "ghost {ghost:?} != saved {saved_local:?} for ({x_down}, {y_down})"
            );
            // The icon's bottom-left sits on the pointer, so its PDF rect starts
            // at media.left + x and ends at media.top - y (not top - (y - 24)).
            assert!(near(rect.x0(), 20.0 + ghost.x));
            assert!(near(rect.y0(), 822.0 - ghost.bottom()));
            assert!(rect.x0() >= 20.0 && rect.x1() <= 632.0);
            assert!(rect.y0() >= 30.0 && rect.y1() <= 822.0);

            // Delete hit testing maps the same pointer into PDF space.
            let pointer = app
                .page_local_to_pdf(0, ghost.x + 12.0, ghost.y + 12.0)
                .expect("the icon centre maps");
            assert_eq!(
                app.comment_hit_test_object(0, pointer.x, pointer.y),
                Some(app.annotations()[0].object),
                "the note must be hit under its ghost"
            );
        }
    }

    /// T-0445/BUG-034: on a cropped page with an intrinsic `/Rotate 90`, the
    /// note ghost and the saved annotation are the same local rectangle.
    #[test]
    fn note_ghost_and_saved_note_rect_match_on_a_cropped_rotated_page() {
        use crate::ui::shell::session::test_support;
        let media = [0, 0, 612, 792];
        let crop = [50, 60, 562, 732];
        let (mut app, _id) = test_support::app_with_boxes(
            media,
            Some(crop),
            90,
            crate::Zoom::custom(1.0),
            crate::Rotation::Deg0,
        );
        let size = app.page_sizes.first().copied().expect("one measured page");
        let (x_down, y_down) = (10.0_f32, 300.0_f32);
        let ghost = note_icon_local(size.width_pt, size.height_pt, x_down, y_down);

        app.begin_note_draft_at_pointer(0, x_down, y_down);
        assert!(app.note_draft_open(), "the pointer opens a draft");
        app.set_note_draft_text("Crop and rotate".to_owned());
        app.dispatch(AppCommand::SaveNoteDraft, None);
        assert_eq!(app.annotation_count(), 1, "{:?}", app.comments_error());

        let view = app.annotations()[0].view.clone();
        let saved_local = app
            .page_pdf_rect_to_local(0, view.rect)
            .expect("the saved note maps back");
        let near = |a: f32, b: f32| (a - b).abs() < 0.02;
        assert!(
            near(saved_local.x, ghost.x)
                && near(saved_local.y, ghost.y)
                && near(saved_local.width, ghost.width)
                && near(saved_local.height, ghost.height),
            "ghost {ghost:?} != saved {saved_local:?}"
        );
        assert!(
            view.rect.x0() >= 50.0
                && view.rect.x1() <= 562.0
                && view.rect.y0() >= 60.0
                && view.rect.y1() <= 732.0,
            "the note must stay inside the CropBox: {:?}",
            view.rect
        );

        let pointer = app
            .page_local_to_pdf(0, ghost.x + 12.0, ghost.y + 12.0)
            .expect("the icon centre maps");
        assert_eq!(
            app.comment_hit_test_object(0, pointer.x, pointer.y),
            Some(view.object),
            "the note must be hit under its ghost"
        );
    }

    /// BUG-024: a comment drag clamps against the real media box, so an offset
    /// origin does not let the note slide outside the page.
    #[test]
    fn comment_drag_clamps_at_the_offset_media_edges() {
        use crate::ui::shell::session::test_support;
        let (mut app, _id) = test_support::app_with_media(
            test_support::OFFSET_MEDIA,
            crate::Zoom::custom(1.0),
            crate::Rotation::Deg0,
        );
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 30.0,
                y: 40.0,
                contents: "Edge".to_owned(),
            },
            None,
        );
        let entry = app.annotations()[0].clone();
        assert_eq!((entry.view.rect.x0(), entry.view.rect.y0()), (30.0, 40.0));

        // Only 10 points of margin to the left edge at x=20.
        assert!(app.begin_comment_drag_object(0, entry.object, 40.0, 50.0));
        app.update_comment_drag(-10.0, 50.0);
        assert!(app.finish_comment_drag(-10.0, 50.0));
        let moved = app.annotations()[0].view.rect;
        assert!(
            (moved.x0() - 20.0).abs() < 0.02,
            "x must stop at media.left, got {}",
            moved.x0()
        );

        // And 10 points down to the bottom edge at y=30.
        assert!(app.begin_comment_drag_object(0, entry.object, 40.0, 50.0));
        app.update_comment_drag(40.0, 0.0);
        assert!(app.finish_comment_drag(40.0, 0.0));
        let moved = app.annotations()[0].view.rect;
        assert!(
            (moved.y0() - 30.0).abs() < 0.02,
            "y must stop at media.bottom, got {}",
            moved.y0()
        );
    }

    /// T-0445/BUG-034: the drag preview delta is the committed delta, clamped
    /// to the visible CropBox, so a drag past the edge cannot show one position
    /// and commit another.
    #[test]
    fn comment_drag_preview_delta_matches_the_committed_crop_clamped_delta() {
        use crate::ui::shell::session::test_support;
        let (mut app, _id) = test_support::app_with_boxes(
            [0, 0, 612, 792],
            Some([50, 60, 562, 732]),
            0,
            crate::Zoom::custom(1.0),
            crate::Rotation::Deg0,
        );
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 500.0,
                y: 700.0,
                contents: "Edge".to_owned(),
            },
            None,
        );
        let entry = app.annotations()[0].clone();
        assert_eq!(
            (entry.view.rect.x1(), entry.view.rect.y1()),
            (524.0, 724.0),
            "the note is 24 points square at the CropBox corner"
        );
        assert!(app.begin_comment_drag_object(0, entry.object, 500.0, 700.0));

        // Drag far past the crop's right and top edges. Only 38 x 8 points of
        // margin exist inside the crop, so the preview must stop there.
        app.update_comment_drag(5000.0, 5000.0);
        let preview = app
            .comment_drag_preview_delta(0, entry.object)
            .expect("the drag is in flight");
        assert!(
            (preview.0 - 38.0).abs() < 0.02 && (preview.1 - 8.0).abs() < 0.02,
            "the preview must clamp to the CropBox edge: {preview:?}"
        );

        // Any other pointer beyond the edge shows the same clamped position.
        app.update_comment_drag(2000.0, 3000.0);
        let wiggle = app
            .comment_drag_preview_delta(0, entry.object)
            .expect("the drag is in flight");
        assert!(
            (wiggle.0 - preview.0).abs() < 0.02 && (wiggle.1 - preview.1).abs() < 0.02,
            "a wiggle outside the page must not move the preview: {wiggle:?}"
        );

        assert!(app.finish_comment_drag(2000.0, 3000.0));
        let moved = app.annotations()[0].view.rect;
        let committed = (
            moved.x0() - entry.view.rect.x0(),
            moved.y0() - entry.view.rect.y0(),
        );
        assert!(
            (committed.0 - wiggle.0).abs() < 0.02 && (committed.1 - wiggle.1).abs() < 0.02,
            "committed {committed:?} must equal the preview {wiggle:?}"
        );
        assert!((moved.x1() - 562.0).abs() < 0.02, "{moved:?}");
        assert!((moved.y1() - 732.0).abs() < 0.02, "{moved:?}");
    }

    /// T-0454 item 2: the drag preview moves the PDF rectangle first and maps
    /// the moved rectangle through the page's own `/Rotate`. Adding the delta to
    /// a page-local rectangle was only correct for `/Rotate 0`, so on a quarter
    /// turn the outline moved across the page while the commit moved along it.
    /// A rightward screen drag must move the preview right for 90, 180 and 270.
    #[test]
    fn comment_drag_preview_follows_the_intrinsic_rotation() {
        use crate::ui::shell::session::test_support;
        let viewport = crate::CanvasSize::new(900.0, 700.0);
        for degrees in [90_i32, 180, 270] {
            let (mut app, _id) = test_support::app_with_boxes(
                [0, 0, 612, 792],
                None,
                degrees,
                crate::Zoom::custom(1.0),
                crate::Rotation::Deg0,
            );
            app.dispatch(
                AppCommand::AddNote {
                    page: 0,
                    x: 300.0,
                    y: 400.0,
                    contents: format!("Rotate {degrees}"),
                },
                None,
            );
            assert_eq!(
                app.annotation_count(),
                1,
                "{degrees}: {:?}",
                app.comments_error()
            );
            let entry = app.annotations()[0].clone();
            let frame = app.page_display_frame(0).expect("the page frame");
            let local = frame
                .pdf_rect_to_local(entry.view.rect)
                .expect("the note maps to the displayed page");
            let layout = crate::ui::layout_for_state(&app.state, viewport, &app.page_sizes)
                .expect("the page lays out");
            let origin = egui::pos2(18.0, 18.0);
            let pad_x = crate::ui::canvas_pad_x(&layout, viewport);
            let icon = app
                .page_local_screen_rect(&layout, origin, pad_x, 0, local)
                .expect("the icon maps on screen");

            // A rightward drag on screen is +40 in the displayed frame. Convert
            // the two endpoints back to PDF so the test drives the same
            // PDF-space update the pointer path produces.
            let (cx, cy) = (local.x + local.width * 0.5, local.y + local.height * 0.5);
            let start = app
                .page_local_to_pdf(0, cx, cy)
                .expect("the icon centre maps to PDF");
            let end = app
                .page_local_to_pdf(0, cx + 40.0, cy)
                .expect("the dragged point maps to PDF");
            let preview_local = comment_drag_preview_local(
                frame,
                entry.view.rect,
                end.x - start.x,
                end.y - start.y,
            )
            .expect("the preview maps back");
            assert!(
                (preview_local.x - (local.x + 40.0)).abs() < 0.02,
                "{degrees}: a rightward drag must move the preview right in the displayed \
                 frame: {} vs {}",
                preview_local.x,
                local.x + 40.0
            );
            let preview = app
                .page_local_screen_rect(&layout, origin, pad_x, 0, preview_local)
                .expect("the preview maps on screen");
            assert!(
                preview.center().x > icon.center().x + 1.0,
                "{degrees}: the preview {:?} must be right of the icon {:?}",
                preview,
                icon
            );
        }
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
    fn drag_delta_is_clamped_inside_the_media_box() {
        let media = Rect::saturating(0.0, 0.0, 612.0, 792.0);
        let marker = Rect::new(10.0, 10.0, 110.0, 110.0).expect("rect");
        assert_eq!(
            clamp_comment_delta(marker, media, -50.0, -50.0),
            (-10.0, -10.0)
        );
        assert_eq!(
            clamp_comment_delta(marker, media, 1000.0, 1000.0),
            (502.0, 682.0)
        );
        // An annotation larger than the page cannot stay inside; its delta is
        // zero instead of an inverted clamp range.
        let oversized = Rect::new(-10.0, -10.0, 700.0, 900.0).expect("rect");
        assert_eq!(
            clamp_comment_delta(oversized, media, 20.0, 20.0),
            (0.0, 0.0)
        );

        // BUG-024: an offset MediaBox clamps against its real edges, not 0..w.
        let offset = Rect::saturating(20.0, 30.0, 632.0, 822.0);
        let marker = Rect::new(30.0, 40.0, 54.0, 64.0).expect("rect");
        assert_eq!(
            clamp_comment_delta(marker, offset, -50.0, -50.0),
            (-10.0, -10.0),
            "only 10 points of margin exist on the offset origin"
        );
        assert_eq!(
            clamp_comment_delta(marker, offset, 1000.0, 1000.0),
            (578.0, 758.0)
        );
    }

    #[test]
    fn a_thread_label_appends_the_reply_count_only_when_replies_exist() {
        assert_eq!(thread_label("Root", 0), "Root");
        assert_eq!(thread_label("Root", 1), "Root (+1 reply)");
        assert_eq!(thread_label("Root", 3), "Root (+3 replies)");
        assert_eq!(thread_label("", 2), "(no text) (+2 replies)");
    }

    #[test]
    fn tooltip_preview_is_capped_at_512_characters_with_an_ellipsis() {
        let short = "A production comment with punctuation: 100% checked.";
        assert_eq!(comment_tooltip(short), short, "short text is unchanged");

        let exact: String = "a".repeat(COMMENT_TOOLTIP_MAX_CHARS);
        assert_eq!(
            comment_tooltip(&exact),
            exact,
            "exactly 512 characters needs no ellipsis"
        );

        let long: String = "é".repeat(COMMENT_TOOLTIP_MAX_CHARS + 37);
        let preview = comment_tooltip(&long);
        assert_eq!(
            preview.chars().count(),
            COMMENT_TOOLTIP_MAX_CHARS + 1,
            "512 characters plus one ellipsis"
        );
        assert!(preview.ends_with('…'));
        assert!(
            preview
                .chars()
                .take(COMMENT_TOOLTIP_MAX_CHARS)
                .all(|c| c == 'é')
        );
    }

    #[test]
    fn a_thread_label_prefers_the_space_above_the_icon() {
        let page = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(612.0, 792.0));
        let icon = egui::Rect::from_min_size(egui::pos2(300.0, 300.0), egui::vec2(24.0, 24.0));
        let label = egui::vec2(140.0, 20.0);

        let placed = place_comment_label(icon, label, page, &[], &[]);
        assert!(
            placed.bottom() <= icon.top(),
            "the label sits above the icon"
        );
        assert!(
            (icon.top() - placed.bottom() - 2.0).abs() < 0.01,
            "the chip keeps a 2-point gap above the icon: {placed:?} vs {icon:?}"
        );
        assert!(!placed.intersects(icon));
        assert!((placed.center().x - icon.center().x).abs() < 0.01);
        assert!(page.contains_rect(placed));
    }

    /// T-0448 item 9: the chip steers off a text-bearing side when another side
    /// is free, so a label over a paragraph moves above instead of painting on
    /// the body text.
    #[test]
    fn a_thread_label_prefers_a_side_without_text() {
        let page = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(612.0, 792.0));
        let icon = egui::Rect::from_min_size(egui::pos2(300.0, 300.0), egui::vec2(24.0, 24.0));
        let label = egui::vec2(140.0, 20.0);
        // A paragraph line exactly where the unsteered label would sit.
        let text = egui::Rect::from_min_size(egui::pos2(242.0, 278.0), label);
        let placed = place_comment_label(icon, label, page, &[text], &[]);
        assert!(
            !placed.intersects(text),
            "the label must not cover the body text: {placed:?} vs {text:?}"
        );
        assert!(
            placed.top() >= icon.bottom() || placed.left() >= icon.right(),
            "the label falls below or beside the icon: {placed:?} vs {icon:?}"
        );
        assert!(page.contains_rect(placed));
    }

    /// BUG-056: a label steers around a chip that is already drawn when a free
    /// side exists, and keeps its old choice when it does not.
    #[test]
    fn a_thread_label_avoids_a_label_already_on_the_page() {
        let page = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(612.0, 792.0));
        let label = egui::vec2(140.0, 20.0);
        let first_icon =
            egui::Rect::from_min_size(egui::pos2(300.0, 300.0), egui::vec2(24.0, 24.0));
        let second_icon =
            egui::Rect::from_min_size(egui::pos2(340.0, 300.0), egui::vec2(24.0, 24.0));

        let first = place_comment_label(first_icon, label, page, &[], &[]);
        let naive = place_comment_label(second_icon, label, page, &[], &[]);
        assert!(
            naive.intersects(first),
            "precondition: the default chips collide: {naive:?} vs {first:?}"
        );

        let second = place_comment_label(second_icon, label, page, &[], &[first]);
        assert!(
            !second.intersects(first),
            "the second chip must steer around the first: {second:?} vs {first:?}"
        );
        assert!(!second.intersects(second_icon));
        assert!(page.contains_rect(second));
    }

    #[test]
    fn a_thread_label_moves_below_or_clamps_at_a_page_edge() {
        let page = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 120.0));
        let label = egui::vec2(140.0, 20.0);
        // Flush against the top edge: there is no room above.
        let top_icon = egui::Rect::from_min_size(egui::pos2(40.0, 0.0), egui::vec2(24.0, 24.0));
        let below = place_comment_label(top_icon, label, page, &[], &[]);
        assert!(below.top() >= top_icon.bottom(), "the label moves below");
        assert!(!below.intersects(top_icon));
        assert!(page.contains_rect(below));

        // Flush against the right edge: above still wins and stays clamped.
        let right_icon = egui::Rect::from_min_size(egui::pos2(176.0, 60.0), egui::vec2(24.0, 24.0));
        let clamped = place_comment_label(right_icon, label, page, &[], &[]);
        assert!(page.contains_rect(clamped), "{clamped:?} escaped {page:?}");
        assert!(
            !clamped.intersects(right_icon),
            "the label must not cover the icon: {clamped:?} vs {right_icon:?}"
        );

        // A page too short for either the above or the below candidate: the
        // label falls to the right, still inside the page and off the icon.
        let short_page = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 40.0));
        let short_label = egui::vec2(60.0, 8.0);
        let short_icon = egui::Rect::from_min_size(egui::pos2(100.0, 8.0), egui::vec2(24.0, 24.0));
        let right = place_comment_label(short_icon, short_label, short_page, &[], &[]);
        assert!(
            right.left() >= short_icon.right(),
            "the label must fall to the right of the icon: {right:?} vs {short_icon:?}"
        );
        assert!(
            !right.intersects(short_icon),
            "{right:?} covers {short_icon:?}"
        );
        assert!(
            short_page.contains_rect(right),
            "{right:?} escaped {short_page:?}"
        );
    }

    /// T-0454 item 8: a left-edge note used to reject the above/below
    /// candidates because they spilled off the left edge, then fall back to a
    /// clamped chip over the body text. The label now slides horizontally inside
    /// the page first, so the free side below the icon is chosen instead.
    #[test]
    fn a_left_edge_note_label_slides_inside_the_page_before_covering_text() {
        let page = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(150.0, 260.0));
        let icon = egui::Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(24.0, 24.0));
        let label = egui::vec2(130.0, 20.0);
        // Body text exactly where the old clamped fallback landed.
        let text = [egui::Rect::from_min_size(
            egui::pos2(0.0, 78.0),
            egui::vec2(150.0, 20.0),
        )];

        let placed = place_comment_label(icon, label, page, &text, &[]);
        assert!(
            page.contains_rect(placed),
            "the label {placed:?} must stay inside the page {page:?}"
        );
        assert!(
            !placed.intersects(icon),
            "the label {placed:?} must not cover the icon {icon:?}"
        );
        assert!(
            placed.top() >= icon.bottom(),
            "the slid-below candidate must win: {placed:?} vs {icon:?}"
        );
        for span in &text {
            assert!(
                !placed.intersects(*span),
                "the label {placed:?} must not cover the body text {span:?}"
            );
        }
    }

    /// T-0430/T-0434/T-0448: Delete refuses a selection that is truly
    /// off-screen and keeps it, so scrolling back re-enables the delete.
    #[test]
    fn delete_refuses_a_selection_on_a_page_that_is_not_visible_and_keeps_it() {
        use crate::ui::shell::session::test_support;
        let (mut app, _id) = test_support::app_with_media(
            test_support::OFFSET_MEDIA,
            crate::Zoom::custom(1.0),
            crate::Rotation::Deg0,
        );
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 30.0,
                y: 40.0,
                contents: "Keep me".to_owned(),
            },
            None,
        );
        let entry = app.annotations()[0].clone();
        assert!(app.begin_comment_drag_object(0, entry.object, 42.0, 52.0));
        assert!(!app.finish_comment_drag(42.0, 52.0), "a click selects");
        assert!(app.selected_annotation().is_some());

        {
            let tab = app.state.active_tab_mut().expect("an active tab");
            tab.set_page_count(2);
            tab.set_current_page(1);
        }
        assert!(
            !app.delete_selected_comment(),
            "Delete must not remove a comment on a page the canvas does not show"
        );
        assert_eq!(app.annotation_count(), 1);
        assert!(
            app.comments.selected.is_some(),
            "an off-screen selection is kept so scrolling back re-enables Delete"
        );
        assert!(app.status().contains("visible page"));
    }

    /// T-0434: object numbers repeat across files, so a tab switch cannot keep
    /// a selection that now names a different annotation.
    #[test]
    fn a_tab_switch_clears_a_stale_comment_selection() {
        use crate::ui::shell::session::test_support;
        let (mut app, _id) = test_support::app_with_media(
            test_support::OFFSET_MEDIA,
            crate::Zoom::custom(1.0),
            crate::Rotation::Deg0,
        );
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 30.0,
                y: 40.0,
                contents: "Old tab".to_owned(),
            },
            None,
        );
        let entry = app.annotations()[0].clone();
        assert!(app.begin_comment_drag_object(0, entry.object, 42.0, 52.0));
        assert!(!app.finish_comment_drag(42.0, 52.0));
        assert!(app.selected_annotation().is_some());

        let path =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/minimal.pdf");
        assert!(matches!(
            app.open_document(&path),
            crate::OpenOutcome::Opened { .. }
        ));
        assert!(
            app.comments.selected.is_none(),
            "a selection never follows a tab switch"
        );
        assert!(app.selected_annotation().is_none());
    }

    /// Copy the annotation fixture to a unique temp file and return the path.
    ///
    /// The copy keeps the source object numbers, so two copies model two files
    /// whose comment objects collide: the exact BUG-039 repro.
    fn annotation_fixture_copy(tag: &str, name: &str) -> std::path::PathBuf {
        let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/authoring/authoring-annotations.pdf");
        let dir = std::env::temp_dir().join(format!("pdfxi-t0462-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(name);
        std::fs::copy(&source, &path).expect("copy the annotation fixture");
        path
    }

    /// The first sticky note in the active document.
    fn first_note_entry(app: &PdfxiApp) -> AnnotationEntry {
        app.annotations()
            .iter()
            .find(|entry| is_note_entry(entry))
            .cloned()
            .expect("the fixture carries a sticky note")
    }

    /// BUG-039: a comment window left open followed you into the next file you
    /// opened. Opening a document must drop every piece of comment UI that
    /// belongs to the document that was showing: the thread popup, the
    /// selection, reply and edit text, an in-flight drag, the note draft and
    /// the armed note tool.
    #[test]
    fn opening_a_document_clears_the_comment_popup_reply_edit_and_drag() {
        let first = annotation_fixture_copy("open-popup", "first.pdf");
        let second = annotation_fixture_copy("open-popup", "second.pdf");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&first),
            crate::OpenOutcome::Opened { .. }
        ));
        let entry = first_note_entry(&app);
        let handle = annotation_handle(entry.page, entry.object);
        assert!(app.begin_comment_drag_object(entry.page, entry.object, 110.0, 110.0));
        app.open_annotation_popup(entry.page, &handle);
        app.comments.reply_text = "half-typed reply".to_owned();
        app.comments.editing = true;
        app.comments.edit_text = "half-typed edit".to_owned();
        assert!(app.comments.popup_open, "the popup opens for the fixture");
        assert!(app.comment_drag_active(), "the drag is in flight");

        assert!(matches!(
            app.open_document(&second),
            crate::OpenOutcome::Opened { .. }
        ));

        assert!(
            !app.comments.popup_open,
            "the thread window must close with its document"
        );
        assert!(app.selected_annotation().is_none());
        assert!(
            !app.comment_drag_active(),
            "an in-flight drag must not follow the file"
        );
        assert!(
            app.comments.reply_text.is_empty(),
            "no reply text carries over"
        );
        assert!(
            !app.comments.editing,
            "the edit box closes with its document"
        );
        assert!(
            app.comments.edit_text.is_empty(),
            "no edit text carries over"
        );
        let _ = std::fs::remove_dir_all(first.parent().unwrap_or(std::path::Path::new(".")));
    }

    /// BUG-039: a note draft has a page but no document, and the armed note tool
    /// belongs to the file the user was pointing at. Opening another document
    /// must drop both.
    #[test]
    fn opening_a_document_clears_the_note_draft_and_armed_tool() {
        let first = annotation_fixture_copy("open-draft", "first.pdf");
        let second = annotation_fixture_copy("open-draft", "second.pdf");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&first),
            crate::OpenOutcome::Opened { .. }
        ));
        app.begin_note_draft_at(0, 60.0, 60.0);
        app.set_note_draft_text("draft for the first file".to_owned());
        assert!(app.note_draft_open());

        assert!(matches!(
            app.open_document(&second),
            crate::OpenOutcome::Opened { .. }
        ));
        assert!(!app.note_draft_open(), "a draft has a page but no document");
        assert_eq!(app.note_draft_text(), None);

        app.start_note_tool();
        assert!(app.note_tool_active());
        let third = annotation_fixture_copy("open-draft", "third.pdf");
        assert!(matches!(
            app.open_document(&third),
            crate::OpenOutcome::Opened { .. }
        ));
        assert!(
            !app.note_tool_active(),
            "the armed note tool belongs to the file it was armed on"
        );
        let _ = std::fs::remove_dir_all(first.parent().unwrap_or(std::path::Path::new(".")));
    }

    /// BUG-039: closing a background tab must not clear the active tab's open
    /// comment window; closing the active tab must.
    #[test]
    fn closing_a_background_tab_keeps_the_active_tabs_comment_popup() {
        let first = annotation_fixture_copy("close-background", "first.pdf");
        let second = annotation_fixture_copy("close-background", "second.pdf");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&first),
            crate::OpenOutcome::Opened { .. }
        ));
        assert!(matches!(
            app.open_document(&second),
            crate::OpenOutcome::Opened { .. }
        ));
        let active = app.state.active_tab_id().expect("the second tab is active");
        let background = app
            .tab_strip_snapshot()
            .iter()
            .map(|entry| entry.0)
            .find(|id| *id != active)
            .expect("two tabs are open");
        let entry = first_note_entry(&app);
        app.open_annotation_popup(entry.page, &annotation_handle(entry.page, entry.object));
        app.comments.reply_text = "half-typed reply".to_owned();
        app.comments.editing = true;
        app.comments.edit_text = "half-typed edit".to_owned();
        assert!(app.comments.popup_open);

        assert!(app.close_tab_by_id(background), "the background tab closes");
        assert!(
            app.comments.popup_open,
            "a background close must not touch the active tab's popup"
        );
        assert!(app.selected_annotation().is_some());
        assert_eq!(
            app.comments.reply_text, "half-typed reply",
            "a background close must not drop the active tab's reply text"
        );

        assert!(app.close_tab_by_id(active), "the active tab closes");
        assert!(
            !app.comments.popup_open,
            "closing the active tab closes the popup with it"
        );
        assert!(app.selected_annotation().is_none());
        assert!(
            app.comments.reply_text.is_empty(),
            "no reply text survives the document that owned it"
        );
        assert!(!app.comments.editing);
        assert!(app.comments.edit_text.is_empty());
        let _ = std::fs::remove_dir_all(first.parent().unwrap_or(std::path::Path::new(".")));
    }

    /// BUG-040: `/Link` and `/Widget` annotations are page furniture, not
    /// review comments. They must not appear as Comments-panel rows or in the
    /// badge count, while the real note and highlight stay.
    #[test]
    fn link_and_widget_annotations_are_not_comment_rows() {
        let path = annotation_fixture_copy("widget-rows", "annotations.pdf");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&path),
            crate::OpenOutcome::Opened { .. }
        ));
        let subtypes: Vec<String> = app
            .annotations()
            .iter()
            .map(|entry| entry.view.subtype.as_pdf_name().to_owned())
            .collect();
        assert!(
            subtypes.iter().all(|name| {
                !name.eq_ignore_ascii_case("Widget") && !name.eq_ignore_ascii_case("Link")
            }),
            "no /Widget or /Link row may be listed: {subtypes:?}"
        );
        assert_eq!(
            app.annotation_count(),
            2,
            "the fixture holds one note and one highlight: {subtypes:?}"
        );
        assert_eq!(app.comments_badge(), Some(2));
        let _ = std::fs::remove_dir_all(path.parent().unwrap_or(std::path::Path::new(".")));
    }
}

#[cfg(all(test, feature = "pdfium"))]
mod integration_tests {
    use super::*;
    use crate::selection::TextAnchor;
    use crate::ui::{canvas_pad_x, layout_for_state};
    use crate::{CanvasSize, OpenOutcome, ViewMode, Zoom};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use pdfxi_core::{Dictionary, Document, Object};
    use std::path::{Path, PathBuf};

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
    }

    /// A per-call temporary folder that removes itself on drop.
    ///
    /// BUG-126: the old helper leaked one `pdfxi-t0242-*` folder per test run
    /// (528 after twenty parallel runs) because it only removed the folder when
    /// the next call reused it. The guard removes exactly its own tree, so a
    /// normal or panicking test leaves nothing behind.
    struct TempDir {
        path: PathBuf,
    }

    impl std::ops::Deref for TempDir {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.path
        }
    }

    impl AsRef<Path> for TempDir {
        fn as_ref(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn temp_dir(tag: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("pdfxi-t0242-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        TempDir { path: dir }
    }

    /// A private directory for a capture-producing test, removed on drop.
    ///
    /// The old fixed `target/lanes/app/t0242-capture` folder was written and
    /// reopened by parallel test processes (BUG-116). The annotated document is
    /// an operator capture, never an assertion, so it is copied to
    /// `PDFXI_COMMENTS_CAPTURE_DIR` only when a capture run asks for a folder.
    struct CaptureDir {
        path: PathBuf,
    }

    impl CaptureDir {
        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for CaptureDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn capture_dir(tag: &str) -> CaptureDir {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("target/tmp/comments-capture");
        std::fs::create_dir_all(&root).expect("create the comments capture root");
        for _ in 0..64 {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let marker = 0u8;
            let address = std::ptr::addr_of!(marker) as usize as u64;
            let dir = root.join(format!(
                "{}-{tag}-{nanos:x}-{unique:x}-{:x}",
                std::process::id(),
                address.rotate_left(17) ^ u64::from(std::process::id())
            ));
            if dir.exists() {
                continue;
            }
            match std::fs::create_dir(&dir) {
                Ok(()) => return CaptureDir { path: dir },
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create the comments capture directory: {error}"),
            }
        }
        panic!("could not create a fresh comments capture directory");
    }

    /// Copy a capture artifact into a requested folder, reporting any failure.
    ///
    /// BUG-126: the old `copy_capture` ignored both `create_dir_all` and
    /// `copy` errors, so a capture run could silently produce no artifact. The
    /// helper returns the I/O error; `copy_capture` turns it into a visible
    /// panic naming the folder.
    fn copy_capture_into(source: &Path, name: &str, dir: Option<&Path>) -> std::io::Result<()> {
        let Some(dir) = dir else {
            return Ok(());
        };
        std::fs::create_dir_all(dir)?;
        std::fs::copy(source, dir.join(name))?;
        Ok(())
    }

    /// Copy a capture artifact only when a capture run asks for a folder.
    fn copy_capture(source: &Path, name: &str) {
        let dir = std::env::var_os("PDFXI_COMMENTS_CAPTURE_DIR")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        copy_capture_to(source, name, dir.as_deref());
    }

    /// Copy a capture artifact into a requested folder or fail loudly.
    fn copy_capture_to(source: &Path, name: &str, dir: Option<&Path>) {
        if let Err(error) = copy_capture_into(source, name, dir) {
            let target = dir.map_or_else(|| "<unset>".to_owned(), |dir| dir.display().to_string());
            panic!("copy the comments capture {name} into {target}: {error}");
        }
    }

    /// BUG-116: two calls never share a directory, a stale artifact in the old
    /// fixed lane folder cannot be adopted, and the private directory is
    /// removed when its guard drops.
    #[test]
    fn capture_directories_are_private_per_call_and_removed_on_drop() {
        struct RemoveOnDrop(PathBuf);

        impl Drop for RemoveOnDrop {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }

        let legacy = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("target/lanes/app/t0242-capture");
        std::fs::create_dir_all(&legacy).expect("create the legacy capture folder");
        // BUG-126: `PDFXI_COMMENTS_CAPTURE_DIR` may point a real capture at this
        // legacy folder, where it writes `commented.pdf`. Write the stale
        // simulation under a PID/nanos-scoped name so the two cannot collide.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let stale_name = format!("commented-stale-{}-{nanos:x}.pdf", std::process::id());
        assert_ne!(
            stale_name, "commented.pdf",
            "a stale simulation must not occupy the real capture file name"
        );
        let stale = legacy.join(&stale_name);
        std::fs::write(&stale, b"stale capture").expect("write the stale capture");
        let _legacy_cleanup = RemoveOnDrop(stale);

        let first = capture_dir("unique");
        let first_path = first.path().to_path_buf();
        let second = capture_dir("unique");
        assert_ne!(
            first_path,
            second.path(),
            "two calls must never share one directory"
        );
        assert!(
            !first.path().join("commented.pdf").exists(),
            "a fresh directory must not see the legacy fixed capture"
        );
        assert!(
            !first.path().join(&stale_name).exists(),
            "a fresh directory must not see the stale simulation"
        );
        drop(first);
        assert!(
            !first_path.exists(),
            "the private capture directory must be removed on drop"
        );
    }

    /// BUG-126: an unset capture folder writes nothing, a set one receives the
    /// artifact, and an unwritable folder is a visible failure instead of the
    /// old silent no-op.
    #[test]
    fn capture_copy_reports_a_failed_destination() {
        let source_dir = capture_dir("copy-source");
        let source = source_dir.path().join("commented.pdf");
        std::fs::write(&source, b"capture bytes").expect("write the capture source");

        // Unset: no destination, no error.
        copy_capture_into(&source, "commented.pdf", None)
            .expect("an unset capture folder is a no-op");

        // Set: the artifact lands in the requested folder.
        let target = capture_dir("copy-target");
        copy_capture_to(&source, "commented.pdf", Some(target.path()));
        assert_eq!(
            std::fs::read(target.path().join("commented.pdf")).expect("the copied artifact"),
            b"capture bytes",
            "the set capture folder receives the artifact"
        );

        // Unwritable: a file where the folder should be. The old helper
        // swallowed this; the guard must panic visibly.
        let blocker = source_dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"file where a folder is needed").expect("blocker file");
        let error = copy_capture_into(&source, "commented.pdf", Some(&blocker))
            .expect_err("an unwritable capture folder must report an error");
        assert!(
            !error.to_string().is_empty(),
            "the copy error must carry the OS message"
        );
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            copy_capture_to(&source, "commented.pdf", Some(&blocker));
        }))
        .expect_err("an unwritable capture folder must panic instead of silently skipping");
        let message = panic.downcast_ref::<String>().map_or("", String::as_str);
        assert!(
            message.contains("copy the comments capture"),
            "the failure must name the capture copy: {message}"
        );
    }

    /// BUG-126: twenty create/drop cycles leave no `pdfxi-t0242-*` folders.
    #[test]
    fn temp_directories_are_removed_on_drop_and_do_not_accumulate() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let run = format!("{}-{nanos:x}", std::process::id());
        let prefix = format!("pdfxi-t0242-{}-drop-{run}-", std::process::id());
        let parent = std::env::temp_dir();
        for index in 0..20 {
            let dir = temp_dir(&format!("drop-{run}-{index}"));
            let path = dir.to_path_buf();
            assert!(
                path.is_dir(),
                "the temp directory exists while its guard is alive"
            );
            drop(dir);
            assert!(
                !path.exists(),
                "the temp directory is removed when its guard drops"
            );
        }
        let leftover: Vec<_> = std::fs::read_dir(&parent)
            .expect("read the temp parent")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
            .collect();
        assert!(
            leftover.is_empty(),
            "twenty create/drop cycles must not accumulate pdfxi-t0242-* dirs: {leftover:?}"
        );
    }

    fn open_excel() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&fixture()),
            crate::OpenOutcome::Opened { .. }
        ));
        app
    }

    /// T-0448 item 7: Continuous view lays out more than one page at a time, so
    /// Delete must act on a note on any visible page, not only `current_page`.
    #[test]
    fn delete_removes_a_note_on_a_visible_page_that_is_not_current() {
        let mut app = open_excel();
        assert!(
            app.page_sizes.len() >= 2,
            "the fixture must have two pages: {}",
            app.page_sizes.len()
        );
        app.dispatch(
            AppCommand::AddNote {
                page: 1,
                x: 100.0,
                y: 500.0,
                contents: "Second page note".to_owned(),
            },
            None,
        );
        let entry = app.annotations()[0].clone();
        assert_eq!(entry.page, 1);
        assert!(app.begin_comment_drag_object(1, entry.object, 110.0, 510.0));
        assert!(!app.finish_comment_drag(110.0, 510.0), "a click selects");
        assert!(app.selected_annotation().is_some());
        {
            let tab = app.state.active_tab_mut().expect("an active tab");
            tab.set_current_page(0);
        }

        let origin = egui::pos2(10.0, 20.0);
        let pad_x = 0.0;
        let layout = CanvasLayout::standard(
            ViewMode::Continuous,
            Zoom::custom(0.4),
            CanvasSize::new(800.0, 3000.0),
            &app.page_sizes,
        );
        let visible = app
            .page_screen_rect(&layout, origin, pad_x, 0)
            .union(app.page_screen_rect(&layout, origin, pad_x, 1));
        app.record_visible_comment_pages(&layout, origin, pad_x, visible);
        assert!(app.comments.visible_pages.contains(&0));
        assert!(app.comments.visible_pages.contains(&1));
        assert_eq!(
            app.state.active_tab().map(|tab| tab.current_page()),
            Some(0)
        );

        assert!(
            app.delete_selected_comment(),
            "a note on a visible, non-current page must delete"
        );
        assert_eq!(app.annotation_count(), 0);
        assert!(app.selected_annotation().is_none());
        assert!(app.status().contains("deleted"));
    }

    /// T-0448 item 7: a note on a page that is truly off-screen is refused and
    /// its selection is kept, so scrolling the page back makes it deletable.
    #[test]
    fn delete_refuses_an_off_screen_page_and_keeps_its_selection() {
        let mut app = open_excel();
        assert!(app.page_sizes.len() >= 2, "the fixture must have two pages");
        app.dispatch(
            AppCommand::AddNote {
                page: 1,
                x: 100.0,
                y: 500.0,
                contents: "Off screen note".to_owned(),
            },
            None,
        );
        let entry = app.annotations()[0].clone();
        assert_eq!(entry.page, 1);
        assert!(app.begin_comment_drag_object(1, entry.object, 110.0, 510.0));
        assert!(!app.finish_comment_drag(110.0, 510.0), "a click selects");
        {
            let tab = app.state.active_tab_mut().expect("an active tab");
            tab.set_current_page(0);
        }

        let origin = egui::pos2(10.0, 20.0);
        let pad_x = 0.0;
        let layout = CanvasLayout::standard(
            ViewMode::Continuous,
            Zoom::custom(0.4),
            CanvasSize::new(800.0, 3000.0),
            &app.page_sizes,
        );
        let page0 = app.page_screen_rect(&layout, origin, pad_x, 0);
        let page1 = app.page_screen_rect(&layout, origin, pad_x, 1);
        app.record_visible_comment_pages(&layout, origin, pad_x, page0);
        assert!(app.comments.visible_pages.contains(&0));
        assert!(!app.comments.visible_pages.contains(&1));

        assert!(!app.delete_selected_comment());
        assert_eq!(app.annotation_count(), 1);
        assert!(
            app.comments.selected.is_some(),
            "the off-screen selection is kept"
        );
        assert!(app.status().contains("visible page"));

        // Scrolling the page into view makes the same selection deletable.
        app.record_visible_comment_pages(&layout, origin, pad_x, page0.union(page1));
        assert!(app.comments.visible_pages.contains(&1));
        assert!(app.delete_selected_comment());
        assert_eq!(app.annotation_count(), 0);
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

    /// BUG-071 round 6: the comment thread is its own `egui::Window`, so the
    /// canvas block does not disable its Ui. While a question owns the frame
    /// the thread must not be drawn, or a screen reader could Delete the
    /// annotation behind the question. The popup state is kept, not cleared.
    #[test]
    fn a_question_hides_the_comment_popup_so_delete_cannot_run_behind_it() {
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
        let before = app.annotation_count();
        let tab = app.state.active_tab_id().expect("an active tab");
        app.save_conflict = Some(crate::ui::shell::session::SaveConflict {
            id: tab,
            path: PathBuf::from("first.pdf"),
        });
        assert!(
            app.modal_open().is_some(),
            "the save conflict question opens"
        );

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(8);
        assert!(
            harness.state().comments.popup_open,
            "the popup state must survive the question"
        );
        assert!(
            harness
                .query_all_by_label("Delete")
                .all(|node| node.accesskit_node().is_disabled()),
            "the comment Delete button is enabled in the accessibility tree behind a question"
        );
        assert!(
            harness.query_all_by_label("Comment help").next().is_none(),
            "the comment thread is drawn behind a question"
        );

        harness.key_press(egui::Key::Delete);
        harness.run_steps(3);
        assert_eq!(
            harness.state().annotation_count(),
            before,
            "an annotation was deleted behind the question"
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

    /// T-0454 item 3: the panel lists a reply as its own row, but Delete and
    /// Resolved used to resolve the row to the thread root, so deleting a reply
    /// removed the whole thread and resolving it changed the parent. Each reply
    /// action now addresses that reply object only.
    #[test]
    fn deleting_or_resolving_a_reply_acts_only_on_that_reply() {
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
        let root = app.annotations()[0].clone();
        for contents in ["First reply", "Second reply"] {
            app.dispatch(
                AppCommand::ReplyToAnnotation {
                    page: 0,
                    id: root.view.id.clone(),
                    contents: contents.to_owned(),
                },
                None,
            );
        }
        assert_eq!(app.annotation_count(), 3);
        let replies: Vec<_> = app
            .annotations()
            .iter()
            .filter(|entry| entry.view.parent_object == Some(root.object))
            .cloned()
            .collect();
        assert_eq!(replies.len(), 2, "two replies on the root");

        // Resolve the second reply: only its /State changes.
        app.dispatch(
            AppCommand::SetAnnotationResolved {
                page: 0,
                id: annotation_handle(0, replies[1].object),
                resolved: true,
            },
            None,
        );
        assert!(app.comments_error().is_none(), "{:?}", app.comments_error());
        let root_after = app
            .annotations()
            .iter()
            .find(|entry| entry.object == root.object)
            .expect("the root survives");
        assert_eq!(
            root_after.view.state, root.view.state,
            "resolving a reply must not change the parent's state"
        );
        let reply_after = app
            .annotations()
            .iter()
            .find(|entry| entry.object == replies[1].object)
            .expect("the resolved reply survives");
        assert_eq!(reply_after.view.state.as_deref(), Some("Accepted"));
        assert_eq!(
            app.annotations()
                .iter()
                .find(|entry| entry.object == replies[0].object)
                .expect("the other reply survives")
                .view
                .state,
            None,
            "the other reply keeps its own state"
        );

        // Delete the first reply: the root and the second reply stay.
        app.dispatch(
            AppCommand::DeleteAnnotation {
                page: 0,
                id: annotation_handle(0, replies[0].object),
            },
            None,
        );
        assert!(app.comments_error().is_none(), "{:?}", app.comments_error());
        assert_eq!(app.annotation_count(), 2);
        assert!(
            app.annotations()
                .iter()
                .any(|entry| entry.object == root.object),
            "deleting a reply must not remove the root"
        );
        assert!(
            app.annotations()
                .iter()
                .any(|entry| entry.object == replies[1].object),
            "deleting a reply must not remove the other reply"
        );
        assert!(
            !app.annotations()
                .iter()
                .any(|entry| entry.object == replies[0].object),
            "the deleted reply is gone"
        );
    }

    /// T-0454 item 5: a reopened document already contains the names a fresh
    /// counter would allocate, so adding a note or a reply failed with a
    /// duplicate `/NM`. Each new name now skips every name already on the page.
    #[test]
    fn note_and_reply_names_stay_unique_after_two_reopens() {
        let dir = temp_dir("unique-names");
        let first = dir.join("first.pdf");
        let second = dir.join("second.pdf");
        let third = dir.join("third.pdf");

        let mut app = open_excel();
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 72.0,
                y: 600.0,
                contents: "First session".to_owned(),
            },
            None,
        );
        assert!(app.comments_error().is_none(), "{:?}", app.comments_error());
        let root = app.annotations()[0].clone();
        app.save_active_as(&first).expect("save the first session");

        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&first),
            crate::OpenOutcome::Opened { .. }
        ));
        app.dispatch(
            AppCommand::ReplyToAnnotation {
                page: 0,
                id: root.view.id.clone(),
                contents: "Reply from the second session".to_owned(),
            },
            None,
        );
        assert!(app.comments_error().is_none(), "{:?}", app.comments_error());
        app.save_active_as(&second)
            .expect("save the second session");

        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&second),
            crate::OpenOutcome::Opened { .. }
        ));
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 140.0,
                y: 600.0,
                contents: "Second note".to_owned(),
            },
            None,
        );
        assert!(
            app.comments_error().is_none(),
            "a note after a reopen must not reuse an existing name: {:?}",
            app.comments_error()
        );
        app.dispatch(
            AppCommand::ReplyToAnnotation {
                page: 0,
                id: root.view.id.clone(),
                contents: "Second reply".to_owned(),
            },
            None,
        );
        assert!(
            app.comments_error().is_none(),
            "a reply after a reopen must not reuse an existing name: {:?}",
            app.comments_error()
        );

        assert_eq!(app.annotation_count(), 4);
        let mut names: Vec<&str> = app
            .annotations()
            .iter()
            .map(|entry| entry.view.id.as_str())
            .collect();
        assert!(
            names
                .iter()
                .all(|name| name.starts_with("pdfxi-note-") || name.starts_with("pdfxi-reply-")),
            "{names:?}"
        );
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 4, "every annotation name must be unique");

        let reply = app
            .annotations()
            .iter()
            .find(|entry| entry.view.contents == "Second reply")
            .expect("the new reply is listed");
        assert!(
            reply.view.id.starts_with("pdfxi-reply-"),
            "{:?}",
            reply.view.id
        );
        app.save_active_as(&third)
            .expect("the document with the new names saves");
        let _ = std::fs::remove_dir_all(&dir);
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
    /// commands the UI uses; no demo flag or canned launch content exists. The
    /// private copy is removed on drop; a capture run sets
    /// `PDFXI_COMMENTS_CAPTURE_DIR` to keep the final bytes.
    #[test]
    fn writes_annotated_document_for_captures() {
        let capture = capture_dir("annotated");
        let output = capture.path().join("commented.pdf");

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
        copy_capture(&output, "commented.pdf");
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

    /// Parse a staged document again, the way a session reload does.
    fn reparse(document: &Document) -> Document {
        let bytes = document.save_incremental().expect("stage the changes");
        Document::from_bytes(bytes).expect("reparse the staged document")
    }

    /// Replace one annotation dictionary through a mutation callback.
    fn edit_annotation(
        document: &mut Document,
        object: ObjectId,
        update: impl FnOnce(&mut Dictionary),
    ) {
        let mut dictionary = document
            .object(object)
            .expect("annotation object")
            .as_dictionary()
            .expect("annotation dictionary")
            .clone();
        update(&mut dictionary);
        document
            .set_object(object, Object::Dictionary(dictionary))
            .expect("stage the annotation dictionary");
    }

    /// Build a real document with notes at `(x, y)` and materialise the objects.
    fn annotated_document(specs: &[(f32, f32, &str)]) -> Document {
        let bytes = std::fs::read(fixture()).expect("read the fixture");
        let mut document = Document::from_bytes(bytes).expect("parse the fixture");
        for (index, (x, y, contents)) in specs.iter().enumerate() {
            add_text_note(
                &mut document,
                0,
                Point::new(*x, *y),
                contents,
                "Reviewer",
                &format!("note-{index}"),
            )
            .expect("add the note");
        }
        reparse(&document)
    }

    /// A written temp PDF that keeps its directory guard alive while it exists.
    ///
    /// BUG-126: `write_pdf` used to return only the path; once `temp_dir` got a
    /// Drop guard the folder vanished before the caller opened the file.
    struct WrittenPdf {
        _dir: TempDir,
        path: PathBuf,
    }

    impl std::ops::Deref for WrittenPdf {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.path
        }
    }

    /// Write a document to a per-test temporary file.
    fn write_pdf(tag: &str, document: &Document) -> WrittenPdf {
        let dir = temp_dir(tag);
        let path = dir.join("annotations.pdf");
        std::fs::write(&path, document.save_incremental().expect("save")).expect("write the PDF");
        WrittenPdf { _dir: dir, path }
    }

    /// Open a PDF through the normal viewer path.
    fn open_pdf(path: &Path) -> PdfxiApp {
        let mut app = PdfxiApp::new();
        assert!(
            matches!(app.open_document(path), OpenOutcome::Opened { .. }),
            "{} did not open",
            path.display()
        );
        app
    }

    fn entry_object(app: &PdfxiApp, object: ObjectId) -> AnnotationEntry {
        app.annotations()
            .iter()
            .find(|entry| entry.object == object)
            .cloned()
            .expect("annotation object is listed")
    }

    #[test]
    fn thread_root_owns_the_hit_test_label_drag_and_delete() {
        let mut app = open_excel();
        app.dispatch(
            AppCommand::AddNote {
                page: 0,
                x: 100.0,
                y: 500.0,
                contents: "Root comment".to_owned(),
            },
            None,
        );
        let root = app.annotations()[0].clone();
        app.dispatch(
            AppCommand::ReplyToAnnotation {
                page: 0,
                id: root.view.id.clone(),
                contents: "Reply text".to_owned(),
            },
            None,
        );
        assert_eq!(app.annotation_count(), 2);
        let reply = app
            .annotations()
            .iter()
            .find(|entry| entry.view.parent_object == Some(root.object))
            .expect("reply")
            .clone();

        // The reply shares the root rect; a hit anywhere in the thread resolves
        // to the root object, never to the reply.
        assert_eq!(reply.view.rect, root.view.rect);
        assert_eq!(
            app.comment_hit_test_object(0, 112.0, 512.0),
            Some(root.object)
        );
        let labels = app.visible_comment_labels();
        assert_eq!(labels.len(), 1, "one label per thread: {labels:?}");
        assert_eq!(labels[0].1, root.object);
        assert!(
            labels[0].2.contains("(+1 reply)"),
            "the root label must count the reply: {}",
            labels[0].2
        );

        // One drag on the root moves the root and the reply together.
        assert!(app.begin_comment_drag_object(0, root.object, 112.0, 512.0));
        app.update_comment_drag(142.0, 532.0);
        assert!(app.finish_comment_drag(142.0, 532.0));
        let moved_root = entry_object(&app, root.object);
        let moved_reply = entry_object(&app, reply.object);
        assert_eq!(
            (moved_root.view.rect.x0(), moved_root.view.rect.y0()),
            (130.0, 520.0)
        );
        assert_eq!(
            (moved_reply.view.rect.x0(), moved_reply.view.rect.y0()),
            (130.0, 520.0),
            "the reply must move with the root"
        );

        // Delete from the root removes the whole thread.
        assert!(app.begin_comment_drag_object(0, root.object, 142.0, 532.0));
        assert!(!app.finish_comment_drag(142.0, 532.0));
        assert!(app.delete_selected_comment());
        assert_eq!(app.annotation_count(), 0, "delete removes both entries");
    }

    #[test]
    fn nm_less_annotations_select_move_and_delete_independently() {
        let mut document = annotated_document(&[(80.0, 80.0, "Left"), (300.0, 80.0, "Right")]);
        let views = list_annotations(&document, 0).expect("list");
        for view in &views {
            edit_annotation(&mut document, view.object, |dictionary| {
                dictionary.remove("NM");
            });
        }
        let document = reparse(&document);
        let path = write_pdf("nm-less", &document);
        let mut app = open_pdf(&path);
        let entries = app.annotations().to_vec();
        assert!(entries.iter().all(|entry| entry.view.id.is_empty()));
        let left = entries[0].clone();
        let right = entries[1].clone();

        assert_eq!(
            app.comment_hit_test_object(0, 92.0, 92.0),
            Some(left.object)
        );
        assert_eq!(
            app.comment_hit_test_object(0, 312.0, 92.0),
            Some(right.object)
        );
        assert!(app.begin_comment_drag_object(0, left.object, 92.0, 92.0));
        app.update_comment_drag(102.0, 92.0);
        assert!(app.finish_comment_drag(102.0, 92.0));
        assert_eq!(entry_object(&app, left.object).view.rect.x0(), 90.0);
        assert_eq!(entry_object(&app, right.object).view.rect.x0(), 300.0);

        assert!(app.begin_comment_drag_object(0, right.object, 312.0, 92.0));
        assert!(!app.finish_comment_drag(312.0, 92.0));
        assert!(app.delete_selected_comment());
        assert_eq!(app.annotation_count(), 1);
        assert_eq!(app.annotations()[0].object, left.object);
    }

    #[test]
    fn a_duplicated_nm_moves_the_clicked_object_not_the_first_match() {
        let mut document = annotated_document(&[(90.0, 90.0, "First"), (300.0, 90.0, "Second")]);
        let views = list_annotations(&document, 0).expect("list");
        for view in &views {
            edit_annotation(&mut document, view.object, |dictionary| {
                dictionary.insert(
                    "NM".to_owned(),
                    Object::String(pdfxi_core::encode_text_string("duplicate")),
                );
            });
        }
        let document = reparse(&document);
        let path = write_pdf("duplicate-nm", &document);
        let mut app = open_pdf(&path);
        let first = app.annotations()[0].clone();
        let second = app.annotations()[1].clone();
        assert_eq!(first.view.id, "duplicate");
        assert_eq!(second.view.id, "duplicate");

        assert_eq!(
            app.comment_hit_test_object(0, 312.0, 102.0),
            Some(second.object)
        );
        assert!(app.begin_comment_drag_object(0, second.object, 312.0, 102.0));
        app.update_comment_drag(322.0, 102.0);
        assert!(app.finish_comment_drag(322.0, 102.0));
        assert_eq!(
            entry_object(&app, first.object).view.rect.x0(),
            90.0,
            "the first annotation with the duplicated /NM must not move"
        );
        assert_eq!(
            entry_object(&app, second.object).view.rect.x0(),
            310.0,
            "the clicked object must move"
        );
    }

    /// Open a PDF whose two annotations both carry `nm` as `/NM`.
    ///
    /// `None` removes `/NM` from both, the way a producer that omits the
    /// optional identifier leaves the file.
    fn open_with_name(tag: &str, nm: Option<&str>) -> PdfxiApp {
        let mut document = annotated_document(&[(90.0, 90.0, "First"), (300.0, 90.0, "Second")]);
        let views = list_annotations(&document, 0).expect("list");
        for view in &views {
            edit_annotation(&mut document, view.object, |dictionary| match nm {
                Some(value) => {
                    dictionary.insert(
                        "NM".to_owned(),
                        Object::String(pdfxi_core::encode_text_string(value)),
                    );
                }
                None => {
                    dictionary.remove("NM");
                }
            });
        }
        open_pdf(&write_pdf(tag, &reparse(&document)))
    }

    /// BUG-033: the command handle is built from the object, never from `/NM`.
    #[test]
    fn annotation_handles_encode_the_object_not_the_name() {
        let app = open_with_name("handle-format", Some("duplicate"));
        let first = app.annotations()[0].clone();
        let second = app.annotations()[1].clone();
        assert_eq!(first.view.id, second.view.id, "both names are identical");
        assert_ne!(
            annotation_handle(first.page, first.object),
            annotation_handle(second.page, second.object),
            "two objects with one /NM still get distinct handles"
        );
        assert_ne!(
            annotation_handle(second.page, second.object),
            second.view.id
        );
        assert_eq!(
            parse_annotation_handle(&annotation_handle(2, ObjectId::new(7, 1))),
            Some((2, ObjectId::new(7, 1)))
        );
        assert_eq!(parse_annotation_handle("duplicate"), None);
        assert_eq!(parse_annotation_handle("pdfxi-ann:0:not-a-number:0"), None);
        assert_eq!(parse_annotation_handle("pdfxi-ann:0:7:1:extra"), None);
    }

    /// BUG-033: panel actions address the clicked object when `/NM` is absent.
    #[test]
    fn panel_actions_target_the_clicked_nm_less_annotation() {
        let mut app = open_with_name("panel-nm-less", None);
        let first = app.annotations()[0].clone();
        let second = app.annotations()[1].clone();
        assert!(first.view.id.is_empty());
        assert!(second.view.id.is_empty());
        let handle = annotation_handle(second.page, second.object);

        // Open: the row selects the second thread, not the first.
        app.dispatch(
            AppCommand::OpenAnnotation {
                page: second.page,
                id: handle.clone(),
            },
            None,
        );
        assert!(app.comments.popup_open);
        assert_eq!(
            app.selected_annotation()
                .map(|(page, view)| (page, view.object)),
            Some((second.page, second.object))
        );

        // Resolve: only the second entry changes state.
        app.dispatch(
            AppCommand::SetAnnotationResolved {
                page: second.page,
                id: handle.clone(),
                resolved: true,
            },
            None,
        );
        assert!(is_resolved(&entry_object(&app, second.object).view));
        assert!(!is_resolved(&entry_object(&app, first.object).view));

        // Edit: only the second entry's text changes.
        app.dispatch(
            AppCommand::UpdateAnnotation {
                page: second.page,
                id: handle.clone(),
                contents: "Edited second".to_owned(),
            },
            None,
        );
        assert_eq!(
            entry_object(&app, second.object).view.contents,
            "Edited second"
        );
        assert_eq!(entry_object(&app, first.object).view.contents, "First");

        // Reply: the reply hangs under the second object.
        app.dispatch(
            AppCommand::ReplyToAnnotation {
                page: second.page,
                id: handle.clone(),
                contents: "Reply to second".to_owned(),
            },
            None,
        );
        let reply = app
            .annotations()
            .iter()
            .find(|entry| entry.view.parent_object == Some(second.object))
            .expect("a reply to the clicked thread")
            .clone();
        assert_eq!(reply.view.contents, "Reply to second");
        assert!(
            app.annotations()
                .iter()
                .all(|entry| entry.view.parent_object != Some(first.object))
        );

        // Delete: the second thread and its reply go, the first stays.
        app.dispatch(
            AppCommand::DeleteAnnotation {
                page: second.page,
                id: handle,
            },
            None,
        );
        assert!(app.comments_error().is_none(), "{:?}", app.comments_error());
        assert_eq!(app.annotation_count(), 1);
        assert_eq!(app.annotations()[0].object, first.object);
    }

    /// BUG-033: popup buttons address the clicked object when `/NM` repeats.
    #[test]
    fn comment_popup_actions_target_the_clicked_duplicate_nm_thread() {
        let mut app = open_with_name("popup-duplicate", Some("duplicate"));
        let first = app.annotations()[0].clone();
        let second = app.annotations()[1].clone();
        assert_eq!(first.view.id, "duplicate");
        assert_eq!(second.view.id, "duplicate");
        let handle = annotation_handle(second.page, second.object);

        // Open the second row; the popup shows the second thread.
        app.dispatch(
            AppCommand::OpenAnnotation {
                page: second.page,
                id: handle.clone(),
            },
            None,
        );
        assert_eq!(
            app.selected_annotation().map(|(_, view)| view.object),
            Some(second.object)
        );

        // Reply.
        app.dispatch(
            AppCommand::ReplyToAnnotation {
                page: second.page,
                id: handle.clone(),
                contents: "Popup reply".to_owned(),
            },
            None,
        );
        assert_eq!(
            app.annotations()
                .iter()
                .filter(|entry| entry.view.parent_object == Some(second.object))
                .count(),
            1
        );
        assert!(
            app.annotations()
                .iter()
                .all(|entry| entry.view.parent_object != Some(first.object))
        );

        // Resolve.
        app.dispatch(
            AppCommand::SetAnnotationResolved {
                page: second.page,
                id: handle.clone(),
                resolved: true,
            },
            None,
        );
        assert!(is_resolved(&entry_object(&app, second.object).view));
        assert!(!is_resolved(&entry_object(&app, first.object).view));

        // Edit (popup Save edit).
        app.dispatch(
            AppCommand::UpdateAnnotation {
                page: second.page,
                id: handle.clone(),
                contents: "Popup edit".to_owned(),
            },
            None,
        );
        assert_eq!(
            entry_object(&app, second.object).view.contents,
            "Popup edit"
        );
        assert_eq!(entry_object(&app, first.object).view.contents, "First");

        // Delete.
        app.dispatch(
            AppCommand::DeleteAnnotation {
                page: second.page,
                id: handle.clone(),
            },
            None,
        );
        assert_eq!(app.annotation_count(), 1);
        assert_eq!(app.annotations()[0].object, first.object);

        // A stale handle for the deleted thread must mutate nothing.
        app.comments.error = None;
        app.dispatch(
            AppCommand::DeleteAnnotation {
                page: second.page,
                id: handle,
            },
            None,
        );
        assert_eq!(app.annotation_count(), 1);
        assert!(app.comments_error().is_some());
    }

    /// BUG-033: clicking the second panel row opens the second thread.
    #[test]
    fn panel_row_click_opens_the_clicked_nm_less_thread() {
        let app = open_with_name("panel-row-click", None);
        let first = app.annotations()[0].clone();
        let second = app.annotations()[1].clone();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 700.0))
            .build_state(
                |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        app.comments_panel_ui(
                            ui,
                            Palette::for_mode(crate::design::ThemeMode::Light),
                        );
                    });
                },
                app,
            );
        harness.run();
        harness.get_by_label("Note  Second").click();
        harness.run();
        let app = harness.state();
        assert_eq!(
            app.selected_annotation().map(|(_, view)| view.object),
            Some(second.object),
            "the clicked row must select its own object, not the first /NM-less one"
        );
        assert_ne!(first.object, second.object);
    }

    /// BUG-033: the second row's Delete removes only its own annotation.
    #[test]
    fn panel_delete_uses_the_clicked_row_when_nm_is_missing() {
        let app = open_with_name("panel-harness-delete", None);
        let first = app.annotations()[0].clone();
        let second = app.annotations()[1].clone();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 700.0))
            .build_state(
                |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        app.comments_panel_ui(
                            ui,
                            Palette::for_mode(crate::design::ThemeMode::Light),
                        );
                    });
                },
                app,
            );
        harness.run();
        {
            let deletes: Vec<_> = harness.get_all_by_label("Delete").collect();
            assert_eq!(deletes.len(), 2, "one Delete per panel row");
            deletes[1].click();
        }
        harness.run();
        let app = harness.state();
        assert_eq!(app.annotation_count(), 1);
        assert_eq!(
            app.annotations()[0].object,
            first.object,
            "the first /NM-less annotation must survive"
        );
        assert_ne!(first.object, second.object);
    }

    /// BUG-033: the popup Delete removes the clicked thread with duplicate `/NM`.
    #[test]
    fn popup_delete_uses_the_clicked_thread_when_nm_repeats() {
        let mut app = open_with_name("popup-harness-delete", Some("duplicate"));
        let first = app.annotations()[0].clone();
        let second = app.annotations()[1].clone();
        app.open_annotation_popup(0, &annotation_handle(second.page, second.object));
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
        harness.get_by_label("Delete").click();
        harness.run();
        let app = harness.state();
        assert_eq!(app.annotation_count(), 1);
        assert_eq!(
            app.annotations()[0].object,
            first.object,
            "the first thread with the duplicated /NM must survive"
        );
        assert_ne!(first.object, second.object);
    }

    #[test]
    fn hidden_and_no_view_annotations_are_neither_labeled_nor_hit_tested() {
        let mut document = annotated_document(&[
            (90.0, 90.0, "Hidden"),
            (300.0, 90.0, "NoView"),
            (500.0, 90.0, "Visible"),
        ]);
        let views = list_annotations(&document, 0).expect("list");
        edit_annotation(&mut document, views[0].object, |dictionary| {
            dictionary.insert("F".to_owned(), Object::Integer(1 << 1));
        });
        edit_annotation(&mut document, views[1].object, |dictionary| {
            dictionary.insert("F".to_owned(), Object::Integer(1 << 5));
        });
        let document = reparse(&document);
        let path = write_pdf("hidden-no-view", &document);
        let app = open_pdf(&path);
        let visible = app
            .annotations()
            .iter()
            .find(|entry| entry.view.is_visible())
            .expect("one visible annotation")
            .clone();
        assert_eq!(app.comment_hit_test_object(0, 102.0, 102.0), None);
        assert_eq!(app.comment_hit_test_object(0, 312.0, 102.0), None);
        assert_eq!(
            app.comment_hit_test_object(0, 512.0, 102.0),
            Some(visible.object)
        );
        let labels = app.visible_comment_labels();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].1, visible.object);
        // Hidden annotations are still listed in the panel; only the canvas
        // label and hit test skip them.
        assert_eq!(app.annotation_count(), 3);
    }

    #[test]
    fn locked_and_read_only_annotations_refuse_drag_and_delete_with_a_status() {
        let mut document = annotated_document(&[
            (90.0, 90.0, "Locked"),
            (300.0, 90.0, "ReadOnly"),
            (500.0, 90.0, "Normal"),
        ]);
        let views = list_annotations(&document, 0).expect("list");
        edit_annotation(&mut document, views[0].object, |dictionary| {
            dictionary.insert("F".to_owned(), Object::Integer(1 << 7));
        });
        edit_annotation(&mut document, views[1].object, |dictionary| {
            dictionary.insert("F".to_owned(), Object::Integer(1 << 6));
        });
        let document = reparse(&document);
        let path = write_pdf("locked-read-only", &document);
        let mut app = open_pdf(&path);
        let locked = app.annotations()[0].clone();
        let read_only = app.annotations()[1].clone();

        for (entry, x0) in [(&locked, 90.0_f32), (&read_only, 300.0_f32)] {
            let cx = x0 + 12.0;
            assert_eq!(
                app.comment_hit_test_object(0, cx, 102.0),
                Some(entry.object),
                "a locked or read-only annotation stays selectable"
            );
            assert!(app.begin_comment_drag_object(0, entry.object, cx, 102.0));
            app.update_comment_drag(cx + 20.0, 102.0);
            assert!(
                !app.finish_comment_drag(cx + 20.0, 102.0),
                "a locked or read-only annotation must not move"
            );
            assert_eq!(app.status(), "Locked comments cannot be moved");
            assert_eq!(entry_object(&app, entry.object).view.rect.x0(), x0);
            assert!(app.selected_annotation().is_some());
            assert_eq!(app.annotation_count(), 3);
            assert!(app.delete_selected_comment());
            assert_eq!(app.annotation_count(), 3, "delete must be refused");
            assert_eq!(app.status(), "Locked comments cannot be deleted");
        }

        // The writable neighbour still moves and deletes normally.
        let normal = app.annotations()[2].clone();
        assert!(app.begin_comment_drag_object(0, normal.object, 512.0, 102.0));
        app.update_comment_drag(522.0, 102.0);
        assert!(app.finish_comment_drag(522.0, 102.0));
        assert_eq!(entry_object(&app, normal.object).view.rect.x0(), 510.0);
    }

    #[test]
    fn a_one_point_screen_wiggle_selects_without_moving() {
        // Start from a saved file with one real annotation so the test can
        // prove a click writes no revision and a drag writes exactly one.
        let path = write_pdf("wiggle", &annotated_document(&[(100.0, 500.0, "Wiggle")]));
        let mut app = open_pdf(&path);
        let entry = app.annotations()[0].clone();
        let id = app.state.active_tab_id().expect("an active tab");
        assert!(
            !app.state.active_tab().is_some_and(|tab| tab.is_dirty()),
            "the saved file opens clean"
        );
        assert_eq!(
            app.sessions.get(&id).expect("session").revision_count(),
            0,
            "no revision before the gesture"
        );

        let press = egui::pos2(200.0, 200.0);
        assert!(app.begin_comment_drag_object_at_screen(
            0,
            entry.object,
            110.0,
            510.0,
            Some(press),
        ));
        app.update_comment_drag_at_screen(111.5, 511.5, Some(egui::pos2(201.0, 201.0)));
        assert!(
            app.comment_drag_preview_delta(0, entry.object).is_none(),
            "a sub-tolerance wiggle must not move the drag preview"
        );
        assert!(
            !app.finish_comment_drag_at_screen(111.5, 511.5, Some(egui::pos2(201.0, 201.0))),
            "a one-point wiggle is a click, not a drag"
        );
        assert_eq!(entry_object(&app, entry.object).view.rect.x0(), 100.0);
        assert!(app.selected_annotation().is_some());
        assert_eq!(
            app.sessions.get(&id).expect("session").revision_count(),
            0,
            "a click must not append a move revision"
        );
        assert!(
            !app.state.active_tab().is_some_and(|tab| tab.is_dirty()),
            "a click must leave the document clean"
        );

        assert!(app.begin_comment_drag_object_at_screen(
            0,
            entry.object,
            110.0,
            510.0,
            Some(press),
        ));
        app.update_comment_drag_at_screen(117.0, 510.0, Some(egui::pos2(207.0, 200.0)));
        let preview = app
            .comment_drag_preview_delta(0, entry.object)
            .expect("a drag past the tolerance previews its move");
        assert!(
            (preview.0 - 7.0).abs() < 0.02 && preview.1.abs() < 0.02,
            "the preview follows the pointer past the tolerance: {preview:?}"
        );
        assert!(app.finish_comment_drag_at_screen(117.0, 510.0, Some(egui::pos2(207.0, 200.0)),));
        assert_eq!(entry_object(&app, entry.object).view.rect.x0(), 107.0);
        assert!(
            (entry_object(&app, entry.object).view.rect.x0() - (entry.view.rect.x0() + preview.0))
                .abs()
                < 0.02,
            "the committed rectangle matches the preview"
        );
        assert_eq!(
            app.sessions.get(&id).expect("session").revision_count(),
            1,
            "one drag past the tolerance writes exactly one move revision"
        );
        assert!(
            app.state.active_tab().is_some_and(|tab| tab.is_dirty()),
            "the move dirties the document"
        );
    }
    /// BUG-023: a comment press owns the gesture, so the text under the note
    /// never starts a selection. The control harness proves the same press on
    /// bare text does select, so the assertion cannot pass vacuously.
    #[test]
    fn a_comment_press_does_not_start_text_selection_under_it() {
        // The fixture's first usable span gives a real text target and the note
        // is placed over its centre in PDF user space.
        let probe = open_excel();
        assert!(
            !probe.text_pages.is_empty(),
            "fixture text must be extracted"
        );
        let page_height = probe.page_sizes.first().expect("page size").height_pt;
        let span = probe.text_pages[0]
            .spans()
            .iter()
            .find(|span| !span.text.trim().is_empty() && span.width >= 24.0)
            .cloned()
            .expect("a usable text span");
        let span_x = span.x;
        let span_y = span.y;
        let span_width = span.width;
        let span_height = span.height;
        let center_x = span_x + span_width / 2.0;
        let center_y_down = span_y + span_height / 2.0;
        let note_x = center_x - 12.0;
        let note_y = page_height - center_y_down - 12.0;
        let path = write_pdf(
            "selection-owner",
            &annotated_document(&[(note_x, note_y, "Over text")]),
        );

        let mut app = open_pdf(&path);
        assert!(!app.text_pages.is_empty(), "text survives the save/reopen");
        let note = app.annotations()[0].clone();
        app.state.set_zoom(Zoom::custom(1.0)).expect("zoom");
        app.scroll_x = 0.0;
        app.scroll_y = 0.0;

        let mut harness = Harness::builder().with_size(FORM_CANVAS).build_state(
            |ctx, app| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| app.canvas_content_ui(ui));
            },
            app,
        );
        harness.run();
        let app = harness.state();
        let viewport = CanvasSize::new(
            FORM_CANVAS.x - 2.0 * FORM_INSET,
            FORM_CANVAS.y - 2.0 * FORM_INSET,
        );
        let layout = layout_for_state(&app.state, viewport, &app.page_sizes).expect("layout");
        let pad_x = canvas_pad_x(&layout, viewport);
        let local = CanvasRect::new(
            note.view.rect.x0(),
            page_height - note.view.rect.y1(),
            note.view.rect.width(),
            note.view.rect.height(),
        );
        let screen = app
            .page_local_screen_rect(&layout, egui::pos2(FORM_INSET, FORM_INSET), pad_x, 0, local)
            .expect("the note maps to the screen");
        let centre = screen.center();
        assert_eq!(
            app.comment_hit_test_object(0, center_x, page_height - center_y_down),
            Some(note.object),
            "the note sits over the chosen text"
        );

        harness.event(egui::Event::PointerMoved(centre));
        harness.step();
        harness.event(egui::Event::PointerButton {
            pos: centre,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
        assert!(
            harness.state().comments.press_held,
            "the comment owns the press for the whole gesture"
        );
        assert!(
            harness.state().selection.anchor().is_none(),
            "a press on a comment must not start a text selection beneath it"
        );

        let dragged = centre + egui::vec2(40.0, 0.0);
        harness.event(egui::Event::PointerMoved(dragged));
        harness.step();
        harness.event(egui::Event::PointerButton {
            pos: dragged,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
        let app = harness.state();
        assert!(
            app.selection.anchor().is_none(),
            "a comment drag selects no text under it"
        );
        let moved = app
            .annotations()
            .iter()
            .find(|entry| entry.object == note.object)
            .expect("the note is still listed")
            .view
            .rect;
        assert_eq!(
            moved.x0(),
            note.view.rect.x0() + 40.0,
            "the comment gesture moves only the comment"
        );

        // Control: with no note over the text, the same press and drag selects.
        let mut control = open_excel();
        control.state.set_zoom(Zoom::custom(1.0)).expect("zoom");
        control.scroll_x = 0.0;
        control.scroll_y = 0.0;
        let mut harness = Harness::builder().with_size(FORM_CANVAS).build_state(
            |ctx, app| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| app.canvas_content_ui(ui));
            },
            control,
        );
        harness.run();
        let app = harness.state();
        let viewport = CanvasSize::new(
            FORM_CANVAS.x - 2.0 * FORM_INSET,
            FORM_CANVAS.y - 2.0 * FORM_INSET,
        );
        let layout = layout_for_state(&app.state, viewport, &app.page_sizes).expect("layout");
        let pad_x = canvas_pad_x(&layout, viewport);
        let local = CanvasRect::new(span_x, span_y, span_width, span_height);
        let screen = app
            .page_local_screen_rect(&layout, egui::pos2(FORM_INSET, FORM_INSET), pad_x, 0, local)
            .expect("the span maps to the screen");
        let start = screen.left_center();
        harness.event(egui::Event::PointerMoved(start));
        harness.step();
        harness.event(egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
        assert!(
            harness.state().selection.anchor().is_some(),
            "bare text still accepts a selection, so the note test is meaningful"
        );
    }
    /// The canvas harness: the real viewer canvas in a fixed window.
    const FORM_CANVAS: egui::Vec2 = egui::vec2(1200.0, 900.0);
    const FORM_INSET: f32 = 18.0;

    fn form_click(harness: &mut Harness<'static, PdfxiApp>, pos: egui::Pos2) {
        harness.event(egui::Event::PointerMoved(pos));
        harness.step();
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }

    #[test]
    fn a_comment_press_over_a_form_field_does_not_toggle_the_widget() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/pdfxi-forms-selfmade.pdf");
        let mut app = PdfxiApp::new();
        assert!(matches!(
            app.open_document(&path),
            OpenOutcome::Opened { .. }
        ));
        app.refresh_forms();
        let field = app
            .forms
            .model
            .as_ref()
            .expect("the form model reads")
            .fields()
            .iter()
            .find(|field| field.name == "checkbox-field")
            .expect("the checkbox field")
            .clone();
        let widget = field.widgets.first().expect("checkbox widget").clone();
        let page = widget.page.expect("widget page");
        let page_height = app.page_sizes.get(page).expect("page size").height_pt;
        let rect = widget.rect;
        let before = app
            .form_field_values()
            .into_iter()
            .find(|(name, _)| name == "checkbox-field")
            .map(|(_, value)| value);
        let baseline = app.annotation_count();
        let note_x = rect.left as f32 + rect.width() as f32 / 2.0 - 12.0;
        let note_y = rect.bottom as f32 + rect.height() as f32 / 2.0 - 12.0;
        app.dispatch(
            AppCommand::AddNote {
                page,
                x: note_x,
                y: note_y,
                contents: "Over the field".to_owned(),
            },
            None,
        );
        assert_eq!(app.annotation_count(), baseline + 1);
        let object = app
            .annotations()
            .iter()
            .rev()
            .find(|entry| entry.view.contents == "Over the field")
            .expect("the new note is listed")
            .object;
        app.state.set_zoom(Zoom::custom(1.0)).expect("zoom");
        app.scroll_x = 0.0;
        app.scroll_y = 0.0;

        let mut harness = Harness::builder().with_size(FORM_CANVAS).build_state(
            |ctx, app| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| app.canvas_content_ui(ui));
            },
            app,
        );
        harness.run();

        let app = harness.state();
        let viewport = CanvasSize::new(
            FORM_CANVAS.x - 2.0 * FORM_INSET,
            FORM_CANVAS.y - 2.0 * FORM_INSET,
        );
        let layout = layout_for_state(&app.state, viewport, &app.page_sizes).expect("layout");
        let pad_x = canvas_pad_x(&layout, viewport);
        let local = CanvasRect::new(
            rect.left as f32,
            page_height - rect.top as f32,
            rect.width() as f32,
            rect.height() as f32,
        );
        let screen = app
            .page_local_screen_rect(
                &layout,
                egui::pos2(FORM_INSET, FORM_INSET),
                pad_x,
                page,
                local,
            )
            .expect("the widget maps to the screen");
        form_click(&mut harness, screen.center());

        let app = harness.state();
        let after = app
            .form_field_values()
            .into_iter()
            .find(|(name, _)| name == "checkbox-field")
            .map(|(_, value)| value);
        assert_eq!(
            after, before,
            "a comment press must not also toggle the form widget"
        );
        assert_eq!(app.annotation_count(), baseline + 1);
        let selected = app.selected_annotation().expect("the comment is selected");
        assert_eq!(selected.1.object, object);
    }

    /// The certificate-signing appearance is locked at creation, so a drag or
    /// Delete after signing cannot append a revision and clear the badge.
    #[test]
    fn a_signed_document_locks_its_appearance_against_drag_and_delete() {
        use pdfxi_document::DocumentSession;
        use pdfxi_security::{SignOptions, SigningIdentity};

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let pdf = root.join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let pfx = root.join("../pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx");
        let identity = SigningIdentity::from_pfx(
            &std::fs::read(&pfx).expect("the PFX fixture is readable"),
            "pdfxi-test-pfx",
        )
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
        let dir = temp_dir("signed-lock");
        let path = dir.join("signed.pdf");
        std::fs::write(&path, session.bytes()).expect("write the signed PDF");

        let mut app = open_pdf(&path);
        let id = app.state.active_tab_id().expect("an active tab");
        let before_bytes = app.sessions.get(&id).expect("session").bytes().to_vec();
        let before_revision = app.sessions.get(&id).expect("session").revision_count();
        assert!(
            app.signature_badge_visible(),
            "the signed file opens with the badge"
        );
        let entry = app
            .annotations()
            .iter()
            .find(|entry| entry.view.id.starts_with("pdfxi-signature-"))
            .expect("the signature note is listed")
            .clone();
        assert!(entry.view.is_immutable());
        let rect = entry.view.rect;
        let cx = (rect.x0() + rect.x1()) / 2.0;
        let cy = (rect.y0() + rect.y1()) / 2.0;
        assert_eq!(app.comment_hit_test_object(0, cx, cy), Some(entry.object));

        assert!(app.begin_comment_drag_object(0, entry.object, cx, cy));
        app.update_comment_drag(cx + 40.0, cy + 10.0);
        assert!(
            !app.finish_comment_drag(cx + 40.0, cy + 10.0),
            "the signed appearance must not move"
        );
        assert_eq!(app.status(), "Locked comments cannot be moved");
        assert!(app.begin_comment_drag_object(0, entry.object, cx, cy));
        assert!(!app.finish_comment_drag(cx, cy));
        assert!(app.delete_selected_comment(), "the click still selects");
        assert_eq!(app.status(), "Locked comments cannot be deleted");
        assert!(
            app.signature_badge_visible(),
            "a refused drag/delete must not append a revision"
        );
        assert!(
            app.annotations()
                .iter()
                .any(|entry| entry.view.id.starts_with("pdfxi-signature-")),
            "the signed appearance is still in the document"
        );
        assert_eq!(
            app.sessions.get(&id).expect("session").revision_count(),
            before_revision,
            "a refused drag or delete must not append a revision"
        );
        assert_eq!(
            app.sessions.get(&id).expect("session").bytes(),
            before_bytes.as_slice(),
            "the signed bytes must be byte-for-byte unchanged"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-019/T-0434: the overlay culls a page scrolled out of view and caps
    /// the hover preview of a long note, on a real two-page document.
    #[test]
    fn the_overlay_culls_an_offscreen_page_and_caps_a_long_tooltip() {
        let source =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/multipage-2.pdf");
        let mut document = Document::from_bytes(std::fs::read(&source).expect("read the fixture"))
            .expect("parse the two-page fixture");
        let long = "A long production comment. ".repeat(120);
        assert!(long.chars().count() > COMMENT_TOOLTIP_MAX_CHARS);
        add_text_note(
            &mut document,
            0,
            Point::new(100.0, 500.0),
            &long,
            "Reviewer",
            "long-note",
        )
        .expect("add the long note");
        add_text_note(
            &mut document,
            1,
            Point::new(100.0, 500.0),
            "Second page",
            "Reviewer",
            "second-page-note",
        )
        .expect("add the second-page note");
        let dir = temp_dir("two-page-overlay");
        let path = dir.join("two-page.pdf");
        std::fs::write(&path, document.save_incremental().expect("save")).expect("write the PDF");

        let mut app = open_pdf(&path);
        app.state.set_zoom(Zoom::custom(1.0)).expect("zoom");
        app.scroll_y = 0.0;
        assert_eq!(app.annotation_count(), 2, "both pages are listed");

        let viewport = CanvasSize::new(800.0, 600.0);
        let layout = layout_for_state(&app.state, viewport, &app.page_sizes).expect("layout");
        let pad_x = canvas_pad_x(&layout, viewport);
        let clip = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let first = app
            .annotations()
            .iter()
            .find(|entry| entry.page == 0)
            .expect("page-1 note")
            .clone();
        let second = app
            .annotations()
            .iter()
            .find(|entry| entry.page == 1)
            .expect("page-2 note")
            .clone();
        assert!(
            app.comment_entry_in_view(&layout, &first, egui::Pos2::ZERO, pad_x, clip),
            "the first page is visible"
        );
        assert!(
            !app.comment_entry_in_view(&layout, &second, egui::Pos2::ZERO, pad_x, clip),
            "the second page is scrolled out and its label must be culled"
        );

        let preview = comment_tooltip(&first.view.contents);
        assert_eq!(
            preview.chars().count(),
            COMMENT_TOOLTIP_MAX_CHARS + 1,
            "the hover preview is capped with one ellipsis"
        );
        assert!(preview.ends_with('…'));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
