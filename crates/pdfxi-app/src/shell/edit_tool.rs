//! Edit PDF tool (A-23 object editing and A-17 in-place text).
//!
//! While the tool is active a canvas click hit-tests the page's selectable
//! objects through [`pdfxi_edit::content_edit::list_objects`] and selects the
//! topmost one. Dragging the body moves the object, dragging a corner handle
//! resizes it, Delete removes it, and **Add text** places a new text box at the
//! next click.
//!
//! Every mutation clones the active session document, runs the matching
//! `pdfxi_edit::content_edit` function on the clone, and commits the result as
//! one undoable `DocumentSession::edit`. The source file is never written until
//! the user saves, and the shell never re-implements text geometry: all
//! placement and object identification come from the library.

use std::path::Path;
use std::time::Duration;

use pdfxi_core::{Dictionary, Document, Object};
use pdfxi_document::DocumentSession;
use pdfxi_edit::content_edit::{
    ObjectEditError, ObjectReplacement, PageObject, TextAlign, add_image, add_text_box,
    delete_object, list_objects, move_object, replace_object, replace_text_block_inline,
    resize_object, text_blocks,
};
use pdfxi_edit::{ImageFormat, ObjectKind, Point, Rect};
use pdfxi_security::Permission;

use super::commands::AppCommand;
use super::ocr::{OcrError, OcrJob, OcrMode, OcrPhase, start_page_ocr};
use crate::ui::{HelpTopic, PdfxiApp, active_tab_status, screen_to_canvas};
use crate::{CanvasLayout, CanvasRect, TabId};

/// One selected page object.
///
/// The object is addressed by its position in the current
/// [`list_objects`] result rather than by a stored identifier, so every
/// mutation resolves the identifier from the live document first.
///
/// A text-first hit from the Edit text action also records the line that was
/// clicked. The line is a hit-test/overlay hint only: move, resize, delete and
/// Apply text still operate on the containing text block, which is why `rect`
/// always stays the block rectangle.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EditSelection {
    /// Zero-based page index.
    pub page: usize,
    /// Zero-based index into the page's [`list_objects`] result.
    pub object: usize,
    /// Placed rectangle in default user space as `[x0, y0, x1, y1]`, y up.
    pub rect: [f32; 4],
    /// Zero-based index of the clicked line inside the text block, when the
    /// selection came from an Edit text line hit.
    pub line: Option<usize>,
    /// Placed rectangle of the clicked line as `[x0, y0, x1, y1]`, y up.
    pub line_rect: Option<[f32; 4]>,
    /// Whole-block text captured by a text-first hit, used to prefill the inline
    /// editor without re-reading the text model.
    pub block_text: Option<String>,
    /// Short human label shown in the toolbar.
    pub label: String,
    /// Whether the object is an image.
    pub is_image: bool,
}

impl EditSelection {
    /// The selection rectangle as a geometry [`Rect`].
    pub(crate) fn as_rect(&self) -> Option<Rect> {
        Rect::new(self.rect[0], self.rect[1], self.rect[2], self.rect[3]).ok()
    }
}

/// One of the four corner resize handles drawn around a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handle {
    /// Top-left corner.
    NorthWest,
    /// Top-right corner.
    NorthEast,
    /// Bottom-right corner.
    SouthEast,
    /// Bottom-left corner.
    SouthWest,
}

impl Handle {
    /// Every handle in a stable order.
    pub(crate) const ALL: [Self; 4] = [
        Self::NorthWest,
        Self::NorthEast,
        Self::SouthEast,
        Self::SouthWest,
    ];

    /// Whether this handle moves the left side.
    fn is_west(self) -> bool {
        matches!(self, Self::NorthWest | Self::SouthWest)
    }

    /// Whether this handle moves the bottom side.
    fn is_south(self) -> bool {
        matches!(self, Self::SouthEast | Self::SouthWest)
    }
}

/// What an in-progress canvas drag will do on release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragMode {
    /// Translate the selected object.
    Move,
    /// Scale the selected object from one corner.
    Resize(Handle),
}

/// Pointer state for one canvas frame, bundled so the edit tool keeps a small
/// argument list.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CanvasPointer {
    /// Pointer position over the canvas, when it is over the window.
    pub hover: Option<egui::Pos2>,
    /// Primary button pressed this frame.
    pub pressed: bool,
    /// Primary button released this frame.
    pub released: bool,
    /// Primary button double-clicked this frame.
    pub double_clicked: bool,
}

/// State of the Edit PDF tool and its toolbar window.
///
/// This type deliberately does not derive `Clone`, `Debug` or `PartialEq`: the
/// in-flight [`OcrJob`] owns an `mpsc::Receiver`, atomic flags, a render token
/// and the worker's join handle, none of which can be cloned or compared. No
/// caller clones or compares
/// this state (checked across the crate); the job is therefore kept out of any
/// derived state surface, as section 4.4 of the bug-tracker plan requires.
pub(crate) struct EditToolState {
    /// Whether the tool is active on the canvas.
    pub active: bool,
    /// The selected object, if any.
    pub selection: Option<EditSelection>,
    /// In-progress move or resize drag.
    pub drag: Option<DragMode>,
    /// Typed error from the last operation.
    pub error: Option<String>,
    /// Text placed by **Add text**.
    draft_text: String,
    /// Text shown by the inline editor for the selected text object.
    pub(crate) edit_text: String,
    /// Row of the clicked line that the editor shows when it opens.
    pub(crate) edit_text_row: Option<usize>,
    /// Whether the inline text editor is open for the selected text object.
    text_editing: bool,
    /// Whether the next canvas click should open the inline text editor.
    edit_text_armed: bool,
    /// `true` while the next canvas click places a new text box.
    placing_text: bool,
    /// Image bytes and format armed for the next canvas click.
    placing_image: Option<(Vec<u8>, ImageFormat)>,
    /// Pointer position where the current drag began, in PDF points.
    drag_start: Point,
    /// Latest pointer position of the current drag, in PDF points.
    drag_current: Point,
    /// Last toolbar window rectangle, used to ignore clicks on the card itself.
    window_rect: Option<egui::Rect>,
    /// Whether the Recognize text options are expanded.
    ocr_panel: bool,
    /// Last OCR result or progress message.
    ocr_status: Option<String>,
    /// One bounded OCR worker, or `None` when no job is running.
    ocr_job: Option<OcrJob>,
    /// Whether the last OCR attempt failed.
    ///
    /// Typed so the central app log can write `OCR failed` (`Area::Ocr`)
    /// instead of the generic edit event. A new job clears it.
    pub(crate) ocr_failed: bool,
}

impl Default for EditToolState {
    fn default() -> Self {
        Self {
            active: false,
            selection: None,
            drag: None,
            error: None,
            draft_text: "New text".to_owned(),
            edit_text: String::new(),
            edit_text_row: None,
            text_editing: false,
            edit_text_armed: false,
            placing_text: false,
            placing_image: None,
            drag_start: Point::new(0.0, 0.0),
            drag_current: Point::new(0.0, 0.0),
            window_rect: None,
            ocr_panel: false,
            ocr_status: None,
            ocr_job: None,
            ocr_failed: false,
        }
    }
}

impl EditToolState {
    /// Open the Recognize text options for the T-0515 design-review picture.
    #[cfg(test)]
    pub(crate) fn open_ocr_panel_for_picture(&mut self) {
        self.ocr_panel = true;
    }

    /// Drop everything tied to the previous document.
    ///
    /// An edit selection names a page and an object of one document, a drag
    /// holds the same, and the text drafts hold content the user typed for that
    /// document. None of them may follow the user into the next file (BUG-039),
    /// so the active-document change clears them and leaves the tool mode and
    /// its running OCR job alone.
    pub(crate) fn reset_document(&mut self) {
        self.selection = None;
        self.drag = None;
        self.error = None;
        self.ocr_failed = false;
        // BUG-141: a completion or failure line names the document it was
        // produced for; it must not stay in the card for the next file.
        self.ocr_status = None;
        self.text_editing = false;
        self.edit_text.clear();
        self.edit_text_armed = false;
        self.placing_text = false;
        self.placing_image = None;
        self.draft_text = "New text".to_owned();
    }
}

impl PdfxiApp {
    /// Handle [`crate::shell::commands::AppCommand::EditDocument`]: toggle the
    /// tool, explaining when no document is open.
    pub(crate) fn handle_edit_document_command(&mut self) {
        if self.edit.active {
            self.deactivate_edit_tool();
            return;
        }
        if self.state.active_tab_id().is_none() {
            self.status = "Open a document to edit".to_owned();
            return;
        }
        self.edit.active = true;
        self.edit.selection = None;
        self.edit.drag = None;
        self.edit.placing_text = false;
        self.edit.placing_image = None;
        self.edit.text_editing = false;
        self.edit.edit_text_armed = false;
        self.edit.edit_text.clear();
        self.edit.error = None;
        self.status = "Edit PDF: click an object".to_owned();
    }

    /// Leave the tool and return to the plain document view.
    pub(crate) fn deactivate_edit_tool(&mut self) {
        self.cancel_ocr();
        self.edit.active = false;
        self.edit.selection = None;
        self.edit.drag = None;
        self.edit.placing_text = false;
        self.edit.placing_image = None;
        self.edit.text_editing = false;
        self.edit.edit_text_armed = false;
        self.edit.edit_text.clear();
        self.status = active_tab_status(&self.state);
    }

    /// Whether the Edit PDF tool is active (harness accessor).
    #[must_use]
    pub fn edit_tool_active(&self) -> bool {
        self.edit.active
    }

    /// The selected object's page and list index (harness accessor).
    #[must_use]
    pub fn edit_tool_selected(&self) -> Option<(usize, usize)> {
        self.edit
            .selection
            .as_ref()
            .map(|selection| (selection.page, selection.object))
    }

    /// Select the topmost object on `page` containing `(x, y)` in PDF points.
    ///
    /// Returns `false` and clears the selection when nothing is hit. A listing
    /// failure is recorded as a typed error.
    pub(crate) fn edit_hit_test(&mut self, page: usize, x: f32, y: f32) -> bool {
        let Some(document) = self.edit_document() else {
            self.edit.selection = None;
            return false;
        };
        match list_objects(&document, page) {
            Ok(objects) => {
                let point = Point::new(x, y);
                if let Some((index, object)) = objects
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, object)| object.rect.contains_point(point))
                {
                    self.edit.selection = Some(selection_from(object, index));
                    self.edit.text_editing = false;
                    self.edit.error = None;
                    self.status = format!(
                        "Edit PDF: selected {} on page {}",
                        object_kind_label(object.kind),
                        page + 1
                    );
                    true
                } else {
                    self.edit.selection = None;
                    self.edit.text_editing = false;
                    self.status = "Edit PDF: no object at that point".to_owned();
                    false
                }
            }
            Err(error) => {
                self.edit.selection = None;
                self.edit.error = Some(error.to_string());
                false
            }
        }
    }

    /// Select the recognized text line under `(x, y)` when one is hit.
    ///
    /// This priority belongs to the explicit **Edit text** action only. A plain
    /// click keeps the topmost-object order of [`Self::edit_hit_test`] so a
    /// whole-page scan remains selectable for move/resize/delete even after a
    /// searchable OCR layer has been added. On a miss (for example an image-only
    /// page before OCR) this falls back to the normal hit test.
    pub(crate) fn edit_hit_test_text_first(&mut self, page: usize, x: f32, y: f32) -> bool {
        let Some(document) = self.edit_document() else {
            self.edit.selection = None;
            return false;
        };
        if let Some(hit) = line_hit(&document, page, Point::new(x, y)) {
            self.edit.selection = Some(selection_from_line_hit(page, &hit));
            self.edit.text_editing = false;
            self.edit.error = None;
            self.status = format!(
                "Edit PDF: selected text line {} on page {}",
                hit.line_index + 1,
                page + 1
            );
            return true;
        }
        self.edit_hit_test(page, x, y)
    }

    /// Move the selected object so its lower-left corner is `(x, y)`.
    ///
    /// Always applies to `page`; a selection on another page is rejected.
    pub(crate) fn move_selection_to(&mut self, page: usize, x: f32, y: f32) -> Result<(), String> {
        let selection = self
            .edit
            .selection
            .clone()
            .ok_or_else(|| "Select an object first".to_owned())?;
        if selection.page != page {
            return Err("The selected object is on another page".to_owned());
        }
        let dx = x - selection.rect[0];
        let dy = y - selection.rect[1];
        if dx.abs() < 0.01 && dy.abs() < 0.01 {
            return Ok(());
        }
        let (id, mut candidate) = self.active_edit_target()?;
        let object_id = object_id_at(&candidate, page, selection.object)?;
        move_object(
            &mut candidate,
            page,
            &object_id,
            f64::from(dx),
            f64::from(dy),
        )
        .map_err(|error| error.to_string())?;
        self.commit_edit(id, candidate)?;
        self.refresh_selection();
        self.edit.error = None;
        self.status = "Edit PDF: moved the object".to_owned();
        Ok(())
    }

    /// Resize the selected object by dragging `handle` to `(x, y)`.
    ///
    /// The opposite corner stays fixed. Text keeps its font size and wraps at the
    /// new width, so only the dragged side of a text block follows the pointer.
    pub(crate) fn resize_selection(
        &mut self,
        handle: Handle,
        x: f32,
        y: f32,
    ) -> Result<(), String> {
        let selection = self
            .edit
            .selection
            .clone()
            .ok_or_else(|| "Select an object first".to_owned())?;
        let rect = selection
            .as_rect()
            .ok_or_else(|| "The selection rectangle is invalid".to_owned())?;
        let (sx, sy) = resize_scales(handle, &rect, Point::new(x, y))
            .ok_or_else(|| "The selection rectangle is degenerate".to_owned())?;
        if (sx - 1.0).abs() < 0.01 && (sy - 1.0).abs() < 0.01 {
            return Ok(());
        }
        let target = resized_rect(handle, &rect, Point::new(x, y))
            .ok_or_else(|| "The selection rectangle is degenerate".to_owned())?;
        let (id, document) = self.active_edit_target()?;
        let (candidate, object) = resize_from_handle(
            document,
            &selection,
            handle,
            &target,
            (f64::from(sx), f64::from(sy)),
        )?;
        self.commit_edit(id, candidate)?;
        if let Some(current) = &mut self.edit.selection {
            current.object = object;
        }
        self.refresh_selection();
        self.edit.error = None;
        self.status = "Edit PDF: resized the object".to_owned();
        Ok(())
    }

    /// Delete the selected object.
    pub(crate) fn delete_selection(&mut self) -> Result<(), String> {
        let selection = self
            .edit
            .selection
            .clone()
            .ok_or_else(|| "Select an object first".to_owned())?;
        let (id, mut candidate) = self.active_edit_target()?;
        let object_id = object_id_at(&candidate, selection.page, selection.object)?;
        delete_object(&mut candidate, selection.page, &object_id)
            .map_err(|error| error.to_string())?;
        self.commit_edit(id, candidate)?;
        self.edit.selection = None;
        self.edit.drag = None;
        self.edit.error = None;
        self.status = "Edit PDF: deleted the object".to_owned();
        Ok(())
    }

    /// Place a new text box whose lower-left corner is `(x, y)`.
    ///
    /// The text comes from the toolbar's **Add text** field. The box is clamped
    /// to the page so a click near an edge still places usable content.
    pub(crate) fn add_text_at(&mut self, page: usize, x: f32, y: f32) -> Result<(), String> {
        let text = self.edit.draft_text.clone();
        if text.trim().is_empty() {
            return Err("Type the text to add first".to_owned());
        }
        let (width, height) = self.page_extent(page)?;
        let box_height = 28.0_f32.min(height).max(1.0);
        let box_width = 220.0_f32.min(width).max(1.0);
        let rect = self
            .clamp_pdf_box(page, x, y, box_width, box_height)
            .ok_or_else(|| format!("Page {} is not part of the document", page + 1))?;
        let (id, mut candidate) = self.active_edit_target()?;
        add_text_box(&mut candidate, page, rect, &text, 12.0, TextAlign::Left)
            .map_err(|error| error.to_string())?;
        self.commit_edit(id, candidate)?;
        self.edit.error = None;
        self.status = "Edit PDF: added text".to_owned();
        Ok(())
    }

    /// Classify whether `page` may start an editable OCR job automatically.
    ///
    /// Automatic OCR is destructive: it replaces the page's `/Contents` with a
    /// white fill and recognized text, so the original font is lost and any
    /// content-drawn highlight or rule disappears. Merely choosing **Edit text**
    /// must therefore never change the document (BUG-010).
    ///
    /// The page counts as genuinely image-only only when **all** of these hold:
    ///
    /// 1. the run model in [`page_has_text`] has no text block;
    /// 2. the renderer extracts no non-whitespace text, which catches text in a
    ///    Form XObject or behind a font the run model cannot load;
    /// 3. [`page_content_paints_only_images`] finds no text, path or shading
    ///    operator in the page content.
    ///
    /// A page with a text layer is [`AutoOcrGate::HasText`] so the normal
    /// text-first path runs; anything else that fails a check is
    /// [`AutoOcrGate::HasReplaceableContent`].
    fn auto_ocr_gate(&self, document: &Document, page: usize) -> AutoOcrGate {
        if page_has_text(document, page) || self.page_has_renderer_text(page) {
            return AutoOcrGate::HasText;
        }
        if !page_content_paints_only_images(document, page) {
            return AutoOcrGate::HasReplaceableContent;
        }
        AutoOcrGate::Allowed
    }

    /// Whether the renderer extracts any non-whitespace text from `page`.
    ///
    /// The run model only sees the page's own `/Contents`, so text inside a
    /// Form XObject or drawn with a font whose metrics cannot be loaded is
    /// invisible to it. The PDFium text layer covers both cases. A page already
    /// extracted when the document opened is answered from the cache; otherwise
    /// one page is extracted on demand, which is bounded work on the UI thread.
    ///
    /// Without the `pdfium` feature there is no renderer text; the run model and
    /// the content-stream gate still apply.
    fn page_has_renderer_text(&self, page: usize) -> bool {
        #[cfg(feature = "pdfium")]
        {
            if let Some(text) = self
                .text_pages
                .iter()
                .find(|text| text.page_number() == page)
            {
                return page_spans_have_text(text);
            }
            self.extract_text_page(page)
                .is_some_and(|text| page_spans_have_text(&text))
        }
        #[cfg(not(feature = "pdfium"))]
        {
            let _ = page;
            false
        }
    }

    /// Begin in-place editing of the text block under `(x, y)`.
    ///
    /// This is the single entry point for the three explicit Edit text actions
    /// (the button via [`Self::arm_text_edit`], double-click and the armed
    /// click). It therefore prefers a recognized text line at the point and
    /// records that line in the selection. Editing itself stays block-level:
    /// the inline editor is prefilled from the whole block and **Apply text**
    /// replaces the block. A click that misses every line falls back to the
    /// ordinary topmost-object hit test, which still opens a text block when
    /// the click lands in its padding.
    pub(crate) fn begin_text_edit_at(&mut self, page: usize, x: f32, y: f32) -> bool {
        // A page with no text layer cannot be edited yet. Start one bounded,
        // editable OCR job at the click point instead of selecting the scan and
        // silently doing nothing — but only when the page is genuinely
        // image-only. Editable OCR rewrites `/Contents`, so a text page, a Form
        // XObject page or a page with vector art keeps the normal text-first
        // path and never pays for a destructive rewrite (BUG-010).
        if let Some(document) = self.edit_document() {
            match self.auto_ocr_gate(&document, page) {
                AutoOcrGate::Allowed => {
                    if self.edit.ocr_job.is_some() {
                        self.status = "OCR is already running".to_owned();
                        return true;
                    }
                    self.start_ocr_job(page, OcrMode::Editable, Some((x, y)), true);
                    return true;
                }
                AutoOcrGate::HasReplaceableContent => {
                    self.fail(AUTO_OCR_REFUSED_STATUS.to_owned());
                    return true;
                }
                AutoOcrGate::HasText => {}
            }
        }
        if !self.edit_hit_test_text_first(page, x, y) {
            self.edit.text_editing = false;
            return false;
        }
        let Some(selection) = self.edit.selection.clone() else {
            return false;
        };
        if let Some(line) = selection.line {
            // A text-first hit already captured the whole block while looking
            // up the line, so the editor is prefilled without a second model
            // read. Applying still replaces the block, not just this line.
            self.edit.edit_text = selection.block_text.clone().unwrap_or_default();
            self.edit.edit_text_row = Some(line);
            self.edit.text_editing = true;
            self.edit.edit_text_armed = false;
            self.edit.error = None;
            self.status = format!(
                "Edit PDF: editing text line {}; choose Apply text",
                line + 1
            );
            return true;
        }
        let Some(document) = self.edit_document() else {
            return false;
        };
        let Some(object) = list_objects(&document, page)
            .ok()
            .and_then(|objects| objects.get(selection.object).cloned())
        else {
            return false;
        };
        if object.kind != ObjectKind::TextBlock {
            self.edit.text_editing = false;
            self.status = "Edit PDF: only text objects can be edited in place".to_owned();
            return false;
        }
        let Ok(model) = text_blocks(&document, page) else {
            return false;
        };
        let Some(block) = model
            .blocks
            .iter()
            .find(|block| block.index == selection.object)
        else {
            return false;
        };
        self.edit.edit_text = block.text();
        self.edit.text_editing = true;
        self.edit.edit_text_armed = false;
        self.edit.error = None;
        self.status = "Edit PDF: editing text; choose Apply text".to_owned();
        true
    }

    /// Edit the selected text, or start OCR when the page is a genuine scan.
    ///
    /// A selected text block is reopened through [`Self::begin_text_edit_at`],
    /// so the text-first line hit applies here too. A selected whole-page scan
    /// with no text layer is OCR-ed at its own centre. With **no selection** the
    /// active page's centre is used directly when that page is genuinely
    /// image-only: one Edit text action is enough even on an installed build
    /// whose UIA harness cannot synthesize a canvas click
    /// (blockers/T-0401.md). Text-capable pages, pages with replaceable content
    /// and pages whose geometry is unavailable keep the armed-click fallback.
    pub(crate) fn arm_text_edit(&mut self) {
        self.edit.placing_text = false;
        self.edit.placing_image = None;
        self.edit.error = None;
        if let Some(selection) = self.edit.selection.clone()
            && let Some(document) = self.edit_document()
            && let Ok(objects) = list_objects(&document, selection.page)
        {
            let cx = (selection.rect[0] + selection.rect[2]) * 0.5;
            let cy = (selection.rect[1] + selection.rect[3]) * 0.5;
            if objects
                .get(selection.object)
                .is_some_and(|object| object.kind == ObjectKind::TextBlock)
            {
                if self.begin_text_edit_at(selection.page, cx, cy) {
                    return;
                }
            } else if objects
                .get(selection.object)
                .is_some_and(|object| object.kind == ObjectKind::Image)
            {
                // The whole-page scan is selected and has no text layer: OCR it
                // now and open the editor when the job completes. Any page with
                // text or replaceable content stays untouched.
                match self.auto_ocr_gate(&document, selection.page) {
                    AutoOcrGate::Allowed => {
                        if self.edit.ocr_job.is_none() {
                            self.start_ocr_job(
                                selection.page,
                                OcrMode::Editable,
                                Some((cx, cy)),
                                true,
                            );
                        }
                        return;
                    }
                    AutoOcrGate::HasReplaceableContent => {
                        self.fail(AUTO_OCR_REFUSED_STATUS.to_owned());
                        return;
                    }
                    AutoOcrGate::HasText => {}
                }
            }
        }
        // Nothing selected: a scan still needs no second user action. Use the
        // active tab's current page and its measured centre. A page that already
        // has text, replaceable content, or an unmeasured page must not start
        // OCR here.
        if self.edit.selection.is_none()
            && self.edit.ocr_job.is_none()
            && let Some(document) = self.edit_document()
            && let Some(page) = self.state.active_tab().map(|tab| tab.current_page())
            && let Ok((width, height)) = self.page_extent(page)
        {
            match self.auto_ocr_gate(&document, page) {
                AutoOcrGate::Allowed => {
                    self.start_ocr_job(
                        page,
                        OcrMode::Editable,
                        Some((width * 0.5, height * 0.5)),
                        true,
                    );
                    return;
                }
                AutoOcrGate::HasReplaceableContent => {
                    self.fail(AUTO_OCR_REFUSED_STATUS.to_owned());
                    return;
                }
                AutoOcrGate::HasText => {}
            }
        }
        // BUG-010/TASK-037 item 10: text painted inside a Form XObject is
        // invisible to the run model but visible to the renderer. There is no
        // editable run model to click, so arming "click the text to edit" would
        // name an action that cannot work. Say what is actually true instead.
        let form_xobject_text_only = self
            .edit
            .selection
            .as_ref()
            .map(|selection| selection.page)
            .or_else(|| self.state.active_tab().map(|tab| tab.current_page()))
            .is_some_and(|page| {
                self.edit_document().is_some_and(|document| {
                    !page_has_text(&document, page) && self.page_has_renderer_text(page)
                })
            });
        if form_xobject_text_only {
            self.edit.edit_text_armed = false;
            self.fail(FORM_XOBJECT_TEXT_STATUS.to_owned());
            return;
        }
        self.edit.edit_text_armed = true;
        self.status = "Edit PDF: click the text to edit".to_owned();
    }

    /// Arm the next canvas click to place a new text box.
    pub(crate) fn arm_add_text(&mut self) {
        self.edit.placing_text = true;
        self.edit.placing_image = None;
        self.edit.edit_text_armed = false;
        self.edit.error = None;
        self.status = "Edit PDF: click where the text should go".to_owned();
    }

    /// Replace the selected text block with the inline editor's text.
    ///
    /// The block keeps its font rules and extends toward the page edge, so added
    /// words stay on the line instead of wrapping at the old block width.
    pub(crate) fn apply_edit_text(&mut self) -> Result<(), String> {
        let selection = self
            .edit
            .selection
            .clone()
            .ok_or_else(|| "Select a text object first".to_owned())?;
        let text = self.edit.edit_text.clone();
        if text.trim().is_empty() {
            return Err("Type the replacement text first".to_owned());
        }
        let (id, mut candidate) = self.active_edit_target()?;
        replace_text_block_inline(&mut candidate, selection.page, selection.object, &text)
            .map_err(|error| error.to_string())?;
        self.commit_edit(id, candidate)?;
        self.edit.selection = None;
        self.edit.drag = None;
        self.edit.text_editing = false;
        self.edit.error = None;
        self.status = "Edit PDF: text replaced".to_owned();
        Ok(())
    }

    /// Place `bytes` as an image centred on `(x, y)`.
    pub(crate) fn add_image_at(
        &mut self,
        page: usize,
        x: f32,
        y: f32,
        bytes: Vec<u8>,
        format: ImageFormat,
    ) -> Result<(), String> {
        let (width, height) = self.page_extent(page)?;
        let size = 120.0_f32.min(width).min(height).max(2.0);
        let rect = self
            .clamp_centered_pdf_box(page, x, y, size, size)
            .ok_or_else(|| format!("Page {} is not part of the document", page + 1))?;
        let (id, mut candidate) = self.active_edit_target()?;
        add_image(&mut candidate, page, rect, &bytes, format).map_err(|error| error.to_string())?;
        self.commit_edit(id, candidate)?;
        self.edit.selection = None;
        self.edit.text_editing = false;
        self.edit.error = None;
        self.status = "Edit PDF: added image".to_owned();
        Ok(())
    }

    /// Whether the selected object is an image.
    fn image_is_selected(&self) -> bool {
        let Some(selection) = &self.edit.selection else {
            return false;
        };
        selection.is_image
    }

    /// Put `bytes` in the place of the selected image.
    pub(crate) fn replace_selected_image(
        &mut self,
        bytes: &[u8],
        format: ImageFormat,
    ) -> Result<(), String> {
        let selection = self
            .edit
            .selection
            .clone()
            .filter(|selection| selection.is_image)
            .ok_or_else(|| "Select an image first".to_owned())?;
        let (id, mut candidate) = self.active_edit_target()?;
        let object_id = object_id_at(&candidate, selection.page, selection.object)?;
        replace_object(
            &mut candidate,
            selection.page,
            &object_id,
            ObjectReplacement::Image { bytes, format },
        )
        .map_err(|error| match error {
            ObjectEditError::SharedImageResource { .. } => {
                "This image is used more than once in the document, so it cannot be \
                 replaced on its own. Delete it here and add the new image instead."
                    .to_owned()
            }
            error => error.to_string(),
        })?;
        self.commit_edit(id, candidate)?;
        self.refresh_selection();
        self.edit.error = None;
        self.status = "Edit PDF: replaced the image".to_owned();
        Ok(())
    }

    /// Pick a PNG or JPEG file for the selected image.
    fn choose_replacement_image(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choose the new image")
            .add_filter("Images", &["png", "jpg", "jpeg"])
            .pick_file()
        else {
            return;
        };
        let replaced = load_image_file(&path)
            .and_then(|(bytes, format)| self.replace_selected_image(&bytes, format));
        if let Err(error) = replaced {
            self.edit.error = Some(error);
        }
    }

    /// Pick a PNG or JPEG file and arm it for the next canvas click.
    pub(crate) fn choose_image_file(&mut self) {
        self.edit.edit_text_armed = false;
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choose an image")
            .add_filter("Images", &["png", "jpg", "jpeg"])
            .pick_file()
        else {
            return;
        };
        match load_image_file(&path) {
            Ok((bytes, format)) => {
                self.edit.placing_image = Some((bytes, format));
                self.edit.placing_text = false;
                self.edit.error = None;
                self.status = "Edit PDF: click where the image should go".to_owned();
            }
            Err(error) => self.edit.error = Some(error),
        }
    }

    /// Canvas press/drag/release handling for the active edit tool.
    pub(crate) fn edit_tool_pointer(
        &mut self,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
        pointer: CanvasPointer,
    ) {
        let CanvasPointer {
            hover,
            pressed,
            released,
            double_clicked,
        } = pointer;
        if !self.edit.active {
            return;
        }
        // Clicks on the floating card must not select or clear page objects.
        if let (Some(rect), Some(pos)) = (self.edit.window_rect, hover)
            && rect.contains(pos)
        {
            return;
        }
        let pointer = hover.and_then(|pos| {
            let canvas = screen_to_canvas(pos, origin, self.scroll_x - pad_x, self.scroll_y);
            let (page, x, y_down) = layout.page_point(canvas)?;
            let point = self.page_point_to_pdf(page, x, y_down)?;
            Some((page, point))
        });

        if double_clicked {
            let Some((page, point)) = pointer else {
                return;
            };
            self.begin_text_edit_at(page, point.x, point.y);
            return;
        }

        if pressed {
            let Some((page, point)) = pointer else {
                self.edit.selection = None;
                self.edit.drag = None;
                return;
            };
            if self.edit.edit_text_armed {
                self.begin_text_edit_at(page, point.x, point.y);
                return;
            }
            if let Some((bytes, format)) = self.edit.placing_image.take() {
                if let Err(error) = self.add_image_at(page, point.x, point.y, bytes, format) {
                    self.edit.error = Some(error);
                }
                return;
            }
            if self.edit.placing_text {
                self.edit.placing_text = false;
                if let Err(error) = self.add_text_at(page, point.x, point.y) {
                    self.edit.error = Some(error);
                }
                return;
            }
            if let Some(selection) = self.edit.selection.clone()
                && selection.page == page
                && let Some(rect) = selection.as_rect()
                && let Some(handle) = edit_handle_at(&rect, point)
            {
                self.edit.drag = (!released).then_some(DragMode::Resize(handle));
                self.edit.drag_start = point;
                self.edit.drag_current = point;
                return;
            }
            if self.edit_hit_test(page, point.x, point.y) {
                // A click whose release is in this same frame is over already;
                // a drag left open would follow the bare pointer (BUG-227).
                self.edit.drag = (!released).then_some(DragMode::Move);
                self.edit.drag_start = point;
                self.edit.drag_current = point;
            } else {
                self.edit.drag = None;
            }
            return;
        }

        if let Some((page, point)) = pointer
            && self.edit.drag.is_some()
            && self.edit.selection.as_ref().is_some_and(|s| s.page == page)
        {
            self.edit.drag_current = point;
        }
        if released && let Some(mode) = self.edit.drag.take() {
            self.finish_edit_drag(mode);
        }
    }

    /// Draw the selection rectangle and its four corner handles.
    pub(crate) fn edit_tool_overlay(
        &self,
        painter: &egui::Painter,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
    ) {
        if !self.edit.active {
            return;
        }
        let Some(selection) = &self.edit.selection else {
            return;
        };
        let Some(rect) = self.dragged_rect(selection) else {
            return;
        };
        let Some(screen) = self.page_rect_to_screen(layout, selection.page, &rect, origin, pad_x)
        else {
            return;
        };
        let accent = egui::Color32::from_rgb(0, 122, 204);
        painter.rect_stroke(
            screen,
            0.0,
            egui::Stroke::new(1.5_f32, accent),
            egui::StrokeKind::Outside,
        );
        // An Edit text line hit is drawn as a 1 px inset accent rectangle inside
        // the block outline. It follows an in-progress drag by the same delta as
        // the block; the four corner handles are deliberately unchanged.
        if let Some(line) = selection
            .line_rect
            .and_then(|values| Rect::new(values[0], values[1], values[2], values[3]).ok())
        {
            let dx = rect.x0() - selection.rect[0];
            let dy = rect.y0() - selection.rect[1];
            let shifted = Rect::new(
                line.x0() + dx,
                line.y0() + dy,
                line.x1() + dx,
                line.y1() + dy,
            )
            .ok();
            if let Some(shifted) = shifted
                && let Some(line_screen) =
                    self.page_rect_to_screen(layout, selection.page, &shifted, origin, pad_x)
            {
                let inset = egui::Rect::from_min_max(
                    egui::pos2(line_screen.left() + 1.0, line_screen.top() + 1.0),
                    egui::pos2(line_screen.right() - 1.0, line_screen.bottom() - 1.0),
                );
                if inset.width() > 0.0 && inset.height() > 0.0 {
                    painter.rect_stroke(
                        inset,
                        0.0,
                        egui::Stroke::new(1.0_f32, accent),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        for center in screen_handle_positions(screen) {
            let handle = egui::Rect::from_center_size(center, egui::vec2(7.0, 7.0));
            painter.rect_filled(handle, 0.0, accent);
            painter.rect_stroke(
                handle,
                0.0,
                egui::Stroke::new(1.0_f32, egui::Color32::WHITE),
                egui::StrokeKind::Inside,
            );
        }
    }

    /// Draw the Edit PDF toolbar window.
    ///
    /// Button state is applied directly to the tool; the action is a session
    /// edit already covered by the `EditDocument` command proof and the unit
    /// tests, so this function is allowlisted by the no-dead-controls scanner.
    pub(crate) fn edit_tool_ui(&mut self, ctx: &egui::Context) {
        if !self.edit.active {
            return;
        }
        let mut open = true;
        let mut done = false;
        let mut delete = false;
        let mut edit_text = false;
        let mut add_text = false;
        let mut add_image_file = false;
        let mut replace_image_file = false;
        let image_selected = self.image_is_selected();
        let mut apply_text = false;
        let mut help = false;
        let mut toggle_ocr = false;
        let mut ocr_searchable = false;
        let mut ocr_editable = false;
        let mut ocr_cancel = false;
        let busy = self.edit.ocr_job.is_some();
        let page = super::widgets::page_card_area(ctx);
        let narrow = page.width() < 240.0;
        // The five-button row wraps to two rows only on a narrow page. Reserve
        // the real footer so the wide 800x400 card shows the hint and the
        // Recognize text button whole.
        let footer = if narrow { 98.0 } else { 60.0 };
        // The text editor fills the card, so its bottom edge needs room too.
        let edge = if self.edit.text_editing { 8.0 } else { 0.0 };
        let body_height = super::widgets::card_body_height(page, footer + edge);

        let response = egui::Window::new("Edit PDF")
            .open(&mut open)
            .resizable(true)
            .default_width(440.0_f32.min(super::widgets::card_window_width(page)))
            .max_width(super::widgets::card_window_width(page))
            .max_height(page.height())
            .default_pos(page.min)
            .constrain_to(page)
            .show(ctx, |ui| {
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                // The editor gets its own scroll position, so it opens at the top.
                let body = if self.edit.text_editing {
                    "edit-pdf-text"
                } else {
                    "edit-pdf-body"
                };
                super::widgets::card_scroll(body, body_height).show(ui, |ui| {
                    // BUG-231: the box comes first and scrolls inside, so Apply
                    // text stays in view however long the text is.
                    if self.edit.text_editing {
                        ui.horizontal(|ui| {
                            ui.label("Replace text");
                            if ui.button("Apply text").clicked() {
                                apply_text = true;
                            }
                        });
                        let height = (body_height - 60.0).clamp(24.0, 240.0);
                        let area =
                            super::widgets::card_scroll("edit-pdf-replace", height).animated(false);
                        // The scroll bar of the box stays beside the one of the card.
                        let width = ui.available_width() - 16.0;
                        ui.allocate_ui(egui::vec2(width, height), |ui| {
                            area.show(ui, |ui| {
                                let shown =
                                    crate::ui::shell::widgets::text_area(&mut self.edit.edit_text)
                                        .desired_rows(3)
                                        .desired_width(f32::INFINITY)
                                        .show(ui);
                                if let Some(line) = self.edit.edit_text_row.take() {
                                    // A long line can take several rows.
                                    let mut breaks = 0;
                                    let row = shown.galley.rows.iter().find(|row| {
                                        let found = breaks == line;
                                        breaks += usize::from(row.ends_with_newline);
                                        found
                                    });
                                    if let Some(row) = row {
                                        ui.scroll_to_rect_animation(
                                            row.rect().translate(shown.galley_pos.to_vec2()),
                                            Some(egui::Align::Center),
                                            egui::style::ScrollAnimation::none(),
                                        );
                                    }
                                }
                            });
                        });
                        ui.separator();
                    }
                    ui.label(
                    egui::RichText::new(
                        "Click an object to select it. Double-click text or choose Edit text to \
                         change words. Drag to move, drag a corner to resize, Delete removes it.",
                    )
                    .size(10.0)
                    .weak(),
                );
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(!busy, egui::Button::new("Recognize text"))
                            .clicked()
                        {
                            toggle_ocr = true;
                        }
                        let replace = ui
                            .add_enabled(
                                image_selected && !busy,
                                egui::Button::new("Replace image"),
                            )
                            .on_hover_text("The new image fills the same place on the page")
                            .on_disabled_hover_text("Select an image on the page first");
                        if replace.clicked() {
                            replace_image_file = true;
                        }
                    });
                    if busy {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            let page = self.edit.ocr_job.as_ref().map_or(1, |job| job.page + 1);
                            let phase = self
                                .edit
                                .ocr_job
                                .as_ref()
                                .map_or(OcrPhase::Rendering, OcrJob::phase);
                            ui.label(format!("OCR page {page}: {}...", phase.label()));
                            if ui.button("Cancel").clicked() {
                                ocr_cancel = true;
                            }
                        });
                    }
                    if self.edit.ocr_panel {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(
                                "OCR runs the Windows engine on the selected page at 300 DPI. \
                             Searchable keeps the scan and adds invisible text; editable replaces \
                             the scan with real text you can change.",
                            )
                            .size(10.0)
                            .weak(),
                        );
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(!busy, egui::Button::new("Add searchable text"))
                                .clicked()
                            {
                                ocr_searchable = true;
                            }
                            if ui
                                .add_enabled(!busy, egui::Button::new("Make page editable"))
                                .clicked()
                            {
                                ocr_editable = true;
                            }
                        });
                        if let Some(status) = &self.edit.ocr_status {
                            ui.label(status);
                        }
                    }
                    // A separator and a gap keep the bottom of the short body a
                    // section boundary, so the next field is either whole or
                    // fully below the viewport instead of a half-drawn box.
                    ui.separator();
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Text");
                        ui.add(
                            crate::ui::shell::widgets::text_box(&mut self.edit.draft_text)
                                .hint_text("Text to place")
                                .desired_width(220.0),
                        );
                    });
                    if self.edit.placing_text {
                        ui.label("Click on the page to place the text.");
                    }
                    if self.edit.placing_image.is_some() {
                        ui.label("Click on the page to place the image.");
                    }
                    if let Some(error) = &self.edit.error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    if ui.button("Edit text help").clicked() {
                        help = true;
                    }
                });
                // The selection status is a control-adjacent row, not scrolling
                // reference text: pin it above the action row so a short body
                // cannot cut the line in half.
                let status = self.edit.selection.as_ref().map_or_else(
                    || "No object selected".to_owned(),
                    |selection| {
                        let width = selection.rect[2] - selection.rect[0];
                        let height = selection.rect[3] - selection.rect[1];
                        format!(
                            "Page {}: x {:.1}, y {:.1}, {:.1} x {:.1}. {}",
                            selection.page + 1,
                            selection.rect[0],
                            selection.rect[1],
                            width,
                            height,
                            selection.label
                        )
                    },
                );
                // One line, so the reserved footer height always fits.
                ui.add(egui::Label::new(status).truncate());
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Done").clicked() {
                        done = true;
                    }
                    let delete_button = ui.add_enabled(
                        self.edit.selection.is_some(),
                        egui::Button::new(if narrow { "Del" } else { "Delete" }),
                    );
                    if narrow {
                        super::widgets::accessible_name(&delete_button, "Delete");
                    }
                    if delete_button.clicked() {
                        delete = true;
                    }
                    let edit_text_button = ui.add_enabled(
                        !busy,
                        egui::Button::new(if narrow { "Edit" } else { "Edit text" }),
                    );
                    if narrow {
                        super::widgets::accessible_name(&edit_text_button, "Edit text");
                    }
                    if edit_text_button.clicked() {
                        edit_text = true;
                    }
                    let add_text_button = ui.button(if narrow { "Text" } else { "Add text" });
                    if narrow {
                        super::widgets::accessible_name(&add_text_button, "Add text");
                    }
                    if add_text_button.clicked() {
                        add_text = true;
                    }
                    let add_image_button = ui.button(if narrow { "Img" } else { "Add image" });
                    if narrow {
                        super::widgets::accessible_name(&add_image_button, "Add image");
                    }
                    if add_image_button.clicked() {
                        add_image_file = true;
                    }
                });
            });
        if let Some(response) = response {
            self.edit.window_rect = Some(response.response.rect);
        }

        if edit_text {
            self.arm_text_edit();
        }
        if help {
            // Help opens above this card; the armed tool is unchanged.
            self.open_help_topic(HelpTopic::EditText);
        }
        if add_text {
            self.arm_add_text();
        }
        if add_image_file {
            self.choose_image_file();
        }
        if replace_image_file {
            self.choose_replacement_image();
        }
        if toggle_ocr {
            self.edit.ocr_panel = !self.edit.ocr_panel;
            self.edit.ocr_status = None;
        }
        if ocr_searchable || ocr_editable {
            let page = self
                .edit
                .selection
                .as_ref()
                .map(|selection| selection.page)
                .or_else(|| self.state.active_tab().map(|tab| tab.current_page()))
                .unwrap_or(0);
            let target = self.edit.selection.as_ref().map(|selection| {
                (
                    (selection.rect[0] + selection.rect[2]) * 0.5,
                    (selection.rect[1] + selection.rect[3]) * 0.5,
                )
            });
            let mode = if ocr_searchable {
                OcrMode::Searchable
            } else {
                OcrMode::Editable
            };
            self.start_ocr_job(page, mode, target, false);
        }
        if ocr_cancel {
            self.dispatch(AppCommand::CancelOcr, None);
        }
        if apply_text && let Err(error) = self.apply_edit_text() {
            self.edit.error = Some(error);
        }
        if delete && let Err(error) = self.delete_selection() {
            self.edit.error = Some(error);
        }
        if !open || done {
            self.deactivate_edit_tool();
        }
        // BUG-003 liveness: the OCR worker posts its result through a channel,
        // so nothing wakes egui when it finishes. Arm a bounded repaint while a
        // job is running so `poll_ocr` on the next frame applies the result
        // without waiting for unrelated input. Placed after the button actions
        // so the frame that starts a job also schedules this repaint, and the
        // frame where `poll_ocr` clears the job stops requesting it.
        if self.edit.ocr_job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// The active document cloned for a library mutation.
    fn active_edit_target(&self) -> Result<(TabId, Document), String> {
        let Some(id) = self.state.active_tab_id() else {
            return Err("Open a document to edit".to_owned());
        };
        if self.read_only_tabs.contains(&id) {
            return Err("The document permissions do not allow changes".to_owned());
        }
        let Some(session) = self.sessions.get(&id) else {
            return Err("The document has no open session".to_owned());
        };
        if let Some(report) = session.decryption_report()
            && !report.permissions.allows(Permission::MODIFY)
        {
            return Err("The document permissions do not allow changes".to_owned());
        }
        Ok((id, session.document().clone()))
    }

    /// Start one bounded OCR job for `page`.
    ///
    /// No I/O happens on the UI thread: the worker rasterizes and runs the
    /// sidecar while this method only snapshots the session identity used to
    /// reject a stale result when the job completes.
    fn start_ocr_job(
        &mut self,
        page: usize,
        mode: OcrMode,
        target: Option<(f32, f32)>,
        auto: bool,
    ) -> bool {
        if self.edit.ocr_job.is_some() {
            return false;
        }
        let Ok((id, document)) = self.active_edit_target() else {
            self.edit.error = None;
            self.edit.ocr_failed = true;
            self.edit.ocr_status = Some("Open a document to recognize text".to_owned());
            self.status = "Open a document to recognize text".to_owned();
            return false;
        };
        self.edit.ocr_failed = false;
        let identity = self.sessions.get(&id).map(ocr_identity).unwrap_or((0, 0));
        self.edit.placing_text = false;
        self.edit.placing_image = None;
        self.edit.edit_text_armed = false;
        self.edit.ocr_panel = true;
        self.edit.ocr_status = Some(format!("OCR page {}: Rendering...", page + 1));
        self.edit.error = None;
        self.status = if auto {
            format!("No text on page {}; recognizing...", page + 1)
        } else {
            format!("Recognizing page {}...", page + 1)
        };
        self.edit.ocr_job = Some(start_page_ocr(
            document, page, mode, id, target, identity.0, identity.1,
        ));
        true
    }

    /// The tab a running OCR job belongs to, if any.
    pub(crate) fn edit_ocr_tab(&self) -> Option<TabId> {
        self.edit.ocr_job.as_ref().map(|job| job.tab)
    }

    /// Cancel a job bound to the active tab before that tab closes.
    pub(crate) fn cancel_ocr_for_active_tab(&mut self) {
        if self.edit_ocr_tab() == self.state.active_tab_id() {
            self.cancel_ocr();
        }
    }

    /// Cancel before stepping to another tab; a stepped-to tab is never the
    /// job's tab in a one-active-tab shell.
    pub(crate) fn cancel_ocr_if_tab_changes(&mut self) {
        self.cancel_ocr();
    }

    /// Stop the running OCR job, if any, without touching the document.
    ///
    /// Safe to call with no job: the status still reports the no-op so the
    /// `cancel-ocr` command has an observable effect in headless tests.
    ///
    /// This deliberately does **not** join the worker: the **Cancel** button and
    /// tab close must stay responsive. It flips both tokens and drops the job,
    /// so there is a residual window of up to one 50 ms sidecar tick in which
    /// that detached worker is still dying. An OS window close arriving in that
    /// tiny interval cannot join it, because the app no longer owns the job.
    pub(crate) fn cancel_ocr(&mut self) {
        let Some(job) = self.edit.ocr_job.take() else {
            self.edit.ocr_status = Some("No OCR job is running".to_owned());
            self.status = "No OCR job is running".to_owned();
            return;
        };
        job.cancel();
        self.edit.ocr_status = Some("OCR canceled".to_owned());
        self.status = "OCR canceled".to_owned();
    }

    /// Cancel the running job and wait, bounded by `timeout`, for its worker to
    /// finish before the viewer exits.
    ///
    /// The **Cancel** button and tab close use [`Self::cancel_ocr`], which only
    /// flips flags. The window-close path must also kill the sidecar and remove
    /// its private work directory: on Windows `std::process::exit(0)` runs
    /// immediately after the close resolves, so a flag alone cannot stop the
    /// child. Returns `false` when the worker is still running at `timeout`;
    /// the close path still exits, which is the documented bound.
    ///
    /// Only a job still owned by the app can be joined. If [`Self::cancel_ocr`]
    /// already took and dropped it (Cancel button or tab close), the detached
    /// worker needs up to one 50 ms sidecar tick to die and a close in that
    /// residual window cannot wait for it. This is accepted to keep Cancel
    /// non-blocking; cleanup is idempotent and the OS reclaims any survivor
    /// when the process exits.
    /// Install a test job whose worker ignores cancellation for `hold`.
    #[cfg(test)]
    pub(crate) fn install_blocking_ocr_for_test(
        &mut self,
        hold: std::time::Duration,
        started: std::sync::mpsc::Sender<()>,
    ) {
        self.edit.ocr_job = Some(super::ocr::blocking_job_for_test(hold, started));
    }

    pub(crate) fn cancel_ocr_and_wait(&mut self, timeout: Duration) -> bool {
        let Some(job) = self.edit.ocr_job.take() else {
            self.edit.ocr_status = Some("No OCR job is running".to_owned());
            self.status = "No OCR job is running".to_owned();
            return true;
        };
        let finished = job.cancel_and_wait(timeout);
        let message = if finished {
            "OCR canceled".to_owned()
        } else {
            "OCR canceled; the engine did not stop before the close deadline".to_owned()
        };
        self.edit.ocr_status = Some(message.clone());
        self.status = message;
        finished
    }

    /// Consume at most one completed OCR job per frame, never blocking.
    ///
    /// Called before the shell draws the status line and Edit PDF card so both
    /// display the same result on the completion frame. A result is discarded when
    /// its tab is gone or the session changed while the job was running.
    pub(crate) fn poll_ocr(&mut self) {
        let Some(job) = self.edit.ocr_job.take() else {
            return;
        };
        if self.state.active_tab_id() != Some(job.tab) || !self.sessions.contains_key(&job.tab) {
            job.cancel();
            self.edit.ocr_status = Some("OCR discarded: the tab was closed".to_owned());
            self.status = "OCR discarded: the tab was closed".to_owned();
            return;
        }
        match job.receiver.try_recv() {
            Ok(Ok(recognized)) => {
                // The worker has already dropped its sender, but cancelling here
                // guarantees the render token and sidecar wait loop are stopped
                // on every arm that drops the job, including this success arm's
                // early returns (not editable, apply/commit failure).
                job.cancel();
                let identity = self.sessions.get(&job.tab).map(ocr_identity);
                if identity != Some((job.expected_revision, job.expected_bytes)) {
                    job.cancel();
                    let message = "OCR discarded: the document changed while OCR was running";
                    self.edit.ocr_status = Some(message.to_owned());
                    self.status = message.to_owned();
                    return;
                }
                job.set_phase(OcrPhase::Applying);
                let Ok((id, mut candidate)) = self.active_edit_target() else {
                    self.edit.error = None;
                    self.edit.ocr_failed = true;
                    self.edit.ocr_status =
                        Some("OCR failed: the document is not editable".to_owned());
                    self.fail(self.edit.ocr_status.clone().unwrap_or_default());
                    return;
                };
                let words = match super::ocr::apply_words(
                    &mut candidate,
                    job.page,
                    &recognized,
                    job.mode,
                ) {
                    Ok(words) => words,
                    Err(error) => {
                        self.edit.error = None;
                        self.edit.ocr_failed = true;
                        self.edit.ocr_status = Some(format!("OCR failed: {error}"));
                        self.fail(self.edit.ocr_status.clone().unwrap_or_default());
                        return;
                    }
                };
                if let Err(error) = self.commit_edit(id, candidate) {
                    self.edit.error = None;
                    self.edit.ocr_failed = true;
                    self.edit.ocr_status = Some(format!("OCR failed: {error}"));
                    self.fail(self.edit.ocr_status.clone().unwrap_or_default());
                    return;
                }
                self.edit.selection = None;
                self.edit.drag = None;
                self.edit.ocr_failed = false;
                let message = format!(
                    "{words} words on page {}: {}",
                    job.page + 1,
                    job.mode.label()
                );
                self.edit.ocr_status = Some(message.clone());
                self.status = message;
                // The line-specific editor status is set last so it survives as
                // the visible status after a successful editable job.
                if job.mode == OcrMode::Editable
                    && let Some((x, y)) = job.target
                {
                    self.open_ocr_line_editor(job.page, Point::new(x, y));
                }
            }
            #[cfg(feature = "pdfium")]
            Ok(Err(OcrError::Cancelled)) => {
                job.cancel();
                self.edit.ocr_status = Some("OCR canceled".to_owned());
                self.status = "OCR canceled".to_owned();
            }
            #[cfg(feature = "pdfium")]
            Ok(Err(OcrError::Timeout)) => {
                job.cancel();
                self.edit.error = None;
                self.edit.ocr_failed = true;
                self.edit.ocr_status =
                    Some("OCR timed out after 120 seconds; try Recognize text again".to_owned());
                self.fail(self.edit.ocr_status.clone().unwrap_or_default());
            }
            Ok(Err(OcrError::Failed(message))) => {
                job.cancel();
                self.edit.error = None;
                self.edit.ocr_failed = true;
                self.edit.ocr_status = Some(format!("OCR failed: {message}"));
                self.fail(self.edit.ocr_status.clone().unwrap_or_default());
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.edit.ocr_status = Some(format!(
                    "OCR page {}: {}...",
                    job.page + 1,
                    job.phase().label()
                ));
                self.status = self.edit.ocr_status.clone().unwrap_or_default();
                self.edit.ocr_job = Some(job);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // A lost sender is indistinguishable from a worker that died
                // mid-sidecar: stop its render token and wait loop before the
                // job is dropped, or the PowerShell child can outlive the UI.
                job.cancel();
                self.edit.error = None;
                self.edit.ocr_failed = true;
                self.edit.ocr_status =
                    Some("OCR failed: the worker stopped unexpectedly".to_owned());
                self.fail(self.edit.ocr_status.clone().unwrap_or_default());
            }
        }
    }

    /// Open the inline editor on the recognized line closest to `point`.
    fn open_ocr_line_editor(&mut self, page: usize, point: Point) {
        let Some(document) = self.edit_document() else {
            return;
        };
        let Some(hit) = nearest_line_hit(&document, page, point) else {
            return;
        };
        self.edit.edit_text = hit.block_text.clone();
        self.edit.edit_text_row = Some(hit.line_index);
        self.edit.selection = Some(selection_from_line_hit(page, &hit));
        self.edit.text_editing = true;
        self.edit.edit_text_armed = false;
        self.status = format!(
            "Edit PDF: editing text line {}; choose Apply text",
            hit.line_index + 1
        );
    }

    /// The active document, read-only, for hit testing.
    fn edit_document(&self) -> Option<Document> {
        let id = self.state.active_tab_id()?;
        self.sessions
            .get(&id)
            .map(|session| session.document().clone())
    }

    /// Commit a mutated clone as one undoable session edit.
    fn commit_edit(&mut self, id: TabId, candidate: Document) -> Result<(), String> {
        let result = self
            .sessions
            .get_mut(&id)
            .ok_or_else(|| "The document has no open session".to_owned())?
            .edit(|document| {
                *document = candidate;
                Ok(())
            });
        match result {
            Ok(()) => {
                self.after_session_edit(id);
                Ok(())
            }
            Err(error) => Err(error.to_string()),
        }
    }

    /// Refresh the cached selection rectangle after a successful edit.
    fn refresh_selection(&mut self) {
        let Some(selection) = self.edit.selection.clone() else {
            return;
        };
        let Some(document) = self.edit_document() else {
            return;
        };
        let Ok(objects) = list_objects(&document, selection.page) else {
            return;
        };
        if let Some(object) = objects.get(selection.object)
            && let Some(current) = &mut self.edit.selection
        {
            *current = selection_from(object, selection.object);
        }
    }

    /// Apply an in-progress drag once the pointer is released.
    fn finish_edit_drag(&mut self, mode: DragMode) {
        let Some(selection) = self.edit.selection.clone() else {
            return;
        };
        let outcome = match mode {
            DragMode::Move => {
                let dx = self.edit.drag_current.x - self.edit.drag_start.x;
                let dy = self.edit.drag_current.y - self.edit.drag_start.y;
                if dx.abs() < 0.01 && dy.abs() < 0.01 {
                    return;
                }
                self.move_selection_to(
                    selection.page,
                    selection.rect[0] + dx,
                    selection.rect[1] + dy,
                )
            }
            DragMode::Resize(handle) => {
                self.resize_selection(handle, self.edit.drag_current.x, self.edit.drag_current.y)
            }
        };
        if let Err(error) = outcome {
            self.edit.error = Some(error);
        }
    }

    /// Selection rectangle adjusted by the in-progress drag, in PDF points.
    fn dragged_rect(&self, selection: &EditSelection) -> Option<Rect> {
        let rect = selection.as_rect()?;
        let Some(mode) = self.edit.drag else {
            return Some(rect);
        };
        match mode {
            DragMode::Move => {
                let dx = self.edit.drag_current.x - self.edit.drag_start.x;
                let dy = self.edit.drag_current.y - self.edit.drag_start.y;
                Rect::new(
                    rect.x0() + dx,
                    rect.y0() + dy,
                    rect.x1() + dx,
                    rect.y1() + dy,
                )
                .ok()
            }
            DragMode::Resize(handle) => resized_rect(handle, &rect, self.edit.drag_current),
        }
    }

    /// Map a PDF-space rectangle on `page` to an on-screen rectangle.
    fn page_rect_to_screen(
        &self,
        layout: &CanvasLayout,
        page: usize,
        rect: &Rect,
        origin: egui::Pos2,
        pad_x: f32,
    ) -> Option<egui::Rect> {
        // The object rect is in PDF user space; the canvas lays pages out in
        // page-local top-left coordinates. Go through the same CropBox and
        // intrinsic-`/Rotate` frame as comments and signatures instead of
        // subtracting a raw page height.
        let local = self.page_pdf_rect_to_local(page, *rect)?;
        let mapped = layout.page_rect_to_canvas(page, local)?;
        Some(egui::Rect::from_min_size(
            egui::pos2(
                origin.x + mapped.x - self.scroll_x + pad_x,
                origin.y + mapped.y - self.scroll_y,
            ),
            egui::vec2(mapped.width, mapped.height),
        ))
    }

    /// Convert a top-left-origin page point into PDF coordinates (y up).
    fn page_point_to_pdf(&self, page: usize, x: f32, y_down: f32) -> Option<Point> {
        self.page_local_to_pdf(page, x, y_down)
    }

    /// Clamp a `width` x `height` PDF box anchored at `(x, y)` to the visible
    /// page.
    ///
    /// The clamp runs in the page-local frame (CropBox origin and intrinsic
    /// `/Rotate` included), so a click near the edge of a cropped page still
    /// places content inside the visible area instead of at a raw `0..height`
    /// edge that may lie outside the CropBox.
    fn clamp_pdf_box(&self, page: usize, x: f32, y: f32, width: f32, height: f32) -> Option<Rect> {
        let (local_x, local_y) = self.page_pdf_to_local(page, Point::new(x, y))?;
        self.clamp_local_box(page, local_x, local_y, width, height)
    }

    /// Clamp a `width` x `height` PDF box centred on `(x, y)` to the visible
    /// page, preserving the centre in the page-local frame.
    fn clamp_centered_pdf_box(
        &self,
        page: usize,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) -> Option<Rect> {
        let (local_x, local_y) = self.page_pdf_to_local(page, Point::new(x, y))?;
        self.clamp_local_box(
            page,
            local_x - width * 0.5,
            local_y - height * 0.5,
            width,
            height,
        )
    }

    /// Clamp a page-local box whose lower-left corner is `(local_x, local_y)`.
    fn clamp_local_box(
        &self,
        page: usize,
        local_x: f32,
        local_y: f32,
        width: f32,
        height: f32,
    ) -> Option<Rect> {
        let frame = self.page_display_frame(page)?;
        let (local_width, local_height) = self.page_extent(page).ok()?;
        let width = width.clamp(0.0, local_width);
        let height = height.clamp(0.0, local_height);
        let x0 = local_x.clamp(0.0, (local_width - width).max(0.0));
        let y0 = local_y.clamp(0.0, (local_height - height).max(0.0));
        frame.local_rect_to_pdf(CanvasRect::new(x0, y0, width, height))
    }

    /// Intrinsic page width and height in points.
    fn page_extent(&self, page: usize) -> Result<(f32, f32), String> {
        self.page_sizes
            .get(page)
            .map(|size| (size.width_pt, size.height_pt))
            .ok_or_else(|| format!("Page {} is not part of the document", page + 1))
    }
}

/// Build a selection entry from a listed object.
fn selection_from(object: &PageObject, index: usize) -> EditSelection {
    EditSelection {
        page: object.page,
        object: index,
        rect: rect_array(&object.rect),
        line: None,
        line_rect: None,
        block_text: None,
        label: match object.kind {
            ObjectKind::TextBlock if !object.text_preview.is_empty() => {
                format!("Text \"{}\"", object.text_preview)
            }
            ObjectKind::TextBlock => "Text block".to_owned(),
            ObjectKind::Image => "Image".to_owned(),
        },
        is_image: object.kind == ObjectKind::Image,
    }
}

/// The OCR identity of a session: its monotonic revision id and byte length.
///
/// BUG-130: the first component used to be
/// [`DocumentSession::revision_count`], the undo depth, which a whole-file
/// rewrite resets to an older value. A rewrite that kept the byte length could
/// then match the key an earlier job captured, and the stale OCR result was
/// applied. [`DocumentSession::revision_id`] only grows, so it can never match
/// an earlier document state again.
///
/// [`OcrJob`] stores the identity in two `usize` fields. On a 32-bit target the
/// id saturates at `usize::MAX` after more than four billion revisions in one
/// session; the byte length stays as a second guard.
fn ocr_identity(session: &DocumentSession) -> (usize, usize) {
    (
        usize::try_from(session.revision_id()).unwrap_or(usize::MAX),
        session.bytes().len(),
    )
}

/// Whether `page` already has an editable text layer in its own `/Contents`.
///
/// Uses the same text model as text-first hit testing, so a real text page and
/// a page with a previous searchable/editable OCR layer both return `true`.
///
/// This is deliberately only the run model: text drawn by a Form XObject, or by
/// a font whose metrics cannot be loaded, is invisible here. Automatic editable
/// OCR therefore also consults the renderer's text layer and the content-stream
/// gate in [`PdfxiApp::auto_ocr_gate`]; this function alone must never be used
/// to decide that a page is a scan.
pub(crate) fn page_has_text(document: &Document, page: usize) -> bool {
    text_blocks(document, page).is_ok_and(|model| !model.blocks.is_empty())
}

/// Whether an extracted page has any visible text.
///
/// Whitespace-only spans do not count: a scan can produce a single space or a
/// stray glyph, and that must not make the page look editable.
#[cfg(feature = "pdfium")]
fn page_spans_have_text(page: &crate::OwnedTextPage) -> bool {
    page.spans().iter().any(|span| !span.text.trim().is_empty())
}

/// Content-stream operators that mean the page paints something an editable OCR
/// layer would discard.
///
/// `pdfxi_edit::content_edit::apply_ocr_text_layer` in
/// [`pdfxi_edit::OcrLayerMode::Editable`] mode replaces the page's whole
/// `/Contents` with a white background plus the recognized text, so any of
/// these operators owns pixels that would be erased:
///
/// - `Tj`, `TJ`, `'`, `"` — text drawn by the original font;
/// - `f`, `F`, `f*`, `S`, `s`, `B`, `B*`, `b`, `b*` — filled or stroked paths,
///   such as a vector highlight, rule or table line;
/// - `sh` — a shading pattern.
const REPLACEABLE_CONTENT_OPERATORS: [&str; 14] = [
    "Tj", "TJ", "'", "\"", "f", "F", "f*", "S", "s", "B", "B*", "b", "b*", "sh",
];

/// Largest decoded page `/Contents` the automatic-OCR gate will scan.
///
/// A larger stream is treated as uninspectable and refuses automatic OCR.
/// Automatic OCR is a convenience, so this can be conservative; the explicit
/// **Make page editable** control is not gated by it.
const MAX_CONTENT_SCAN_BYTES: usize = 64 * 1024 * 1024;

/// Largest number of lexical tokens the automatic-OCR gate will scan.
///
/// This bounds CPU use on a hostile or pathological content stream, so the
/// gate cannot stall the UI thread. Exceeding it fails closed.
const MAX_CONTENT_SCAN_TOKENS: usize = 1_000_000;

/// Status shown when automatic editable OCR is refused on a page that is not
/// genuinely image-only.
///
/// The explicit **Recognize text** section is the only destructive path, so the
/// status names the visible control the user has to expand and the button
/// inside it, and warns that the page content is replaced. A page with a real
/// text layer never reaches this status: normal text editing handles it.
pub(crate) const AUTO_OCR_REFUSED_STATUS: &str = "This page has text or vector content that OCR \
     would replace. Expand Recognize text and choose Make page editable (this replaces the page \
     content).";

/// Status shown when the page's only text is painted inside a Form XObject.
///
/// The run model only reads the page's own `/Contents`, so a page whose text
/// lives in a form looks like a scan to it; the renderer's text layer catches
/// the form text. That text has no editable run model, so "click the text to
/// edit" is wrong: the click cannot open an in-place editor. The explicit
/// **Recognize text** path is the only way to replace the page content.
pub(crate) const FORM_XOBJECT_TEXT_STATUS: &str = "Edit PDF: this page's text is inside a form and \
     cannot be edited in place. Use Recognize text and Make page editable to replace the page \
     content.";

/// Why automatic editable OCR is allowed or refused.
///
/// See [`PdfxiApp::auto_ocr_gate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AutoOcrGate {
    /// Every check says the page is genuinely image-only.
    Allowed,
    /// The page already has a text layer, so normal text editing applies.
    HasText,
    /// The page paints text, paths or shading that an editable OCR layer would
    /// erase, so automatic OCR must not run.
    HasReplaceableContent,
}

/// Whether `page` paints only image XObjects.
///
/// This is the non-destructive half of the automatic-OCR gate. The function
/// decodes the page's `/Contents` through [`Document::page_content`] and walks
/// the tokens, allowing only operators that leave no text or vector art behind:
///
/// - `Do` is allowed when it names an XObject whose `/Subtype` is `Image`.
///   `Do` on a Form XObject, a missing XObject or a name that cannot be resolved
///   is refused: a form can paint anything, including text.
/// - Any inline image (`BI`) is refused. Its binary payload can contain
///   arbitrary bytes that look like operators, and a stream that omits `ID` or
///   terminates the data with `~>EI` / `>EI` has no reliable boundary to skip.
///   A page that paints only image XObjects still passes; an inline-image page
///   must use the explicit **Make page editable** control.
/// - [`REPLACEABLE_CONTENT_OPERATORS`] and any other non-image painting are
///   refused.
///
/// The walk is bounded: the raw `/Contents` streams are measured before
/// decoding, and a stream (or their total) above [`MAX_CONTENT_SCAN_BYTES`]
/// returns `false` without decoding. The decoded bytes are checked against the
/// same budget and more than [`MAX_CONTENT_SCAN_TOKENS`] tokens also returns
/// `false`, so a hostile stream cannot stall the UI thread. The core reader
/// additionally caps its own decode at `pdfxi_core::filter::DEFAULT_DECODE_CAP`
/// (64 MiB), so a compressed stream that expands past that cap is rejected by
/// [`Document::page_content`] and the gate fails closed.
///
/// A page whose content cannot be read or decoded returns `false`: the caller
/// must not destroy content it could not inspect. An empty content stream has
/// nothing to lose and returns `true`.
///
/// # Threading and budget (accepted)
///
/// The scan runs synchronously on the UI thread. That is an accepted trade-off,
/// not an oversight: the raw streams are measured before decoding, the decoded
/// work is bounded to [`MAX_CONTENT_SCAN_BYTES`] bytes and
/// [`MAX_CONTENT_SCAN_TOKENS`] lexical tokens, performs no I/O or rendering, and
/// fails closed at either bound. A hostile stream therefore cannot stall a
/// frame beyond that fixed budget, so no worker thread or job handle is needed
/// for this convenience gate.
pub(crate) fn page_content_paints_only_images(document: &Document, page: usize) -> bool {
    page_content_paints_only_images_with_budget(document, page, MAX_CONTENT_SCAN_BYTES)
}

/// The same gate with an explicit decoded-byte budget.
///
/// The public entry point passes [`MAX_CONTENT_SCAN_BYTES`]. The budget is a
/// parameter so the tests can prove the raw-stream guard runs before decoding
/// without writing a 64 MiB fixture.
fn page_content_paints_only_images_with_budget(
    document: &Document,
    page: usize,
    budget: usize,
) -> bool {
    // Check the raw `/Contents` length before decoding. A stream above the
    // budget fails closed here instead of after the core reader has inflated
    // it; the core reader also caps its own decode at
    // `pdfxi_core::filter::DEFAULT_DECODE_CAP`, so a compressed stream that
    // expands past the cap is rejected and the gate returns `false` too.
    if !raw_content_within_scan_budget(document, page, budget) {
        return false;
    }
    let Ok(content) = document.page_content(page) else {
        return false;
    };
    let resources = page_resource_dictionary(document, page);
    content_draws_only_images(document, resources.as_ref(), &content, budget)
}

/// Whether every raw `/Contents` stream and their total fit `budget` bytes.
///
/// This runs before [`Document::page_content`] decodes the streams. A missing
/// page, an entry that is not a stream, an individual stream above the budget
/// or a total above it all return `false`, so the caller fails closed without
/// decoding an oversized stream.
fn raw_content_within_scan_budget(document: &Document, page: usize, budget: usize) -> bool {
    let Ok(metadata) = document.page(page) else {
        return false;
    };
    let mut total = 0usize;
    for id in &metadata.contents {
        let Ok(object) = document.object(*id) else {
            return false;
        };
        let Object::Stream { data, .. } = &object else {
            return false;
        };
        if data.len() > budget {
            return false;
        }
        total = match total.checked_add(data.len()) {
            Some(total) if total <= budget => total,
            _ => return false,
        };
    }
    true
}

/// The page's `/Resources` dictionary, resolving an indirect entry and falling
/// back to the inherited reference recorded by the page tree.
fn page_resource_dictionary(document: &Document, page: usize) -> Option<Dictionary> {
    let page_metadata = document.page(page).ok()?;
    let page_dictionary = document.object(page_metadata.id).ok()?;
    let page_dictionary = page_dictionary.as_dictionary()?;
    let resources = match page_dictionary.get("Resources") {
        Some(Object::Reference(id)) => document.object(*id).ok()?,
        Some(value) => value.clone(),
        None => document.object(page_metadata.resources?).ok()?,
    };
    resources.as_dictionary().cloned()
}

/// Whether the `Do` operand `name` names an image XObject in `resources`.
///
/// A Form XObject, an unresolvable reference and a missing `/Subtype` all
/// return `false`; the caller treats that as "not provably an image" and
/// refuses automatic OCR.
fn xobject_is_an_image(document: &Document, resources: &Dictionary, name: &str) -> bool {
    with_xobject_dictionary(document, resources, |xobjects| {
        xobjects
            .get(name)
            .is_some_and(|xobject| xobject_entry_is_image(document, xobject))
    })
    .unwrap_or(false)
}

/// Run `read` with the page's `/XObject` dictionary, resolving a reference.
///
/// The dictionary is borrowed rather than cloned, so a resource entry that is a
/// stream (malformed, but a PDF may contain one) cannot copy its payload here.
fn with_xobject_dictionary<R>(
    document: &Document,
    resources: &Dictionary,
    read: impl FnOnce(&Dictionary) -> R,
) -> Option<R> {
    match resources.get("XObject") {
        Some(Object::Reference(id)) => {
            let object = document.object(*id).ok()?;
            object.as_dictionary().map(read)
        }
        Some(object) => object.as_dictionary().map(read),
        None => None,
    }
}

/// Whether one `/XObject` entry names an image XObject.
///
/// An indirect entry is resolved and only its `/Subtype` is read; no stream
/// object is cloned. A Form XObject, an unresolvable reference and a missing
/// `/Subtype` all return `false`.
fn xobject_entry_is_image(document: &Document, xobject: &Object) -> bool {
    let subtype_is_image = |object: &Object| {
        object
            .as_dictionary()
            .and_then(|dictionary| dictionary.get("Subtype"))
            .and_then(Object::as_name)
            == Some("Image")
    };
    match xobject {
        Object::Reference(id) => document
            .object(*id)
            .ok()
            .is_some_and(|resolved| subtype_is_image(&resolved)),
        direct => subtype_is_image(direct),
    }
}

/// One lexical token from a page content stream.
enum ContentToken {
    /// A name operand without its leading slash.
    Name(String),
    /// A bare keyword; the caller decides whether it is an operator.
    Keyword(String),
    /// Any other operand: a string, a dictionary or an array delimiter.
    Other,
}

/// Walk `content`, returning `false` as soon as it paints replaceable content.
fn content_draws_only_images(
    document: &Document,
    resources: Option<&Dictionary>,
    content: &[u8],
    budget: usize,
) -> bool {
    if content.len() > budget {
        return false;
    }
    let mut cursor = 0usize;
    let mut scanned_tokens = 0usize;
    let mut last_name: Option<String> = None;
    while let Some(token) = next_content_token(content, &mut cursor) {
        scanned_tokens += 1;
        if scanned_tokens > MAX_CONTENT_SCAN_TOKENS {
            return false;
        }
        match token {
            ContentToken::Name(name) => {
                last_name = Some(name);
            }
            ContentToken::Keyword(keyword) => {
                if REPLACEABLE_CONTENT_OPERATORS.contains(&keyword.as_str()) {
                    return false;
                }
                match keyword.as_str() {
                    // An inline image cannot be skipped reliably: its payload
                    // may contain operator look-alikes and `ID`/`EI` may be
                    // missing or unterminated. Refusing is the only safe gate.
                    "BI" => return false,
                    "Do" => {
                        let Some(name) = last_name.take() else {
                            return false;
                        };
                        let Some(resources) = resources else {
                            return false;
                        };
                        if !xobject_is_an_image(document, resources, &name) {
                            return false;
                        }
                    }
                    _ => last_name = None,
                }
            }
            ContentToken::Other => last_name = None,
        }
    }
    true
}

/// Read the next token from a content stream, or `None` at the end.
fn next_content_token(content: &[u8], cursor: &mut usize) -> Option<ContentToken> {
    while *cursor < content.len() {
        let byte = content[*cursor];
        match byte {
            b'%' => skip_comment(content, cursor),
            b'(' => {
                skip_literal_string(content, cursor);
                return Some(ContentToken::Other);
            }
            b'<' if content.get(*cursor + 1) == Some(&b'<') => {
                skip_dictionary(content, cursor);
                return Some(ContentToken::Other);
            }
            b'<' => {
                *cursor += 1;
                while *cursor < content.len() && content[*cursor] != b'>' {
                    *cursor += 1;
                }
                *cursor = (*cursor + 1).min(content.len());
                return Some(ContentToken::Other);
            }
            b'/' => return Some(ContentToken::Name(read_name(content, cursor))),
            b'\'' => {
                *cursor += 1;
                return Some(ContentToken::Keyword("'".to_owned()));
            }
            b'"' => {
                *cursor += 1;
                return Some(ContentToken::Keyword("\"".to_owned()));
            }
            _ if is_content_whitespace(byte) => *cursor += 1,
            _ => {
                let start = *cursor;
                while *cursor < content.len() && !is_content_delimiter(content[*cursor]) {
                    *cursor += 1;
                }
                if *cursor == start {
                    // An unexpected byte that is not a normal token; always
                    // advance so the scan cannot loop forever.
                    *cursor += 1;
                    return Some(ContentToken::Other);
                }
                return Some(ContentToken::Keyword(
                    String::from_utf8_lossy(&content[start..*cursor]).into_owned(),
                ));
            }
        }
    }
    None
}

/// Advance past a `%` comment up to the end of its line.
fn skip_comment(content: &[u8], cursor: &mut usize) {
    while *cursor < content.len() && content[*cursor] != b'\r' && content[*cursor] != b'\n' {
        *cursor += 1;
    }
}

/// Advance past a literal `( … )` string, honouring escapes and nesting.
fn skip_literal_string(content: &[u8], cursor: &mut usize) {
    let mut depth = 0usize;
    *cursor += 1;
    while *cursor < content.len() {
        let byte = content[*cursor];
        *cursor += 1;
        match byte {
            b'\\' => {
                if *cursor < content.len() {
                    *cursor += 1;
                }
            }
            b'(' => depth += 1,
            b')' if depth == 0 => return,
            b')' => depth -= 1,
            _ => {}
        }
    }
}

/// Advance past a `<< … >>` dictionary, honouring literal strings.
fn skip_dictionary(content: &[u8], cursor: &mut usize) {
    let mut depth = 0usize;
    while *cursor < content.len() {
        match content[*cursor] {
            b'<' if content.get(*cursor + 1) == Some(&b'<') => {
                depth += 1;
                *cursor += 2;
            }
            b'>' if content.get(*cursor + 1) == Some(&b'>') => {
                *cursor += 2;
                if depth <= 1 {
                    return;
                }
                depth -= 1;
            }
            b'(' => skip_literal_string(content, cursor),
            _ => *cursor += 1,
        }
    }
}

/// Read a `/Name` token, decoding `#xx` escapes.
fn read_name(content: &[u8], cursor: &mut usize) -> String {
    *cursor += 1;
    let mut name = Vec::new();
    while *cursor < content.len() && !is_content_delimiter(content[*cursor]) {
        if content[*cursor] == b'#'
            && let (Some(high), Some(low)) = (
                content.get(*cursor + 1).copied().and_then(hex_digit),
                content.get(*cursor + 2).copied().and_then(hex_digit),
            )
        {
            name.push(high * 16 + low);
            *cursor += 3;
            continue;
        }
        name.push(content[*cursor]);
        *cursor += 1;
    }
    String::from_utf8_lossy(&name).into_owned()
}

/// PDF white-space bytes (ISO 32000-1 table 1).
fn is_content_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | b'\x0c' | b'\x00')
}

/// PDF delimiters plus white space.
fn is_content_delimiter(byte: u8) -> bool {
    is_content_whitespace(byte)
        || matches!(
            byte,
            b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%' | b'\'' | b'"'
        )
}

/// Value of one hexadecimal digit.
fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// A recognized text line under a click point.
///
/// Text-first selection uses this to address a line while keeping the containing
/// text block as the mutation target.
#[derive(Clone, Debug, PartialEq)]
struct LineHit {
    /// Index of the containing text block in `list_objects` (text blocks are
    /// the prefix of that list).
    block_index: usize,
    /// Zero-based line index inside the block, in reading order.
    line_index: usize,
    /// Placed rectangle of the containing block.
    block_rect: [f32; 4],
    /// Placed rectangle of the clicked line.
    line_rect: [f32; 4],
    /// Trimmed, whitespace-normalized text of the clicked line.
    text: String,
    /// Text of the whole block, one line per line on the page. It prefills the
    /// inline editor, so an edit keeps the lines it does not change.
    block_text: String,
}

/// Find the smallest recognized text line containing `point` on `page`.
///
/// Overlapping lines prefer the smaller rectangle; an exact tie prefers the
/// later line in reading order, matching the topmost-wins rule of a normal
/// hit test.
fn line_hit(document: &Document, page: usize, point: Point) -> Option<LineHit> {
    let model = text_blocks(document, page).ok()?;
    let mut best: Option<(LineHit, f32)> = None;
    for block in &model.blocks {
        let block_text = block.text();
        for (line_index, line) in block.lines.iter().enumerate() {
            if !line.rect.contains_point(point) {
                continue;
            }
            let area = line.rect.width() * line.rect.height();
            // Replace on equal area so a later reading-order line wins a tie.
            if best
                .as_ref()
                .is_none_or(|(_, best_area)| area <= *best_area)
            {
                let text = block.line_text(line);
                best = Some((
                    LineHit {
                        block_index: block.index,
                        line_index,
                        block_rect: rect_array(&block.rect),
                        line_rect: rect_array(&line.rect),
                        text,
                        block_text: block_text.clone(),
                    },
                    area,
                ));
            }
        }
    }
    best.map(|(hit, _)| hit)
}

/// Find the recognized text line nearest `point`, including a point in the gap
/// between lines.
///
/// OCR completion needs this fallback: a whole-page scan centre often falls
/// between recognized lines, so strict containment would lose the click and
/// leave the user back at the image. A point inside a line has distance zero;
/// an exact tie prefers the later reading-order line.
fn nearest_line_hit(document: &Document, page: usize, point: Point) -> Option<LineHit> {
    let model = text_blocks(document, page).ok()?;
    let mut best: Option<(LineHit, f32)> = None;
    for block in &model.blocks {
        let block_text = block.text();
        for (line_index, line) in block.lines.iter().enumerate() {
            let distance = rect_distance(&line.rect, point);
            if best
                .as_ref()
                .is_none_or(|(_, best_distance)| distance <= *best_distance)
            {
                let text = block.line_text(line);
                best = Some((
                    LineHit {
                        block_index: block.index,
                        line_index,
                        block_rect: rect_array(&block.rect),
                        line_rect: rect_array(&line.rect),
                        text,
                        block_text: block_text.clone(),
                    },
                    distance,
                ));
            }
        }
    }
    best.map(|(hit, _)| hit)
}

/// Squared distance from `point` to a rectangle (zero when inside).
fn rect_distance(rect: &Rect, point: Point) -> f32 {
    let dx = if point.x < rect.x0() {
        rect.x0() - point.x
    } else if point.x > rect.x1() {
        point.x - rect.x1()
    } else {
        0.0
    };
    let dy = if point.y < rect.y0() {
        rect.y0() - point.y
    } else if point.y > rect.y1() {
        point.y - rect.y1()
    } else {
        0.0
    };
    dx * dx + dy * dy
}

/// Build the selection produced by an Edit text line hit.
fn selection_from_line_hit(page: usize, hit: &LineHit) -> EditSelection {
    let preview = if hit.text.is_empty() {
        String::new()
    } else {
        format!(": {}", hit.text)
    };
    EditSelection {
        page,
        object: hit.block_index,
        rect: hit.block_rect,
        line: Some(hit.line_index),
        line_rect: Some(hit.line_rect),
        block_text: Some(hit.block_text.clone()),
        label: format!("Text line {}{preview}", hit.line_index + 1),
        is_image: false,
    }
}

/// A geometry rectangle as `[x0, y0, x1, y1]`, y up.
fn rect_array(rect: &Rect) -> [f32; 4] {
    [rect.x0(), rect.y0(), rect.x1(), rect.y1()]
}

/// The identifier of the object at `index` in the current page listing.
fn object_id_at(document: &Document, page: usize, index: usize) -> Result<String, String> {
    let objects = list_objects(document, page).map_err(|error| error.to_string())?;
    objects
        .get(index)
        .map(|object| object.id.clone())
        .ok_or_else(|| "The selected object no longer exists".to_owned())
}

/// Handle under `point`, if any.
fn edit_handle_at(rect: &Rect, point: Point) -> Option<Handle> {
    let tolerance = (rect.width().min(rect.height()) * 0.2).clamp(2.0, 8.0);
    Handle::ALL.into_iter().find(|handle| {
        let center = handle_center(*handle, rect);
        (point.x - center.x).abs() <= tolerance && (point.y - center.y).abs() <= tolerance
    })
}

/// Centre of one corner handle in PDF points.
fn handle_center(handle: Handle, rect: &Rect) -> Point {
    match handle {
        Handle::NorthWest => Point::new(rect.x0(), rect.y1()),
        Handle::NorthEast => Point::new(rect.x1(), rect.y1()),
        Handle::SouthEast => Point::new(rect.x1(), rect.y0()),
        Handle::SouthWest => Point::new(rect.x0(), rect.y0()),
    }
}

/// Scale factors implied by dragging `handle` to `current` while the opposite
/// corner stays where it is.
fn resize_scales(handle: Handle, rect: &Rect, current: Point) -> Option<(f32, f32)> {
    let width = rect.width();
    let height = rect.height();
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let sx = match handle {
        Handle::NorthWest | Handle::SouthWest => (rect.x1() - current.x) / width,
        Handle::NorthEast | Handle::SouthEast => (current.x - rect.x0()) / width,
    };
    let sy = match handle {
        Handle::NorthWest | Handle::NorthEast => (current.y - rect.y0()) / height,
        Handle::SouthWest | Handle::SouthEast => (rect.y1() - current.y) / height,
    };
    Some((sx.clamp(0.05, 10.0), sy.clamp(0.05, 10.0)))
}

/// `rect` after dragging `handle` to `current`; the opposite corner stays.
fn resized_rect(handle: Handle, rect: &Rect, current: Point) -> Option<Rect> {
    let (sx, sy) = resize_scales(handle, rect, current)?;
    let (width, height) = (rect.width() * sx, rect.height() * sy);
    let (x0, x1) = if handle.is_west() {
        (rect.x1() - width, rect.x1())
    } else {
        (rect.x0(), rect.x0() + width)
    };
    let (y0, y1) = if handle.is_south() {
        (rect.y1() - height, rect.y1())
    } else {
        (rect.y0(), rect.y0() + height)
    };
    Rect::new(x0, y0, x1, y1).ok()
}

/// The object of `kind` on `page` that lies closest to `rect`.
///
/// Moving a text block can change its position in the list.
fn nearest_object(
    document: &Document,
    page: usize,
    kind: ObjectKind,
    rect: &Rect,
) -> Result<(usize, PageObject), String> {
    let distance = |object: &PageObject| {
        let other = rect_array(&object.rect);
        rect_array(rect)
            .iter()
            .zip(other)
            .map(|(a, b)| (a - b).abs())
            .sum::<f32>()
    };
    list_objects(document, page)
        .map_err(|error| error.to_string())?
        .into_iter()
        .enumerate()
        .filter(|(_, object)| object.kind == kind)
        .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
        .ok_or_else(|| "The selected object no longer exists".to_owned())
}

/// Resize the selected object to `target` and return its new list position.
///
/// [`resize_object`] keeps an image's own origin and a text block's first
/// baseline. The object is moved as well, so the corner opposite `handle` stays.
fn resize_from_handle(
    document: Document,
    selection: &EditSelection,
    handle: Handle,
    target: &Rect,
    (sx, sy): (f64, f64),
) -> Result<(Document, usize), String> {
    let page = selection.page;
    let object = list_objects(&document, page)
        .map_err(|error| error.to_string())?
        .into_iter()
        .nth(selection.object)
        .ok_or_else(|| "The selected object no longer exists".to_owned())?;
    let shift = |document: &mut Document, id: &str, dx: f32, dy: f32| {
        if dx.abs() < 0.01 && dy.abs() < 0.01 {
            return Ok(());
        }
        move_object(document, page, id, f64::from(dx), f64::from(dy))
            .map_err(|error| error.to_string())
    };
    if object.kind == ObjectKind::TextBlock {
        let mut resized = document;
        let direction = text_blocks(&resized, page)
            .ok()
            .and_then(|model| model.blocks.into_iter().nth(selection.object))
            .and_then(|block| block.runs.first().map(|run| run.matrix));
        // Lines wrap away from their start, so only a drag of the side where
        // the lines start has to move the block.
        let (dx, dy) = match direction {
            Some([a, b, ..]) if a > b.abs() && handle.is_west() => {
                (target.x0() - object.rect.x0(), 0.0)
            }
            Some([a, b, ..]) if b > a.abs() && handle.is_south() => {
                (0.0, target.y0() - object.rect.y0())
            }
            Some([a, b, ..]) if -b > a.abs() && !handle.is_south() => {
                (0.0, target.y1() - object.rect.y1())
            }
            Some([a, b, ..]) if -a > b.abs() && !handle.is_west() => {
                (target.x1() - object.rect.x1(), 0.0)
            }
            _ => (0.0, 0.0),
        };
        shift(&mut resized, &object.id, dx, dy)?;
        let moved = Rect::new(
            object.rect.x0() + dx,
            object.rect.y0() + dy,
            object.rect.x1() + dx,
            object.rect.y1() + dy,
        )
        .map_err(|error| error.to_string())?;
        let (_, current) = nearest_object(&resized, page, object.kind, &moved)?;
        resize_object(&mut resized, page, &current.id, sx, sy)
            .map_err(|error| error.to_string())?;
        let (index, _) = nearest_object(&resized, page, object.kind, target)?;
        return Ok((resized, index));
    }

    let resize = |sx: f64, sy: f64| -> Result<(Document, Rect), String> {
        let mut resized = document.clone();
        resize_object(&mut resized, page, &object.id, sx, sy).map_err(|error| error.to_string())?;
        let rect = list_objects(&resized, page)
            .map_err(|error| error.to_string())?
            .into_iter()
            .find(|found| found.id == object.id)
            .ok_or_else(|| "The selected object no longer exists".to_owned())?
            .rect;
        Ok((resized, rect))
    };
    let misses = |rect: &Rect| {
        (rect.width() - target.width()).abs() + (rect.height() - target.height()).abs()
    };
    let (mut resized, mut rect) = resize(sx, sy)?;
    // The scales run along the image's own sides. When it lies on its side,
    // its width is the height on the page.
    if misses(&rect) > 0.5
        && let Ok((turned, turned_rect)) = resize(sy, sx)
        && misses(&turned_rect) < misses(&rect)
    {
        (resized, rect) = (turned, turned_rect);
    }
    let dx = if handle.is_west() {
        target.x1() - rect.x1()
    } else {
        target.x0() - rect.x0()
    };
    let dy = if handle.is_south() {
        target.y1() - rect.y1()
    } else {
        target.y0() - rect.y0()
    };
    shift(&mut resized, &object.id, dx, dy)?;
    Ok((resized, selection.object))
}

/// Four corner positions on an on-screen selection rectangle.
fn screen_handle_positions(rect: egui::Rect) -> [egui::Pos2; 4] {
    [
        egui::pos2(rect.left(), rect.top()),
        egui::pos2(rect.right(), rect.top()),
        egui::pos2(rect.right(), rect.bottom()),
        egui::pos2(rect.left(), rect.bottom()),
    ]
}

/// Short human label for a page object kind.
fn object_kind_label(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::TextBlock => "text",
        ObjectKind::Image => "image",
    }
}

/// Read a PNG or JPEG image and identify its encoding from the file bytes.
///
/// Kept free of `rfd` so tests exercise the same validation the file picker
/// uses without opening a native dialog.
pub(crate) fn load_image_file(path: &Path) -> Result<(Vec<u8>, ImageFormat), String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let format = if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        ImageFormat::Png
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        ImageFormat::Jpeg
    } else {
        return Err(format!("{} is not a PNG or JPEG image", path.display()));
    };
    Ok((bytes, format))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfxi_core::ObjectId;
    use pdfxi_edit::{OcrLayerMode, OcrWordPlacement, apply_ocr_text_layer};
    use std::path::PathBuf;

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
    }

    fn app_with_fixture() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        app.open_document(&fixture());
        assert!(
            app.state.active_tab_id().is_some(),
            "the Excel fixture opens"
        );
        app.edit.active = true;
        app
    }

    fn app_with_text_hello() -> PdfxiApp {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/text-hello.pdf");
        let mut app = PdfxiApp::new();
        app.open_document(&path);
        assert!(
            app.state.active_tab_id().is_some(),
            "the standard-font fixture opens"
        );
        app.edit.active = true;
        app
    }

    fn active_document(app: &PdfxiApp) -> Document {
        let id = app.state.active_tab_id().expect("an active tab");
        app.sessions
            .get(&id)
            .expect("an open session")
            .document()
            .clone()
    }

    #[test]
    fn a_failed_ocr_start_logs_an_ocr_error_not_an_edit_error() {
        use crate::app_log::{AppLogReader, ReadOptions};

        let dir = std::env::temp_dir().join(format!("pdfxi-ocr-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        assert!(!app.start_ocr_job(0, OcrMode::Editable, None, false));
        app.sync_app_log_errors();
        app.flush_app_log();

        let read = AppLogReader::new(&dir).read(&ReadOptions::with_limit(100));
        let count = |area| {
            read.records
                .iter()
                .filter(|record| {
                    record.level == crate::app_log::Level::Error && record.area == area
                })
                .count()
        };
        assert_eq!(count(crate::app_log::Area::Ocr), 1, "OCR failed is logged");
        assert_eq!(count(crate::app_log::Area::Edit), 0, "not Edit failed");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-039: an edit selection, a drag and the text drafts name a page and an
    /// object of one document. Opening another file must drop them, and a tab
    /// switch must too.
    #[test]
    fn a_document_change_clears_the_edit_selection_drag_and_text_draft() {
        let mut app = app_with_fixture();
        app.edit.selection = Some(EditSelection {
            page: 0,
            object: 3,
            rect: [10.0, 20.0, 110.0, 60.0],
            line: Some(0),
            line_rect: Some([10.0, 20.0, 110.0, 30.0]),
            block_text: Some("draft from the first file".to_owned()),
            label: "Text".to_owned(),
            is_image: false,
        });
        app.edit.drag = Some(DragMode::Move);
        app.edit.text_editing = true;
        app.edit.edit_text = "half-typed replacement".to_owned();
        app.edit.draft_text = "text placed for the first file".to_owned();
        app.edit.placing_text = true;
        app.edit.error = Some("old error".to_owned());

        let other = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/minimal.pdf");
        assert!(matches!(
            app.open_document(&other),
            crate::OpenOutcome::Opened { .. }
        ));

        assert!(
            app.edit.selection.is_none(),
            "an edit selection must not follow the file"
        );
        assert!(app.edit.drag.is_none(), "an in-flight drag must not follow");
        assert!(!app.edit.text_editing, "the inline editor closes");
        assert!(
            app.edit.edit_text.is_empty(),
            "no replacement text carries over"
        );
        assert_eq!(
            app.edit.draft_text, "New text",
            "the placed-text draft resets to the tool default"
        );
        assert!(!app.edit.placing_text);
        assert!(app.edit.error.is_none());
        assert!(app.edit.active, "the tool mode itself stays on");
    }

    /// BUG-141: an OCR result line names the document it was produced for.
    /// Opening another file must clear it from the Edit PDF card.
    #[test]
    fn a_document_change_clears_the_previous_ocr_status() {
        let mut app = app_with_fixture();
        app.edit.ocr_panel = true;
        app.edit.ocr_status = Some("6 words on page 1: searchable text added".to_owned());

        let other = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/minimal.pdf");
        assert!(matches!(
            app.open_document(&other),
            crate::OpenOutcome::Opened { .. }
        ));

        assert!(
            app.edit.ocr_status.is_none(),
            "the previous document's OCR result must not describe the new file"
        );
        assert!(app.edit.ocr_panel, "the Recognize options stay open");
        assert!(app.edit.active, "the tool mode itself stays on");
    }

    /// A self-written, blank one-page 612x792 PDF used for synthetic fixtures.
    fn blank_pdf_bytes() -> Vec<u8> {
        b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> /Contents 4 0 R >>\nendobj\n4 0 obj\n<< /Length 0 >>\nstream\nendstream\nendobj\nxref\n0 5\n0000000000 65535 f \n0000000009 00000 n \n0000000058 00000 n \n0000000115 00000 n \n0000000219 00000 n \ntrailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n267\n%%EOF\n".to_vec()
    }

    /// Save a synthetic document in test scratch and open it in a fresh app.
    fn app_from_document(label: &str, document: &Document) -> PdfxiApp {
        let path = crate::test_scratch::file(format!("{label}.pdf"));
        let bytes = document.save().expect("save the synthetic document");
        std::fs::write(&path, bytes).expect("write the synthetic document");
        let mut app = PdfxiApp::new();
        app.open_document(&path);
        assert!(
            app.state.active_tab_id().is_some(),
            "the synthetic document opens"
        );
        app.edit.active = true;
        app
    }

    /// A page with a full-page image and no text: the scan before OCR.
    fn image_only_document() -> Document {
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        let rect = Rect::new(10.0, 10.0, 602.0, 782.0).expect("the scan rectangle");
        add_image(&mut document, 0, rect, &solid_png(), ImageFormat::Png)
            .expect("place the scan image");
        document
    }

    /// Reparse `document` through its saved bytes so staged changes (including
    /// a replaced page dictionary) are visible to `page_content`.
    fn refreshed(document: &Document) -> Document {
        Document::from_bytes(document.save().expect("save the synthetic page"))
            .expect("reparse the synthetic page")
    }

    /// A bare content stream object owned by the synthetic page.
    fn content_stream(content: &str) -> Object {
        Object::Stream {
            dictionary: Dictionary::new(),
            data: content.as_bytes().to_vec(),
        }
    }

    /// An `[x0 y0 x1 y1]` integer array object.
    fn rectangle_object(x0: i64, y0: i64, x1: i64, y1: i64) -> Object {
        Object::Array(vec![
            Object::Integer(x0),
            Object::Integer(y0),
            Object::Integer(x1),
            Object::Integer(y1),
        ])
    }

    /// A page dictionary for the synthetic blank PDF (page object 3).
    fn synthetic_page_dictionary(
        xobject: Option<(&str, ObjectId)>,
        annots: Option<ObjectId>,
    ) -> Dictionary {
        let mut page = Dictionary::new();
        page.insert("Type".to_owned(), Object::Name("Page".to_owned()));
        page.insert("Parent".to_owned(), Object::Reference(ObjectId::new(2, 0)));
        page.insert("MediaBox".to_owned(), rectangle_object(0, 0, 612, 792));
        let mut resources = Dictionary::new();
        if let Some((name, id)) = xobject {
            let mut xobjects = Dictionary::new();
            xobjects.insert(name.to_owned(), Object::Reference(id));
            resources.insert("XObject".to_owned(), Object::Dictionary(xobjects));
        }
        page.insert("Resources".to_owned(), Object::Dictionary(resources));
        page.insert(
            "Contents".to_owned(),
            Object::Reference(ObjectId::new(4, 0)),
        );
        if let Some(id) = annots {
            page.insert(
                "Annots".to_owned(),
                Object::Array(vec![Object::Reference(id)]),
            );
        }
        page
    }

    /// A yellow `/Highlight` annotation dictionary.
    fn highlight_annotation() -> Dictionary {
        let mut annotation = Dictionary::new();
        annotation.insert("Type".to_owned(), Object::Name("Annot".to_owned()));
        annotation.insert("Subtype".to_owned(), Object::Name("Highlight".to_owned()));
        annotation.insert("Rect".to_owned(), rectangle_object(72, 600, 372, 624));
        annotation.insert(
            "C".to_owned(),
            Object::Array(vec![
                Object::Real(1.0),
                Object::Real(1.0),
                Object::Real(0.0),
            ]),
        );
        annotation.insert(
            "QuadPoints".to_owned(),
            Object::Array(vec![
                Object::Real(72.0),
                Object::Real(624.0),
                Object::Real(372.0),
                Object::Real(624.0),
                Object::Real(72.0),
                Object::Real(600.0),
                Object::Real(372.0),
                Object::Real(600.0),
            ]),
        );
        annotation
    }

    /// A page whose only painting is a yellow filled rectangle: the vector
    /// highlight from BUG-010 with no text block and no annotation.
    fn vector_highlight_document() -> Document {
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        document
            .set_object(
                ObjectId::new(4, 0),
                content_stream("q\n1 1 0 rg\n72 600 300 24 re\nf\nQ\n"),
            )
            .expect("write the vector highlight");
        document
            .set_object(
                ObjectId::new(3, 0),
                Object::Dictionary(synthetic_page_dictionary(None, None)),
            )
            .expect("replace the page dictionary");
        document
    }

    /// A vector highlight page that also carries a real `/Highlight`
    /// annotation, so entering Edit text can be checked against annotations.
    fn vector_highlight_with_annotation_document() -> Document {
        let mut document = vector_highlight_document();
        document
            .set_object(
                ObjectId::new(6, 0),
                Object::Dictionary(highlight_annotation()),
            )
            .expect("write the highlight annotation");
        document
            .set_object(
                ObjectId::new(3, 0),
                Object::Dictionary(synthetic_page_dictionary(None, Some(ObjectId::new(6, 0)))),
            )
            .expect("attach the annotation to the page");
        document
    }

    /// A page whose only text is inside a Form XObject, plus a vector highlight.
    ///
    /// The run model never reads the form, which is exactly the BUG-010
    /// misclassification: the page looks like a scan to `page_has_text`.
    fn form_xobject_text_document() -> Document {
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        let mut font = Dictionary::new();
        font.insert("Type".to_owned(), Object::Name("Font".to_owned()));
        font.insert("Subtype".to_owned(), Object::Name("Type1".to_owned()));
        font.insert("BaseFont".to_owned(), Object::Name("Helvetica".to_owned()));
        let mut fonts = Dictionary::new();
        fonts.insert("F1".to_owned(), Object::Dictionary(font));
        let mut form_resources = Dictionary::new();
        form_resources.insert("Font".to_owned(), Object::Dictionary(fonts));
        let mut form = Dictionary::new();
        form.insert("Type".to_owned(), Object::Name("XObject".to_owned()));
        form.insert("Subtype".to_owned(), Object::Name("Form".to_owned()));
        form.insert("BBox".to_owned(), rectangle_object(0, 0, 612, 792));
        form.insert("Resources".to_owned(), Object::Dictionary(form_resources));
        document
            .set_object(
                ObjectId::new(5, 0),
                Object::Stream {
                    dictionary: form,
                    data: b"BT /F1 12 Tf 72 720 Td (Hidden form text) Tj ET".to_vec(),
                },
            )
            .expect("write the form XObject");
        document
            .set_object(
                ObjectId::new(4, 0),
                content_stream("q\n1 1 0 rg\n72 600 300 24 re\nf\nQ\nq\n/Fm0 Do\nQ\n"),
            )
            .expect("write the page content");
        document
            .set_object(
                ObjectId::new(3, 0),
                Object::Dictionary(synthetic_page_dictionary(
                    Some(("Fm0", ObjectId::new(5, 0))),
                    None,
                )),
            )
            .expect("replace the page dictionary");
        document
    }

    /// A text page that also carries a vector highlight and a highlight
    /// annotation: the combined BUG-010 report page.
    fn text_and_vector_highlight_document() -> Document {
        let mut document = vector_highlight_with_annotation_document();
        add_text_box(
            &mut document,
            0,
            Rect::new(72.0, 700.0, 400.0, 730.0).expect("the text rectangle"),
            "Net value for discussion purposes only",
            12.0,
            TextAlign::Left,
        )
        .expect("add the body text");
        document
    }

    /// The page's `/Annots` value, if any.
    fn page_annots(document: &Document, page: usize) -> Option<Object> {
        let metadata = document.page(page).ok()?;
        let dictionary = document.object(metadata.id).ok()?;
        dictionary.as_dictionary()?.get("Annots").cloned()
    }

    /// Two synthetic recognized lines, each with two words, in top-left origin.
    fn synthetic_ocr_words() -> Vec<OcrWordPlacement> {
        vec![
            OcrWordPlacement {
                text: "Alpha".to_owned(),
                x: 80.0,
                y: 100.0,
                width: 80.0,
                height: 20.0,
            },
            OcrWordPlacement {
                text: "first".to_owned(),
                x: 170.0,
                y: 100.0,
                width: 70.0,
                height: 20.0,
            },
            OcrWordPlacement {
                text: "Beta".to_owned(),
                x: 80.0,
                y: 180.0,
                width: 75.0,
                height: 20.0,
            },
            OcrWordPlacement {
                text: "second".to_owned(),
                x: 165.0,
                y: 180.0,
                width: 90.0,
                height: 20.0,
            },
        ]
    }

    /// The image-only page after a deterministic searchable OCR layer.
    fn searched_image_document() -> Document {
        let mut document = image_only_document();
        apply_ocr_text_layer(
            &mut document,
            0,
            &synthetic_ocr_words(),
            OcrLayerMode::Searchable,
        )
        .expect("apply the synthetic searchable layer");
        document
    }

    /// Every `(block, line)` pair in the page's text model, in reading order.
    fn text_line_indices(document: &Document, page: usize) -> Vec<(usize, usize)> {
        text_blocks(document, page)
            .expect("page text model")
            .blocks
            .iter()
            .flat_map(|block| {
                block
                    .lines
                    .iter()
                    .enumerate()
                    .map(move |(line, _)| (block.index, line))
            })
            .collect()
    }

    /// Centre of a rectangle in PDF points.
    fn center(rect: Rect) -> Point {
        Point::new((rect.x0() + rect.x1()) * 0.5, (rect.y0() + rect.y1()) * 0.5)
    }

    /// Save the current session through `save_as` and parse the file again, so
    /// assertions cover the bytes a later reader would see.
    fn save_and_reopen(app: &mut PdfxiApp, label: &str) -> Document {
        let path = crate::test_scratch::file(format!("{label}.pdf"));
        let id = app.state.active_tab_id().expect("an active tab");
        app.sessions
            .get_mut(&id)
            .expect("an open session")
            .save_as(&path)
            .expect("save the edited document");
        let bytes = std::fs::read(&path).expect("read the saved document");
        Document::from_bytes(bytes).expect("reopen the saved document")
    }

    /// Select the first text block by clicking its centre.
    fn select_first_text(app: &mut PdfxiApp) -> (usize, EditSelection) {
        let document = active_document(app);
        let objects = list_objects(&document, 0).expect("list page objects");
        let index = objects
            .iter()
            .position(|object| object.kind == ObjectKind::TextBlock)
            .expect("the fixture has a text block");
        let object = &objects[index];
        let cx = (object.rect.x0() + object.rect.x1()) * 0.5;
        let cy = (object.rect.y0() + object.rect.y1()) * 0.5;
        assert!(
            app.edit_hit_test(0, cx, cy),
            "the click hits the first text block"
        );
        let selection = app.edit.selection.clone().expect("a selection");
        assert_eq!(selection.object, index);
        (index, selection)
    }

    #[test]
    fn hit_test_selects_the_topmost_listed_object() {
        let mut app = app_with_fixture();
        let document = active_document(&app);
        let objects = list_objects(&document, 0).expect("list page objects");
        let index = objects
            .iter()
            .position(|object| object.kind == ObjectKind::TextBlock)
            .expect("a text block");
        let object = &objects[index];
        let cx = (object.rect.x0() + object.rect.x1()) * 0.5;
        let cy = (object.rect.y0() + object.rect.y1()) * 0.5;

        assert!(app.edit_hit_test(0, cx, cy));
        assert_eq!(app.edit_tool_selected(), Some((0, index)));
        let selected = app.edit.selection.as_ref().expect("a selection");
        assert!((selected.rect[0] - object.rect.x0()).abs() < 0.01);
        assert!(selected.label.contains("Text"));

        assert!(
            !app.edit_hit_test(0, -25.0, -25.0),
            "empty space selects nothing"
        );
        assert!(app.edit_tool_selected().is_none());
    }

    #[test]
    fn moving_a_text_block_updates_the_reopened_rect() {
        let mut app = app_with_fixture();
        let (index, selection) = select_first_text(&mut app);
        let before = selection.rect;

        app.move_selection_to(0, before[0] + 20.0, before[1])
            .expect("move the text block 20 points right");

        let document = save_and_reopen(&mut app, "move");
        let objects = list_objects(&document, 0).expect("list after the move");
        let moved = objects.get(index).expect("the block survives the move");
        assert!(
            (moved.rect.x0() - (before[0] + 20.0)).abs() < 0.6,
            "x0 {} did not move by 20 from {}",
            moved.rect.x0(),
            before[0]
        );
        let refreshed = app.edit.selection.as_ref().expect("still selected");
        assert!((refreshed.rect[0] - (before[0] + 20.0)).abs() < 0.6);
    }

    #[test]
    fn deleting_a_text_block_drops_one_object() {
        let mut app = app_with_fixture();
        let (_, selection) = select_first_text(&mut app);
        let before_count = list_objects(&active_document(&app), 0)
            .expect("list before delete")
            .len();

        app.delete_selection().expect("delete the text block");

        let document = save_and_reopen(&mut app, "delete");
        let objects = list_objects(&document, 0).expect("list after the delete");
        assert_eq!(
            objects.len() + 1,
            before_count,
            "exactly one object should disappear"
        );
        assert!(
            !objects
                .iter()
                .any(|object| object.rect.contains_point(Point::new(
                    (selection.rect[0] + selection.rect[2]) * 0.5,
                    (selection.rect[1] + selection.rect[3]) * 0.5,
                )) && object.kind == ObjectKind::TextBlock),
            "the deleted block still covers its centre"
        );
        assert!(app.edit.selection.is_none(), "the selection is cleared");
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn adding_text_places_extractable_text() {
        let mut app = app_with_fixture();
        app.edit.draft_text = "ZebraQuarantine".to_owned();
        app.add_text_at(0, 72.0, 72.0).expect("add a text box");

        let document = save_and_reopen(&mut app, "add-text");
        let text = document.page_text(0).expect("page text");
        assert!(
            text.contains("ZebraQuarantine"),
            "the placed text is missing from {text:?}"
        );
    }

    #[test]
    fn resizing_a_text_block_reflows_the_reopened_text() {
        let mut app = app_with_fixture();
        let (index, selection) = select_first_text(&mut app);
        let before = selection.rect;
        let width = before[2] - before[0];
        let height = before[3] - before[1];
        let before_model =
            text_blocks(&active_document(&app), selection.page).expect("model before resize");
        let before_block = before_model
            .blocks
            .iter()
            .find(|block| block.index == selection.object)
            .expect("the selected text block");
        let before_font = before_block.runs[0].font_size;

        app.resize_selection(
            Handle::NorthEast,
            before[0] + width * 1.2,
            before[1] + height * 1.2,
        )
        .expect("resize the text block");

        let document = save_and_reopen(&mut app, "resize");
        let after_model = text_blocks(&document, selection.page).expect("model after resize");
        let resized = after_model
            .blocks
            .iter()
            .find(|block| block.index == index)
            .expect("the block survives the resize");
        assert!(
            (resized.runs[0].font_size - before_font).abs() < 0.01,
            "font size changed from {before_font} to {}",
            resized.runs[0].font_size
        );
        assert!(
            resized.width >= before_block.width * 0.9,
            "width was {} for a widened block (before {})",
            resized.width,
            before_block.width
        );
        assert!(
            !resized.lines.is_empty(),
            "the resized block has no text lines"
        );
        let text = document.page_text(selection.page).expect("page text");
        assert!(!text.trim().is_empty(), "the page text disappeared");
    }

    #[test]
    fn corner_handles_map_to_expected_scales() {
        let rect = Rect::new(10.0, 20.0, 110.0, 80.0).expect("a valid rect");
        assert_eq!(
            edit_handle_at(&rect, Point::new(110.0, 80.0)),
            Some(Handle::NorthEast)
        );
        assert_eq!(
            edit_handle_at(&rect, Point::new(10.0, 20.0)),
            Some(Handle::SouthWest)
        );
        let (sx, sy) =
            resize_scales(Handle::NorthEast, &rect, Point::new(210.0, 140.0)).expect("scales");
        assert!((sx - 2.0).abs() < 0.01, "sx {sx}");
        assert!((sy - 2.0).abs() < 0.01, "sy {sy}");
        assert!(edit_handle_at(&rect, Point::new(60.0, 50.0)).is_none());
    }

    #[test]
    fn in_place_text_editing_replaces_the_reopened_text() {
        let mut app = app_with_fixture();
        let document = active_document(&app);
        let model = text_blocks(&document, 0).expect("page text model");
        let block = model
            .blocks
            .iter()
            .find(|block| block.runs.iter().any(|run| run.text.contains("orchestra")))
            .expect("the fixture has the orchestra sentence");
        let cx = (block.rect.x0() + block.rect.x1()) * 0.5;
        let cy = (block.rect.y0() + block.rect.y1()) * 0.5;

        assert!(
            app.begin_text_edit_at(0, cx, cy),
            "the double-click opens the inline editor"
        );
        assert!(app.edit.text_editing);
        assert!(
            app.edit.edit_text.contains("orchestra"),
            "the editor should prefill the block text, got {:?}",
            app.edit.edit_text
        );

        app.edit.edit_text = "MarmaladeReflowMarker".to_owned();
        app.apply_edit_text().expect("apply the replacement text");
        assert!(app.edit.selection.is_none(), "the selection is cleared");
        assert!(!app.edit.text_editing, "the editor closes");
        assert!(app.status().contains("text replaced"));

        let document = save_and_reopen(&mut app, "replace-text");
        let text = document.page_text(0).expect("page text");
        assert!(
            text.contains("MarmaladeReflowMarker"),
            "the replacement is missing from {text:?}"
        );
        assert!(
            !text.contains("orchestra"),
            "the old sentence survived in {text:?}"
        );
    }

    #[test]
    fn editing_text_extends_the_line_instead_of_wrapping() {
        let mut app = app_with_text_hello();
        let before_model = text_blocks(&active_document(&app), 0).expect("model before edit");
        let before_width = before_model.blocks[0].width;
        let object = list_objects(&active_document(&app), 0)
            .expect("list objects")
            .into_iter()
            .next()
            .expect("one text block");
        let cx = (object.rect.x0() + object.rect.x1()) * 0.5;
        let cy = (object.rect.y0() + object.rect.y1()) * 0.5;
        assert!(app.begin_text_edit_at(0, cx, cy), "open the editor");
        app.edit.edit_text = "Hello brave from PDFXI with extra words".to_owned();
        app.apply_edit_text().expect("apply the longer text");

        let document = save_and_reopen(&mut app, "extend-line");
        let model = text_blocks(&document, 0).expect("reopened model");
        assert_eq!(
            model.blocks[0].lines.len(),
            1,
            "added words wrapped instead of extending the line"
        );
        assert!(
            model.blocks[0].width > before_width,
            "width {} did not grow past {before_width}",
            model.blocks[0].width
        );
    }

    #[test]
    fn standard_font_text_edit_preserves_the_helvetica_font() {
        let mut app = app_with_text_hello();
        let document = active_document(&app);
        let objects = list_objects(&document, 0).expect("list objects");
        let object = objects.first().expect("one text block");
        assert_eq!(object.kind, ObjectKind::TextBlock);
        let cx = (object.rect.x0() + object.rect.x1()) * 0.5;
        let cy = (object.rect.y0() + object.rect.y1()) * 0.5;

        assert!(
            app.begin_text_edit_at(0, cx, cy),
            "the visible standard-font text opens the editor"
        );
        assert_eq!(app.edit.edit_text, "Hello from PDFXI");
        app.edit.edit_text = "Hello brave from PDFXI".to_owned();
        app.apply_edit_text().expect("apply the changed words");

        let document = save_and_reopen(&mut app, "standard-font-edit");
        let model = text_blocks(&document, 0).expect("reopened text model");
        let text = model
            .runs()
            .map(|run| run.text.as_str())
            .collect::<String>();
        assert!(text.contains("Hello brave from PDFXI"), "text {text:?}");
        assert_eq!(model.blocks[0].runs[0].font, "F1");
    }

    #[test]
    fn edit_text_action_opens_the_selected_text_block() {
        let mut app = app_with_text_hello();
        let document = active_document(&app);
        let object = list_objects(&document, 0)
            .expect("list objects")
            .into_iter()
            .next()
            .expect("one text block");
        let cx = (object.rect.x0() + object.rect.x1()) * 0.5;
        let cy = (object.rect.y0() + object.rect.y1()) * 0.5;
        assert!(app.edit_hit_test(0, cx, cy));

        app.edit.placing_text = true;
        app.arm_text_edit();
        assert!(!app.edit.placing_text, "Edit text clears Add text arming");
        assert!(app.edit.text_editing, "Edit text opens the inline editor");
        assert!(app.edit.edit_text.contains("Hello from PDFXI"));
    }

    #[test]
    fn arming_add_text_clears_the_pending_edit_text_action() {
        let mut app = app_with_text_hello();
        app.edit.edit_text_armed = true;
        app.arm_add_text();
        assert!(app.edit.placing_text);
        assert!(!app.edit.edit_text_armed);
        assert!(app.edit.placing_image.is_none());
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn adding_an_image_creates_a_listed_image_object_at_the_click() {
        let mut app = app_with_fixture();
        let (width, height) = app.page_extent(0).expect("page extent");
        let (cx, cy) = (width * 0.5, height * 0.5);

        app.add_image_at(0, cx, cy, solid_png(), ImageFormat::Png)
            .expect("add an image");

        let document = save_and_reopen(&mut app, "add-image");
        let objects = list_objects(&document, 0).expect("list after the image add");
        let image = objects
            .iter()
            .find(|object| object.kind == ObjectKind::Image)
            .expect("an image object is listed after the add");
        assert!(
            image.rect.contains_point(Point::new(cx, cy)),
            "image rect {} {} {} {} does not contain the click ({cx}, {cy})",
            image.rect.x0(),
            image.rect.y0(),
            image.rect.x1(),
            image.rect.y1()
        );
    }

    #[test]
    fn text_line_hit_returns_the_clicked_line() {
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        add_text_box(
            &mut document,
            0,
            Rect::saturating(72.0, 500.0, 460.0, 620.0),
            "Alpha first line\nBeta second line",
            14.0,
            TextAlign::Left,
        )
        .expect("add the two-line text box");
        let app = app_from_document("two-lines", &document);
        let active = active_document(&app);
        let indices = text_line_indices(&active, 0);
        assert!(
            indices.len() >= 2,
            "the fixture has at least two text lines"
        );
        let model = text_blocks(&active, 0).expect("text model");
        let first = indices[0];
        let second = indices[1];
        for (block_index, line_index) in [first, second] {
            let block = model
                .blocks
                .iter()
                .find(|block| block.index == block_index)
                .expect("the block exists");
            let line = &block.lines[line_index];
            let point = center(line.rect);
            let hit = line_hit(&active, 0, point).expect("the line is hit");
            assert_eq!(hit.block_index, block_index);
            assert_eq!(hit.line_index, line_index);
            let hit_rect = Rect::new(
                hit.line_rect[0],
                hit.line_rect[1],
                hit.line_rect[2],
                hit.line_rect[3],
            )
            .expect("the hit line rectangle");
            assert!(hit_rect.contains_point(point));
            let other = if line_index == 0 { 1 } else { 0 };
            assert!(
                !block.lines[other].rect.contains_point(point),
                "the click also landed inside the other line"
            );
        }
    }

    #[test]
    fn edit_text_hit_wins_over_a_whole_page_image() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/text-hello.pdf");
        let bytes = std::fs::read(&path).expect("read the text fixture");
        let mut document = Document::from_bytes(bytes).expect("parse the text fixture");
        let full_page = Rect::new(0.0, 0.0, 612.0, 792.0).expect("full-page rectangle");
        add_image(&mut document, 0, full_page, &solid_png(), ImageFormat::Png)
            .expect("cover the text with a full-page image");
        let mut app = app_from_document("covered-text", &document);
        let active = active_document(&app);
        let model = text_blocks(&active, 0).expect("text model");
        let point = center(model.blocks[0].lines[0].rect);
        let objects = list_objects(&active, 0).expect("page objects");

        assert!(
            app.edit_hit_test(0, point.x, point.y),
            "the legacy hit test finds the covering image"
        );
        let legacy = app.edit.selection.as_ref().expect("an image selection");
        assert_eq!(objects[legacy.object].kind, ObjectKind::Image);

        assert!(
            app.edit_hit_test_text_first(0, point.x, point.y),
            "the Edit text action finds the covered line"
        );
        let selection = app.edit.selection.as_ref().expect("a line selection");
        assert_eq!(objects[selection.object].kind, ObjectKind::TextBlock);
        assert!(selection.line.is_some(), "the line index is recorded");
        assert!(selection.label.starts_with("Text line "));
    }

    #[test]
    fn normal_click_still_selects_the_image_after_ocr() {
        let document = searched_image_document();
        let mut app = app_from_document("ocr-normal-click", &document);
        let active = active_document(&app);
        assert!(
            !text_line_indices(&active, 0).is_empty(),
            "the synthetic OCR layer added text"
        );
        let objects = list_objects(&active, 0).expect("page objects");
        // The page centre is deliberately outside both recognized lines.
        assert!(
            app.edit_hit_test(0, 306.0, 396.0),
            "a normal click still hits the scan"
        );
        let selection = app.edit.selection.as_ref().expect("a selection");
        assert_eq!(objects[selection.object].kind, ObjectKind::Image);
        assert!(selection.line.is_none(), "a normal click records no line");
    }

    #[test]
    fn image_only_page_still_selects_the_image_before_ocr() {
        let document = image_only_document();
        let mut app = app_from_document("before-ocr", &document);
        assert!(
            text_line_indices(&active_document(&app), 0).is_empty(),
            "an image-only page has no text blocks"
        );
        let objects = list_objects(&active_document(&app), 0).expect("page objects");
        assert!(app.edit_hit_test(0, 306.0, 396.0));
        let normal = app.edit.selection.as_ref().expect("a normal selection");
        assert_eq!(objects[normal.object].kind, ObjectKind::Image);

        assert!(
            app.edit_hit_test_text_first(0, 306.0, 396.0),
            "Edit text falls back to the image with no text layer"
        );
        let text_first = app.edit.selection.as_ref().expect("a fallback selection");
        assert_eq!(objects[text_first.object].kind, ObjectKind::Image);
        assert!(text_first.line.is_none());
    }

    #[test]
    fn after_ocr_an_edit_text_click_selects_the_recognized_line_not_the_image() {
        let document = searched_image_document();
        let mut app = app_from_document("ocr-line-click", &document);
        let active = active_document(&app);
        let indices = text_line_indices(&active, 0);
        assert!(indices.len() >= 2, "the OCR layer has two recognized lines");
        let model = text_blocks(&active, 0).expect("text model");
        let objects = list_objects(&active, 0).expect("page objects");
        for (block_index, line_index) in indices.iter().take(2).copied() {
            let block = model
                .blocks
                .iter()
                .find(|block| block.index == block_index)
                .expect("the block exists");
            let point = center(block.lines[line_index].rect);
            assert!(
                app.edit_hit_test_text_first(0, point.x, point.y),
                "the recognized line is hit"
            );
            let selection = app.edit.selection.as_ref().expect("a selection");
            assert_eq!(selection.object, block_index);
            assert_eq!(selection.line, Some(line_index));
            assert_eq!(objects[selection.object].kind, ObjectKind::TextBlock);
            let values = selection.line_rect.expect("a line rectangle");
            let line_rect =
                Rect::new(values[0], values[1], values[2], values[3]).expect("the line rectangle");
            assert!(line_rect.contains_point(point));
            assert!(selection.label.starts_with("Text line "));
        }
    }

    #[test]
    fn clicking_a_text_line_still_opens_the_inline_editor() {
        let mut app = app_with_text_hello();
        let active = active_document(&app);
        let model = text_blocks(&active, 0).expect("text model");
        let point = center(model.blocks[0].lines[0].rect);
        assert!(
            app.begin_text_edit_at(0, point.x, point.y),
            "the Edit text line click opens the editor"
        );
        assert!(app.edit.text_editing, "the inline editor is open");
        assert_eq!(
            app.edit.edit_text, "Hello from PDFXI",
            "the whole block is still prefilled"
        );
        let selection = app.edit.selection.as_ref().expect("a selection");
        assert_eq!(selection.line, Some(0));
        assert!(selection.line_rect.is_some());
        assert!(
            app.status().contains("editing text line 1"),
            "the status names the clicked line: {}",
            app.status()
        );
    }

    #[test]
    fn load_image_file_identifies_png_and_rejects_other_bytes() {
        let directory = crate::test_scratch::folder("images");
        let png = directory.join("tiny.png");
        let bad = directory.join("bad.png");
        let bytes = solid_png();
        std::fs::write(&png, &bytes).expect("write the PNG");

        let (loaded, format) = load_image_file(&png).expect("load the PNG");
        assert_eq!(format, ImageFormat::Png);
        assert_eq!(loaded, bytes);

        std::fs::write(&bad, b"not an image").expect("write the bad file");
        assert!(load_image_file(&bad).is_err());
    }

    // ---- T-0399 / BUG-003: automatic OCR from Edit text -------------------

    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use std::sync::atomic::{AtomicU64, Ordering};

    /// BUG-014: the Edit PDF card carries a named Help control.
    #[test]
    fn edit_pdf_card_has_a_named_help_control_that_opens_the_edit_text_topic() {
        let mut app = PdfxiApp::new();
        app.edit.active = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_state(|ctx, app| app.edit_tool_ui(ctx), app);
        harness.run();
        harness.get_by_label("Edit text help").click();
        harness.run();

        assert!(harness.state().help_open());
        assert_eq!(harness.state().help_topic(), Some(HelpTopic::EditText));
        assert!(
            harness.state().edit.active,
            "opening Help must leave the Edit PDF card open"
        );
    }

    /// Replace `from` in the one page content stream that has it.
    fn rewrite_content(document: &mut Document, from: &str, to: &str) {
        for number in 1..40 {
            let id = ObjectId::new(number, 0);
            let Ok(Object::Stream { dictionary, data }) = document.object(id) else {
                continue;
            };
            let Ok(content) = String::from_utf8(data) else {
                continue;
            };
            if content.contains(from) {
                let data = content.replacen(from, to, 1).into_bytes();
                document
                    .set_object(id, Object::Stream { dictionary, data })
                    .expect("content");
                return;
            }
        }
        panic!("no content has {from}");
    }

    /// Whether the saved document holds an 8 x 8 picture of `color`.
    fn has_picture(document: &Document, color: [u8; 3]) -> bool {
        let pixels = color.repeat(64);
        let saved = document.save().expect("save");
        saved.windows(pixels.len()).any(|window| window == pixels)
    }

    /// Draw a red image on its side when `turned`, else upright.
    fn image_app(label: &str, turned: bool) -> PdfxiApp {
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        let place = Rect::saturating(100.0, 200.0, 300.0, 300.0);
        add_image(&mut document, 0, place, &solid_png(), ImageFormat::Png).expect("image");
        if turned {
            document = Document::from_bytes(document.save().expect("save")).expect("reopen");
            rewrite_content(
                &mut document,
                "200.0000 0 0 100.0000 100.0000 200.0000 cm",
                "0 100 -200 0 300 200 cm",
            );
        }
        let mut app = app_from_document(label, &document);
        assert!(app.edit_hit_test(0, 200.0, 250.0));
        app
    }

    /// BUG-169: three of the four handles moved the edge opposite the pointer.
    #[test]
    fn every_handle_moves_its_own_corner_and_keeps_the_opposite_one() {
        for (turned, tag) in [(false, "upright"), (true, "on-side")] {
            for (handle, to, expected) in [
                (
                    Handle::NorthWest,
                    (60.0, 340.0),
                    [60.0, 200.0, 300.0, 340.0],
                ),
                (
                    Handle::NorthEast,
                    (340.0, 280.0),
                    [100.0, 200.0, 340.0, 280.0],
                ),
                (
                    Handle::SouthEast,
                    (260.0, 150.0),
                    [100.0, 150.0, 260.0, 300.0],
                ),
                (
                    Handle::SouthWest,
                    (140.0, 170.0),
                    [140.0, 170.0, 300.0, 300.0],
                ),
            ] {
                let mut app = image_app(&format!("handle-{tag}-{handle:?}"), turned);
                let close = |rect: [f32; 4], what: &str| {
                    for (found, wanted) in rect.iter().zip(expected) {
                        assert!(
                            (found - wanted).abs() < 0.2,
                            "{tag} {handle:?} {what}: {rect:?}, not {expected:?}"
                        );
                    }
                };
                let selection = app.edit.selection.clone().expect("selected");
                app.edit.drag = Some(DragMode::Resize(handle));
                app.edit.drag_current = Point::new(to.0, to.1);
                let preview = app.dragged_rect(&selection).expect("preview");
                close(rect_array(&preview), "preview");
                app.edit.drag = None;
                app.finish_edit_drag(DragMode::Resize(handle));
                assert_eq!(app.edit.error, None, "{tag} {handle:?}");
                close(
                    app.edit.selection.as_ref().expect("selected").rect,
                    "selection",
                );
                let document = save_and_reopen(&mut app, &format!("saved-{tag}-{handle:?}"));
                let objects = list_objects(&document, 0).expect("objects");
                assert_eq!(objects.len(), 1);
                close(rect_array(&objects[0].rect), "saved");
            }
        }
    }

    #[test]
    fn dragging_the_left_side_of_text_moves_its_start() {
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        let words = "Several words that wrap when the block becomes narrow enough for it";
        let place = Rect::saturating(100.0, 400.0, 500.0, 460.0);
        add_text_box(&mut document, 0, place, words, 14.0, TextAlign::Left).expect("text");
        let other = Rect::saturating(100.0, 200.0, 300.0, 230.0);
        add_text_box(&mut document, 0, other, "Other", 14.0, TextAlign::Left).expect("other");
        document = Document::from_bytes(document.save().expect("save")).expect("reopen");
        let mut app = app_from_document("text-left", &document);
        let block = text_blocks(&document, 0).expect("text").blocks[0].rect;
        assert!(app.edit_hit_test(0, block.x0() + 5.0, (block.y0() + block.y1()) * 0.5));
        app.resize_selection(Handle::SouthWest, block.x0() + 150.0, block.y0())
            .expect("resize");
        let after = app.edit.selection.as_ref().expect("selected").rect;
        assert!((after[0] - block.x0() - 150.0).abs() < 1.0, "{after:?}");
        assert!(
            (after[3] - block.y1()).abs() < 1.0,
            "the top stays: {after:?}"
        );
        assert!(
            after[2] <= block.x1() + 1.0,
            "the right side stays: {after:?}"
        );
        let text = app.edit.selection.as_ref().expect("selected").label.clone();
        assert!(
            text.contains("Several"),
            "the same block is selected: {text}"
        );
    }

    /// BUG-170: replacing an image was listed as a feature without a control.
    #[test]
    fn a_selected_image_is_replaced_in_place() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_state(
                |ctx, app: &mut PdfxiApp| app.edit_tool_ui(ctx),
                image_app("replace-button", false),
            );
        harness.run_steps(3);
        assert!(
            !harness
                .get_by_label("Replace image")
                .accesskit_node()
                .is_disabled()
        );
        harness.state_mut().edit.selection = None;
        harness.run_steps(2);
        assert!(
            harness
                .get_by_label("Replace image")
                .accesskit_node()
                .is_disabled()
        );

        let mut app = image_app("replace", false);
        let before = app.edit.selection.clone().expect("selected");
        let (red, blue) = ([220, 40, 90], [30, 90, 220]);
        assert!(has_picture(&active_document(&app), red));
        app.replace_selected_image(&png_of(blue), ImageFormat::Png)
            .expect("replace");
        assert_eq!(
            app.edit.selection.as_ref().expect("selected").rect,
            before.rect
        );
        let document = save_and_reopen(&mut app, "replaced");
        let objects = list_objects(&document, 0).expect("objects");
        assert_eq!(objects.len(), 1);
        assert_eq!(rect_array(&objects[0].rect), before.rect);
        assert!(has_picture(&document, blue) && !has_picture(&document, red));
        app.dispatch(AppCommand::Undo, None);
        let undone = active_document(&app);
        assert!(has_picture(&undone, red) && !has_picture(&undone, blue));
    }

    #[test]
    fn only_an_image_used_once_can_be_replaced() {
        let mut app = app_with_fixture();
        select_first_text(&mut app);
        let error = app.replace_selected_image(&solid_png(), ImageFormat::Png);
        assert_eq!(error, Err("Select an image first".to_owned()));

        let mut document = active_document(&image_app("used-once", false));
        let place = "200.0000 0 0 100.0000 100.0000 200.0000 cm\n";
        let name = list_objects(&document, 0).expect("objects")[0].id.clone();
        let name = name.split(':').nth(1).expect("resource name");
        let draw = format!("{place}/{name} Do\nQ\n");
        let twice = format!("{draw}q\n50 0 0 50 400 600 cm\n/{name} Do\nQ\n");
        rewrite_content(&mut document, &draw, &twice);
        assert_eq!(list_objects(&document, 0).expect("objects").len(), 2);
        app = app_from_document("shared-twice", &document);
        let untouched = active_document(&app).save().expect("save");
        assert!(app.edit_hit_test(0, 200.0, 250.0));
        let error = app
            .replace_selected_image(&solid_png(), ImageFormat::Png)
            .expect_err("shared");
        assert!(
            error.starts_with("This image is used more than once"),
            "{error}"
        );
        assert_eq!(active_document(&app).save().expect("save"), untouched);
    }

    #[test]
    fn edit_image_pictures() {
        let Some(folder) = std::env::var_os("PDFXI_EDIT_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        for (theme, label) in [
            (crate::ui::ThemePreference::Light, "light"),
            (crate::ui::ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                for state in ["none", "image", "replaced", "refused"] {
                    let mut app = image_app(&format!("shot-{label}-{width}-{state}"), false);
                    app.set_theme_for_picture(theme);
                    match state {
                        "none" => app.edit.selection = None,
                        "replaced" => {
                            app.replace_selected_image(&png_of([30, 90, 220]), ImageFormat::Png)
                                .expect("replace");
                        }
                        "refused" => {
                            app.edit.error = Some(
                                "This image is used more than once in the document, so it cannot \
                                 be replaced on its own. Delete it here and add the new image \
                                 instead."
                                    .to_owned(),
                            );
                        }
                        _ => {}
                    }
                    let frame = super::super::shots::draw_with_scale(
                        &mut app,
                        egui::vec2(width as f32, 760.0),
                        None,
                        1.0,
                        &mut |app, ctx| app.frame_ui(ctx),
                    );
                    super::super::shots::write_bmp(
                        &folder.join(format!("{label}-{width}-{state}.bmp")),
                        &frame,
                    );
                }
            }
        }
    }

    /// Pictures of a long text block in the editor (BUG-231).
    #[test]
    fn edit_text_pictures() {
        let Some(folder) = std::env::var_os("PDFXI_EDIT_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        let mut content = String::from("BT /F1 10 Tf 13 TL 72 720 Td ");
        for line in 1..=49 {
            content.push_str(&format!(
                "(Line {line} keeps the word alpha{line} here) Tj T* "
            ));
        }
        content.push_str("ET");
        for (theme, label) in [
            (crate::ui::ThemePreference::Light, "light"),
            (crate::ui::ThemePreference::Dark, "dark"),
        ] {
            for size in [egui::vec2(800.0, 512.0), egui::vec2(1440.0, 900.0)] {
                let mut document = active_document(&app_with_text_hello());
                let id = document.page(0).expect("page").contents[0];
                document
                    .set_object(id, content_stream(&content))
                    .expect("content");
                let name = format!("text-{label}-{}", size.x);
                let mut app = app_from_document(&name, &document);
                app.edit.active = true;
                app.set_theme_for_picture(theme);
                // The first frame has no style yet, so open the editor later.
                let mut frames = 0;
                let frame = super::super::shots::draw_with_scale(
                    &mut app,
                    size,
                    None,
                    1.0,
                    &mut |app, ctx| {
                        frames += 1;
                        if frames == 3 {
                            assert!(app.begin_text_edit_at(0, 90.0, 475.0));
                        }
                        app.frame_ui(ctx);
                    },
                );
                super::super::shots::write_bmp(&folder.join(format!("{name}.bmp")), &frame);
            }
        }
    }

    /// Clear injected OCR behavior; every test below owns its own thread-local
    /// job behavior so parallel tests cannot leak a completion into each other.
    fn reset_ocr() {
        super::super::ocr::test_support::clear();
    }

    /// An image-only page opened in a fresh app with the Edit tool active.
    ///
    /// Tests run in parallel, so each one gets a unique on-disk fixture name.
    fn ocr_image_app(label: &str) -> PdfxiApp {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = format!("t0399-{label}-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        let document = image_only_document();
        app_from_document(&unique, &document)
    }

    /// Two recognized lines in raster pixels, matching the 300 DPI raster of a
    /// 612x792 page (2550x3300 px). No Windows OCR is involved: the result is
    /// injected into the real job receiver.
    fn synthetic_recognized_page() -> super::super::ocr::RecognizedPage {
        use super::super::ocr::OcrWord;
        super::super::ocr::RecognizedPage {
            width_px: 2550,
            height_px: 3300,
            words: vec![
                OcrWord {
                    text: "Alpha".to_owned(),
                    x: 333.0,
                    y: 417.0,
                    width: 333.0,
                    height: 83.0,
                },
                OcrWord {
                    text: "first".to_owned(),
                    x: 708.0,
                    y: 417.0,
                    width: 292.0,
                    height: 83.0,
                },
                OcrWord {
                    text: "Beta".to_owned(),
                    x: 333.0,
                    y: 750.0,
                    width: 313.0,
                    height: 83.0,
                },
                OcrWord {
                    text: "second".to_owned(),
                    x: 688.0,
                    y: 750.0,
                    width: 375.0,
                    height: 83.0,
                },
            ],
        }
    }

    /// Line centres and a gap point derived from the same OCR layer the job
    /// will apply, so the assertions do not depend on y-axis conventions.
    fn synthetic_line_targets() -> (Point, Point, Point, usize, usize) {
        let mut document = image_only_document();
        super::super::ocr::apply_words(
            &mut document,
            0,
            &synthetic_recognized_page(),
            OcrMode::Editable,
        )
        .expect("apply the synthetic layer to the reference page");
        // The text extractor reads the persisted incremental layer, exactly as
        // the app does after committing an edit.
        let bytes = document.save().expect("save the reference page");
        let document = Document::from_bytes(bytes).expect("reparse the reference page");
        let model = text_blocks(&document, 0).expect("reference text model");
        let mut lines: Vec<(Rect, usize)> = model
            .blocks
            .iter()
            .flat_map(|block| {
                block
                    .lines
                    .iter()
                    .enumerate()
                    .map(|(line_index, line)| (line.rect, line_index))
            })
            .collect();
        // Reading order is not guaranteed to be top-to-bottom; sort explicitly
        // so "first" is the upper line and "second" the lower one.
        lines.sort_by(|a, b| {
            ((b.0.y0() + b.0.y1()) * 0.5).total_cmp(&((a.0.y0() + a.0.y1()) * 0.5))
        });
        assert_eq!(lines.len(), 2, "the synthetic page has two lines");
        let first = center(lines[0].0);
        let second = center(lines[1].0);
        // Between the lines, biased toward the lower one.
        let gap_y = lines[0].0.y0() * 0.25 + lines[1].0.y1() * 0.75;
        (
            first,
            second,
            Point::new(second.x, gap_y),
            lines[0].1,
            lines[1].1,
        )
    }

    #[test]
    fn page_has_text_is_false_for_an_image_only_page_and_true_for_text() {
        assert!(!page_has_text(&image_only_document(), 0));
        let searched = searched_image_document();
        let bytes = searched.save().expect("save the searchable layer");
        let searched = Document::from_bytes(bytes).expect("reparse the searchable layer");
        assert!(page_has_text(&searched, 0));
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/text-hello.pdf");
        let bytes = std::fs::read(path).expect("read the text fixture");
        let text = Document::from_bytes(bytes).expect("parse the text fixture");
        assert!(page_has_text(&text, 0));
    }

    // ---- T-0410 / BUG-010: non-destructive automatic-OCR gate --------------

    #[test]
    fn the_content_gate_accepts_only_image_painting() {
        let image = refreshed(&image_only_document());
        assert!(
            page_content_paints_only_images(&image, 0),
            "an image XObject is the one allowed painting operator"
        );
        let blank = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        assert!(
            page_content_paints_only_images(&blank, 0),
            "an empty content stream has nothing to lose"
        );
        let vector = refreshed(&vector_highlight_document());
        assert!(
            !page_content_paints_only_images(&vector, 0),
            "a filled rectangle is vector art the OCR layer would erase"
        );
        let form = refreshed(&form_xobject_text_document());
        assert!(
            !page_content_paints_only_images(&form, 0),
            "Do on a Form XObject can paint text, so it is not provably an image"
        );
    }

    /// The Form-`Do` branch in isolation: no `re f` or text precedes it, so the
    /// gate can only refuse because `Do` names a Form XObject.
    #[test]
    fn the_content_gate_refuses_a_form_xobject_do_on_an_otherwise_empty_page() {
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        document
            .set_object(ObjectId::new(4, 0), content_stream("q\n/Fm0 Do\nQ\n"))
            .expect("write the form Do content");
        let mut forms = Dictionary::new();
        let mut form = Dictionary::new();
        form.insert("Type".to_owned(), Object::Name("XObject".to_owned()));
        form.insert("Subtype".to_owned(), Object::Name("Form".to_owned()));
        forms.insert("Fm0".to_owned(), Object::Dictionary(form));
        let mut resources = Dictionary::new();
        resources.insert("XObject".to_owned(), Object::Dictionary(forms));
        let mut page = synthetic_page_dictionary(None, None);
        page.insert("Resources".to_owned(), Object::Dictionary(resources));
        document
            .set_object(ObjectId::new(3, 0), Object::Dictionary(page))
            .expect("replace the page dictionary");
        let document = refreshed(&document);
        assert!(
            !page_content_paints_only_images(&document, 0),
            "Do on a Form XObject is not provably an image, even with no other painting"
        );
    }

    #[test]
    fn the_auto_ocr_refusal_status_names_the_visible_control() {
        assert!(AUTO_OCR_REFUSED_STATUS.contains("text or vector content"));
        assert!(AUTO_OCR_REFUSED_STATUS.contains("Expand Recognize text"));
        assert!(AUTO_OCR_REFUSED_STATUS.contains("Make page editable"));
        assert!(AUTO_OCR_REFUSED_STATUS.contains("(this replaces the page content)"));
    }

    #[test]
    fn the_content_gate_ignores_operators_inside_comments_and_strings() {
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        document
            .set_object(
                ObjectId::new(4, 0),
                content_stream(
                    "% f S Tj sh in a comment\n\
                     q\n\
                     (BT /F1 12 Tf (f) Tj sh) \n\
                     /Im0 Do\n\
                     Q\n",
                ),
            )
            .expect("write the tricky content");
        let mut images = Dictionary::new();
        let mut image = Dictionary::new();
        image.insert("Type".to_owned(), Object::Name("XObject".to_owned()));
        image.insert("Subtype".to_owned(), Object::Name("Image".to_owned()));
        images.insert("Im0".to_owned(), Object::Dictionary(image));
        let mut resources = Dictionary::new();
        resources.insert("XObject".to_owned(), Object::Dictionary(images));
        let mut page = synthetic_page_dictionary(None, None);
        page.insert("Resources".to_owned(), Object::Dictionary(resources));
        document
            .set_object(ObjectId::new(3, 0), Object::Dictionary(page))
            .expect("replace the page dictionary");
        let document = refreshed(&document);
        assert!(
            page_content_paints_only_images(&document, 0),
            "operator look-alikes inside a comment or string are not painting"
        );
    }

    #[test]
    fn the_content_gate_refuses_a_well_formed_inline_image() {
        // Even a valid `BI … ID … EI` page is refused: its binary payload can
        // contain operator look-alikes, and the conservative rule avoids
        // parsing image data in the first place.
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        document
            .set_object(
                ObjectId::new(4, 0),
                content_stream(
                    "q\n\
                     BI /W 2 /H 2 /BPC 8 /CS /G ID \x00f\x01S\x02Tj EI\n\
                     /Im0 Do\n\
                     Q\n",
                ),
            )
            .expect("write the inline image");
        let mut images = Dictionary::new();
        let mut image = Dictionary::new();
        image.insert("Type".to_owned(), Object::Name("XObject".to_owned()));
        image.insert("Subtype".to_owned(), Object::Name("Image".to_owned()));
        images.insert("Im0".to_owned(), Object::Dictionary(image));
        let mut resources = Dictionary::new();
        resources.insert("XObject".to_owned(), Object::Dictionary(images));
        let mut page = synthetic_page_dictionary(None, None);
        page.insert("Resources".to_owned(), Object::Dictionary(resources));
        document
            .set_object(ObjectId::new(3, 0), Object::Dictionary(page))
            .expect("replace the page dictionary");
        let document = refreshed(&document);
        assert!(
            !page_content_paints_only_images(&document, 0),
            "an inline image must not pass the automatic-OCR gate"
        );
    }

    #[test]
    fn the_content_gate_refuses_ascii85_inline_image_hiding_a_vector_fill() {
        // The payload ends `~>EI`; the old boundary scan needed white space
        // before `EI`, jumped to end of stream and returned `true`, hiding the
        // following `re f`. Fails before the fix, passes after.
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        document
            .set_object(
                ObjectId::new(4, 0),
                content_stream(
                    "q\n\
                     BI /W 2 /H 2 /BPC 8 /CS /G /F /ASCII85Decode ID \x00f\x01S\x02~\x3eEI\n\
                     72 600 300 24 re\n\
                     f\n\
                     Q\n",
                ),
            )
            .expect("write the truncated inline image");
        let document = refreshed(&document);
        assert!(
            !page_content_paints_only_images(&document, 0),
            "a vector fill after an ASCII85 inline image must not pass"
        );
    }

    #[test]
    fn the_content_gate_refuses_ahx_inline_image_hiding_a_shading() {
        // The payload ends `>EI`; again the old boundary scan missed `EI` and
        // skipped the `sh` shading that follows.
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        document
            .set_object(
                ObjectId::new(4, 0),
                content_stream(
                    "q\n\
                     BI /W 2 /H 2 /BPC 8 /CS /G /F /AHx ID \x00f\x01S\x02\x3eEI\n\
                     /Sh0 sh\n\
                     Q\n",
                ),
            )
            .expect("write the truncated inline image");
        let document = refreshed(&document);
        assert!(
            !page_content_paints_only_images(&document, 0),
            "a shading after an AHx inline image must not pass"
        );
    }

    #[test]
    fn the_content_gate_refuses_an_inline_image_without_id() {
        // No `ID` at all: the old scan consumed the rest of the stream looking
        // for it and returned `true`, hiding the vector fill.
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        document
            .set_object(
                ObjectId::new(4, 0),
                content_stream(
                    "q\n\
                     BI /W 2 /H 2 /BPC 8 /CS /G\n\
                     72 600 300 24 re\n\
                     f\n\
                     Q\n",
                ),
            )
            .expect("write the malformed inline image");
        let document = refreshed(&document);
        assert!(
            !page_content_paints_only_images(&document, 0),
            "a BI dictionary without ID must not pass"
        );
    }

    #[test]
    fn the_content_gate_fails_closed_when_the_token_budget_is_exceeded() {
        let content = "0 ".repeat(MAX_CONTENT_SCAN_TOKENS + 1);
        let mut document = Document::from_bytes(blank_pdf_bytes()).expect("blank page parses");
        document
            .set_object(ObjectId::new(4, 0), content_stream(&content))
            .expect("write the long content stream");
        let document = refreshed(&document);
        assert!(
            !page_content_paints_only_images(&document, 0),
            "a stream over the scan budget must fail closed"
        );
    }

    /// TASK-037 item 11: the 64 MiB limit used to be checked only after the
    /// whole `/Contents` stream was decoded. The raw stream length is now
    /// checked before decoding. An `ASCIIHexDecode` stream is twice as long raw
    /// as decoded, so a budget between the two lengths passes the decoded check
    /// but must fail the raw check.
    #[test]
    fn the_content_gate_checks_the_raw_stream_length_before_decoding() {
        let image = refreshed(&image_only_document());
        assert!(
            page_content_paints_only_images(&image, 0),
            "the image-only page passes at the real budget"
        );
        let decoded = image.page_content(0).expect("the page content decodes");
        let mut hex = decoded
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<String>();
        hex.push('>');
        assert!(
            hex.len() > decoded.len(),
            "ASCIIHex is longer raw than decoded"
        );
        let budget = (decoded.len() + hex.len()) / 2;
        assert!(
            decoded.len() <= budget && hex.len() > budget,
            "the budget sits between the decoded and raw lengths: decoded {}, raw {}, budget {budget}",
            decoded.len(),
            hex.len()
        );

        let mut document = image.clone();
        let content_id = image
            .page(0)
            .expect("page 0")
            .contents
            .first()
            .copied()
            .expect("the page has a content stream");
        // Use only the ASCIIHex stream, so the page's decoded length is the
        // single decoded stream and the budget sits between raw and decoded.
        let page_id = image.page(0).expect("page 0").id;
        let mut page_dictionary = document
            .object(page_id)
            .expect("read the page dictionary")
            .as_dictionary()
            .expect("the page is a dictionary")
            .clone();
        page_dictionary.insert(
            "Contents".to_owned(),
            Object::Array(vec![Object::Reference(content_id)]),
        );
        document
            .set_object(page_id, Object::Dictionary(page_dictionary))
            .expect("point the page at the ASCIIHex stream");
        let mut dictionary = Dictionary::new();
        dictionary.insert(
            "Length".to_owned(),
            Object::Integer(i64::try_from(hex.len()).expect("the hex length fits")),
        );
        dictionary.insert(
            "Filter".to_owned(),
            Object::Name("ASCIIHexDecode".to_owned()),
        );
        document
            .set_object(
                content_id,
                Object::Stream {
                    dictionary,
                    data: hex.into_bytes(),
                },
            )
            .expect("write the ASCIIHex content stream");
        let document = refreshed(&document);

        assert!(
            page_content_paints_only_images(&document, 0),
            "the decoded image-only content still passes at the real budget"
        );
        assert!(
            !page_content_paints_only_images_with_budget(&document, 0, budget),
            "the raw stream over the budget must fail closed before decoding"
        );
        assert!(
            !raw_content_within_scan_budget(&document, 0, decoded.len()),
            "the decoded length fits, so the raw length is the one over budget"
        );
    }

    #[test]
    fn a_form_xobject_text_page_is_not_classified_as_image_only() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let document = refreshed(&form_xobject_text_document());
        assert!(
            text_blocks(&document, 0)
                .expect("run model")
                .blocks
                .is_empty(),
            "the run model misses Form XObject text"
        );
        assert!(!page_has_text(&document, 0));
        let app = app_from_document("form-xobject", &document);
        assert_ne!(
            app.auto_ocr_gate(&active_document(&app), 0),
            AutoOcrGate::Allowed,
            "Form XObject content must block the destructive editable OCR"
        );
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn renderer_text_detects_form_xobject_text_the_run_model_misses() {
        let document = refreshed(&form_xobject_text_document());
        let app = app_from_document("form-xobject-text", &document);
        assert!(
            app.page_has_renderer_text(0),
            "PDFium must extract the Form XObject's text"
        );
        assert_eq!(
            app.auto_ocr_gate(&active_document(&app), 0),
            AutoOcrGate::HasText,
            "renderer text means the page is a text page, not a scan"
        );
    }

    /// TASK-037 item 10: the run model has no block for Form XObject text, so
    /// "click the text to edit" names an action that cannot work. The status
    /// must say the text is inside a form and cannot be edited in place.
    #[test]
    #[cfg(feature = "pdfium")]
    fn edit_text_on_a_form_xobject_page_says_it_cannot_edit_in_place() {
        reset_ocr();
        let document = refreshed(&form_xobject_text_document());
        let mut app = app_from_document("form-xobject-status", &document);
        assert!(app.edit.selection.is_none(), "nothing is selected");
        assert!(!page_has_text(&active_document(&app), 0));
        assert!(
            app.page_has_renderer_text(0),
            "the renderer sees the form text"
        );

        app.arm_text_edit();

        assert!(
            !app.edit.edit_text_armed,
            "a form-only page must not arm an in-place click"
        );
        assert!(
            app.status().contains("inside a form"),
            "status: {}",
            app.status()
        );
        assert!(
            app.status().contains("cannot be edited in place"),
            "status: {}",
            app.status()
        );
        assert!(
            !app.status().contains("click the text to edit"),
            "status must not name an impossible click: {}",
            app.status()
        );
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn enter_edit_text_on_a_vector_highlight_page_starts_no_job_and_changes_nothing() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = app_from_document(
            "vector-highlight",
            &vector_highlight_with_annotation_document(),
        );
        let id = app.state.active_tab_id().expect("an active tab");
        let revision = app.sessions.get(&id).expect("a session").revision_count();
        let bytes = app.sessions.get(&id).expect("a session").bytes().to_vec();
        let generation = app.render_generation;
        let annots = page_annots(&active_document(&app), 0);
        let blocks = text_blocks(&active_document(&app), 0)
            .expect("run model")
            .blocks
            .len();

        app.arm_text_edit();

        assert!(
            app.edit.ocr_job.is_none(),
            "vector content must not start editable OCR"
        );
        assert_eq!(
            app.status(),
            AUTO_OCR_REFUSED_STATUS,
            "the refusal status names the visible control and warns that content is replaced"
        );
        for phrase in [
            "text or vector content",
            "Expand Recognize text",
            "Make page editable",
            "(this replaces the page content)",
        ] {
            assert!(
                app.status().contains(phrase),
                "the refusal status must contain {phrase:?}: {}",
                app.status()
            );
        }
        assert!(
            !app.edit.edit_text_armed,
            "the user is not sent to a click that cannot select text"
        );
        assert_eq!(
            app.sessions.get(&id).expect("a session").revision_count(),
            revision,
            "entering Edit text must not create a revision"
        );
        assert_eq!(
            app.sessions.get(&id).expect("a session").bytes(),
            bytes.as_slice(),
            "entering Edit text must not change the document bytes"
        );
        assert_eq!(
            app.render_generation, generation,
            "entering Edit text must not invalidate the render"
        );
        assert_eq!(page_annots(&active_document(&app), 0), annots);
        assert_eq!(
            text_blocks(&active_document(&app), 0)
                .expect("run model")
                .blocks
                .len(),
            blocks
        );

        // A late completion must not be applied either: there is no job.
        app.poll_ocr();
        assert_eq!(
            app.sessions.get(&id).expect("a session").revision_count(),
            revision
        );
    }

    #[test]
    fn enter_edit_text_on_a_form_xobject_page_starts_no_job_and_keeps_the_highlight() {
        reset_ocr();
        super::super::ocr::test_support::set_completion(Ok(synthetic_recognized_page()));
        let mut app = app_from_document("form-xobject-no-ocr", &form_xobject_text_document());
        let id = app.state.active_tab_id().expect("an active tab");
        let revision = app.sessions.get(&id).expect("a session").revision_count();
        let bytes = app.sessions.get(&id).expect("a session").bytes().to_vec();

        app.arm_text_edit();

        assert!(app.edit.ocr_job.is_none(), "the form page is not a scan");
        app.poll_ocr();
        assert_eq!(
            app.sessions.get(&id).expect("a session").revision_count(),
            revision,
            "no OCR result may be committed for a rejected page"
        );
        assert_eq!(
            app.sessions.get(&id).expect("a session").bytes(),
            bytes.as_slice(),
            "the vector highlight and original content survive"
        );
        assert!(
            page_annots(&active_document(&app), 0).is_none(),
            "no annotation was added or removed"
        );
    }

    #[test]
    fn the_image_only_fixture_is_still_allowed_through_the_gate() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let app = ocr_image_app("gate-image");
        assert_eq!(
            app.auto_ocr_gate(&active_document(&app), 0),
            AutoOcrGate::Allowed,
            "BUG-003: a genuine scan must keep auto-running editable OCR"
        );
    }

    #[test]
    fn entering_and_leaving_edit_text_without_an_edit_keeps_the_document() {
        reset_ocr();
        let mut app =
            app_from_document("text-and-highlight", &text_and_vector_highlight_document());
        let id = app.state.active_tab_id().expect("an active tab");
        let revision = app.sessions.get(&id).expect("a session").revision_count();
        let bytes = app.sessions.get(&id).expect("a session").bytes().to_vec();
        let generation = app.render_generation;
        let before = text_blocks(&active_document(&app), 0).expect("run model");
        assert!(!before.blocks.is_empty(), "the page has real body text");
        let annots = page_annots(&active_document(&app), 0);

        app.arm_text_edit();
        assert!(
            app.edit.ocr_job.is_none(),
            "a text page must never start OCR"
        );
        assert!(app.edit.edit_text_armed, "the next click selects the text");
        app.deactivate_edit_tool();

        let after = text_blocks(&active_document(&app), 0).expect("run model");
        assert_eq!(
            after.blocks.len(),
            before.blocks.len(),
            "the block count is unchanged"
        );
        for (before_block, after_block) in before.blocks.iter().zip(&after.blocks) {
            assert_eq!(before_block.rect, after_block.rect, "block rect changed");
            assert_eq!(
                before_block.runs.first().map(|run| run.font_size),
                after_block.runs.first().map(|run| run.font_size),
                "block font size changed"
            );
        }
        assert_eq!(page_annots(&active_document(&app), 0), annots);
        assert_eq!(
            app.sessions.get(&id).expect("a session").revision_count(),
            revision
        );
        assert_eq!(
            app.sessions.get(&id).expect("a session").bytes(),
            bytes.as_slice()
        );
        assert_eq!(app.render_generation, generation);
    }

    #[test]
    fn edit_text_on_a_text_page_does_not_start_ocr() {
        reset_ocr();
        let mut app = app_with_text_hello();
        let document = active_document(&app);
        let objects = list_objects(&document, 0).expect("page objects");
        let object = objects
            .iter()
            .find(|object| object.kind == ObjectKind::TextBlock)
            .expect("a text block");
        let cx = (object.rect.x0() + object.rect.x1()) * 0.5;
        let cy = (object.rect.y0() + object.rect.y1()) * 0.5;
        assert!(app.edit_hit_test(0, cx, cy));

        app.arm_text_edit();

        assert!(app.edit.ocr_job.is_none(), "a text page must not run OCR");
        assert!(app.edit.text_editing, "the inline editor opens immediately");
        assert!(app.edit.edit_text.contains("Hello from PDFXI"));
    }

    #[test]
    fn edit_text_with_nothing_selected_on_a_text_page_arms_the_click_instead_of_ocr() {
        reset_ocr();
        let mut app = app_with_text_hello();
        assert!(app.edit.selection.is_none(), "nothing is selected");

        app.arm_text_edit();

        assert!(app.edit.ocr_job.is_none(), "a text page must not run OCR");
        assert!(app.edit.edit_text_armed, "the next click opens the editor");
        assert!(
            app.status().contains("click the text to edit"),
            "status: {}",
            app.status()
        );
        assert!(!app.edit.text_editing, "no editor opens without a click");
    }

    #[test]
    fn edit_text_on_an_image_only_page_starts_an_editable_job() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = ocr_image_app("image");
        assert!(app.edit_hit_test(0, 306.0, 396.0));
        let selection = app.edit.selection.clone().expect("the image selection");
        let cx = (selection.rect[0] + selection.rect[2]) * 0.5;
        let cy = (selection.rect[1] + selection.rect[3]) * 0.5;

        app.arm_text_edit();

        let job = app.edit.ocr_job.as_ref().expect("an OCR job started");
        assert_eq!(job.page, 0);
        assert_eq!(job.mode, OcrMode::Editable);
        assert_eq!(job.target, Some((cx, cy)));
        assert_eq!(job.phase(), OcrPhase::Rendering);
        assert!(!app.edit.text_editing, "the editor waits for the result");
        assert!(
            app.status().contains("No text on page 1; recognizing"),
            "status: {}",
            app.status()
        );
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn edit_text_with_nothing_selected_on_an_image_only_page_starts_an_editable_job() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = ocr_image_app("image");
        assert!(app.edit.selection.is_none(), "nothing is selected");
        let (width, height) = app.page_extent(0).expect("page extent");

        app.arm_text_edit();

        let job = app.edit.ocr_job.as_ref().expect("an OCR job started");
        assert_eq!(job.page, 0);
        assert_eq!(job.mode, OcrMode::Editable);
        assert_eq!(job.target, Some((width * 0.5, height * 0.5)));
        assert_eq!(job.phase(), OcrPhase::Rendering);
        assert!(
            !app.edit.edit_text_armed,
            "one Edit text action must not wait for a canvas click"
        );
        assert!(!app.edit.text_editing, "the editor waits for the result");
        assert!(
            app.status().contains("No text on page 1; recognizing"),
            "status: {}",
            app.status()
        );
    }

    #[test]
    fn a_disconnected_ocr_worker_is_cancelled_and_reported() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));
        let flag = app
            .edit
            .ocr_job
            .as_ref()
            .expect("a running job")
            .cancel
            .clone();
        let render_cancel = app
            .edit
            .ocr_job
            .as_ref()
            .expect("a running job")
            .render_cancel
            .clone();
        app.edit
            .ocr_job
            .as_mut()
            .expect("a running job")
            .disconnect_for_test();

        app.poll_ocr();

        assert!(
            flag.load(Ordering::SeqCst),
            "a lost sender must cancel the sidecar"
        );
        assert!(render_cancel.is_cancelled());
        assert!(app.edit.ocr_job.is_none());
        assert!(
            app.status().contains("worker stopped unexpectedly"),
            "status: {}",
            app.status()
        );
    }

    #[test]
    fn ocr_completion_opens_the_inline_editor_at_the_clicked_line() {
        reset_ocr();
        let (first, _, _, first_line, _) = synthetic_line_targets();
        super::super::ocr::test_support::set_completion(Ok(synthetic_recognized_page()));
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Editable, Some((first.x, first.y)), true));
        let id = app.state.active_tab_id().expect("an active tab");
        let revision = app.sessions.get(&id).expect("a session").revision_count();

        app.poll_ocr();

        assert!(app.edit.ocr_job.is_none(), "the job completed");
        assert!(app.edit.text_editing, "the inline editor is open");
        let selection = app.edit.selection.as_ref().expect("a line selection");
        assert_eq!(
            selection.line,
            Some(first_line),
            "the clicked line was selected"
        );
        assert!(selection.line_rect.is_some());
        assert!(selection.label.starts_with("Text line 1"));
        assert!(app.edit.edit_text.contains("Alpha"));
        let document = active_document(&app);
        let text = document.page_text(0).expect("page text");
        assert!(
            text.contains("Alpha") && text.contains("Beta"),
            "text {text:?}"
        );
        assert_eq!(
            app.sessions.get(&id).expect("a session").revision_count(),
            revision + 1,
            "the words were committed exactly once"
        );
        assert!(
            app.status()
                .contains(&format!("editing text line {}", first_line + 1)),
            "status: {}",
            app.status()
        );
    }

    #[test]
    fn ocr_completion_uses_the_nearest_line_when_the_click_is_between_lines() {
        reset_ocr();
        let (_, _, gap, _, second_line) = synthetic_line_targets();
        super::super::ocr::test_support::set_completion(Ok(synthetic_recognized_page()));
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Editable, Some((gap.x, gap.y)), true));

        app.poll_ocr();

        let selection = app.edit.selection.as_ref().expect("a line selection");
        assert_eq!(
            selection.line,
            Some(second_line),
            "the gap point must land on the closer line, not the image: {:?}",
            selection
        );
        assert!(app.edit.text_editing);
        assert!(
            app.status()
                .contains(&format!("editing text line {}", second_line + 1)),
            "status: {}",
            app.status()
        );
    }

    #[test]
    fn a_same_length_whole_file_rewrite_invalidates_the_ocr_result() {
        // BUG-130: the job identity used the undo depth, which a whole-file
        // rewrite resets, so a rewrite that keeps the byte length could match
        // an older key and apply a stale OCR result.
        reset_ocr();
        super::super::ocr::test_support::set_completion(Ok(synthetic_recognized_page()));
        let mut app = ocr_image_app("same-length-rewrite");
        let id = app.state.active_tab_id().expect("an active tab");
        // Normalize the session bytes through one rewrite: the next rewrite
        // re-saves exactly the same document, so its length cannot change and
        // only the revision identity distinguishes the two states.
        app.sessions
            .get_mut(&id)
            .expect("a session")
            .edit_full(|_| Ok(()))
            .expect("normalizing whole-file rewrite");
        let length = app.sessions.get(&id).expect("a session").bytes().len();
        assert_eq!(
            app.sessions.get(&id).expect("a session").revision_count(),
            0,
            "a rewrite resets the undo depth to the old cache key"
        );

        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));

        app.sessions
            .get_mut(&id)
            .expect("a session")
            .edit_full(|_| Ok(()))
            .expect("same-length whole-file rewrite");
        assert_eq!(
            app.sessions.get(&id).expect("a session").bytes().len(),
            length,
            "the rewrite must keep the byte length for the old key to collide"
        );
        assert_eq!(
            app.sessions.get(&id).expect("a session").revision_count(),
            0,
            "the undo depth is still the value captured when the job started"
        );

        app.poll_ocr();

        assert!(app.edit.ocr_job.is_none(), "the completed job was consumed");
        assert!(
            app.status()
                .contains("OCR discarded: the document changed while OCR was running"),
            "a same-length rewrite must discard the stale OCR result: {}",
            app.status()
        );
        let text = active_document(&app).page_text(0).expect("page text");
        assert!(
            !text.contains("Alpha") && !text.contains("Beta"),
            "the stale OCR words were not applied: {text:?}"
        );
    }

    #[test]
    fn ocr_progress_label_reports_rendering_then_recognizing() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));

        app.poll_ocr();
        assert!(
            app.status().contains("Rendering"),
            "status: {}",
            app.status()
        );

        app.edit
            .ocr_job
            .as_ref()
            .expect("the job is still running")
            .set_phase(OcrPhase::Recognizing);
        app.poll_ocr();
        assert!(
            app.status().contains("Recognizing"),
            "status: {}",
            app.status()
        );
    }

    #[test]
    fn edit_and_recognize_buttons_are_disabled_while_ocr_runs() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(760.0, 720.0))
            .build_state(
                |ctx, app| {
                    app.edit_tool_ui(ctx);
                },
                app,
            );
        // One frame is enough to inspect the widgets. `run()` would spin here:
        // a running OCR job intentionally requests repaints so `poll_ocr`
        // applies the worker result (the BUG-003 liveness fix).
        harness.step();

        assert!(
            harness
                .get_by_label("Edit text")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            harness
                .get_by_label("Recognize text")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            !harness
                .get_by_label("Cancel")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            harness
                .get_all_by_label("OCR page 1: Rendering...")
                .next()
                .is_some(),
            "the progress label is visible while the job runs"
        );
    }

    #[test]
    fn ocr_completion_reaches_card_and_footer_in_the_same_frame() {
        reset_ocr();
        let app = ocr_image_app("completion-frame");
        let path = app.state.active_tab().unwrap().path().unwrap().to_owned();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.step();
        super::super::ocr::test_support::set_completion(Ok(synthetic_recognized_page()));
        assert!(
            harness
                .state_mut()
                .start_ocr_job(0, OcrMode::Editable, None, false)
        );
        harness.step();
        let result = harness.state().edit.ocr_status.as_deref().unwrap();
        let _ = std::fs::remove_file(path);
        assert!(result.contains("page made editable"), "{result}");
        assert_eq!(
            harness.get_all_by_label(result).count(),
            2,
            "card and footer"
        );
    }

    #[test]
    fn ocr_job_requests_repaints_while_running() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));

        // A flag shared with the render closure lets us drop the job between
        // frames without losing ownership of the harness state.
        let clear_job = std::rc::Rc::new(std::cell::Cell::new(false));
        let clear = clear_job.clone();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(760.0, 720.0))
            .build_state(
                move |ctx, app| {
                    if clear.get() && app.edit.ocr_job.is_some() {
                        app.cancel_ocr();
                    }
                    app.edit_tool_ui(ctx);
                },
                app,
            );

        // With a pending job the frame must schedule another repaint, so the
        // worker's result is polled without waiting for unrelated input. This
        // fails before the BUG-003 liveness fix.
        harness.step();
        assert!(
            harness.ctx.has_requested_repaint(),
            "a running OCR job keeps requesting repaints"
        );

        // Once the job is gone the liveness request stops (no busy loop).
        clear_job.set(true);
        harness.step();
        assert!(
            !harness.ctx.has_requested_repaint(),
            "no repaint is requested once the OCR job is cleared"
        );
    }

    #[test]
    fn cancel_ocr_leaves_the_document_unchanged_and_reports_canceled() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));
        let flag = app
            .edit
            .ocr_job
            .as_ref()
            .expect("a running job")
            .cancel
            .clone();
        let render_cancel = app
            .edit
            .ocr_job
            .as_ref()
            .expect("a running job")
            .render_cancel
            .clone();
        let before = active_document(&app).save().expect("save before cancel");

        app.dispatch(AppCommand::CancelOcr, None);

        assert!(
            flag.load(Ordering::SeqCst),
            "the sidecar cancel flag is set"
        );
        assert!(
            render_cancel.is_cancelled(),
            "the render token is cancelled"
        );
        assert!(app.edit.ocr_job.is_none());
        assert!(
            app.status().contains("canceled"),
            "status: {}",
            app.status()
        );
        assert_eq!(
            active_document(&app).save().expect("save after cancel"),
            before,
            "cancel never changes the document"
        );
    }

    #[test]
    fn closing_the_tab_cancels_the_job_and_leaves_no_render_running() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Searchable, None, false));
        let flag = app
            .edit
            .ocr_job
            .as_ref()
            .expect("a running job")
            .cancel
            .clone();
        let render_cancel = app
            .edit
            .ocr_job
            .as_ref()
            .expect("a running job")
            .render_cancel
            .clone();
        let id = app.state.active_tab_id().expect("an active tab");

        app.dispatch(AppCommand::CloseTab(id), None);

        assert!(flag.load(Ordering::SeqCst));
        assert!(render_cancel.is_cancelled());
        assert!(app.edit.ocr_job.is_none());
        assert!(app.state.tab(id).is_none(), "the tab closed");
        app.poll_ocr();
    }

    #[test]
    fn closing_the_window_cancels_the_ocr_job() {
        // Both close flags converge on `resolve_window_close`, which is the
        // same helper `eframe::App::update` calls before the platform close.
        for flag in ["window", "platform"] {
            reset_ocr();
            super::super::ocr::test_support::set_pending(true);
            let mut app = ocr_image_app(flag);
            assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));
            let cancel = app
                .edit
                .ocr_job
                .as_ref()
                .expect("a running job")
                .cancel
                .clone();
            let render_cancel = app
                .edit
                .ocr_job
                .as_ref()
                .expect("a running job")
                .render_cancel
                .clone();
            if flag == "window" {
                app.request_window_close = true;
            } else {
                app.request_platform_close = true;
            }

            assert!(
                app.resolve_window_close(),
                "the {flag} close flag must resolve to a platform close"
            );

            assert!(
                cancel.load(Ordering::SeqCst),
                "{flag} close set the cancel flag"
            );
            assert!(
                render_cancel.is_cancelled(),
                "{flag} close cancelled the render token"
            );
            assert!(app.edit.ocr_job.is_none(), "{flag} close dropped the job");
            assert!(!app.request_window_close && !app.request_platform_close);
        }

        // The fast loop above proves both flags converge and both tokens are
        // flipped. On Windows it is also proved against a controllable
        // stand-in sidecar: the close must kill the child and remove its
        // private work directory before the process would exit, not just flip
        // a flag. The worker reports the exact `waitfor.exe` child it spawned
        // and the test reads that child's liveness from its own handle, so
        // nothing here waits on child startup or on a process enumeration.
        #[cfg(all(windows, feature = "pdfium"))]
        {
            use super::super::ocr::test_support as ocr_test;
            let _guard = ocr_test::LIVE_SIDECAR_LOCK
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            reset_ocr();
            ocr_test::clear_sidecar();
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "pdfxi-ocr-window-close-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir(&root).expect("create the window-close work directory");
            let (spec, spawned_rx) = ocr_test::blocking_sidecar(root.clone());
            ocr_test::set_sidecar(spec);

            let mut app = ocr_image_app("window-close-real");
            assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));
            assert!(
                app.edit.ocr_job.as_ref().expect("a live job").is_live(),
                "start_page_ocr must store the worker handle for the close to wait on"
            );

            let spawned = spawned_rx
                .recv_timeout(Duration::from_secs(30))
                .expect("the OCR worker must spawn its sidecar before the window close");
            let _cleanup =
                ocr_test::StandInCleanup::new(spawned.child.clone(), Some(spawned.root.clone()));
            ocr_test::assert_sidecar_alive(&spawned.child, spawned.pid, "before the window close");
            assert_eq!(
                app.edit.ocr_job.as_ref().expect("a live job").phase(),
                OcrPhase::Recognizing,
                "the real worker must have reached the sidecar"
            );

            app.request_window_close = true;
            assert!(
                app.resolve_window_close(),
                "the window close must resolve to a platform close"
            );

            assert!(app.edit.ocr_job.is_none(), "close dropped the job");
            assert!(!app.request_window_close && !app.request_platform_close);
            ocr_test::assert_sidecar_dead(&spawned.child, spawned.pid, "after the window close");
            assert!(
                !root.exists(),
                "the private work directory survived the window close"
            );
            ocr_test::clear_sidecar();
        }
    }

    /// A normal OS close (Alt+F4 / window-menu Close / WM_CLOSE) on a clean
    /// document is accepted by eframe in the same frame, so it never reaches
    /// `resolve_window_close`. This test drives the exact clean branch of
    /// `handle_close_request` and proves it kills the OCR job before exit.
    #[test]
    fn a_clean_os_close_cancels_ocr_before_exit() {
        reset_ocr();
        super::super::ocr::test_support::set_pending(true);
        let mut app = ocr_image_app("clean-os-close");
        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));
        let cancel = app
            .edit
            .ocr_job
            .as_ref()
            .expect("a running job")
            .cancel
            .clone();
        let render_cancel = app
            .edit
            .ocr_job
            .as_ref()
            .expect("a running job")
            .render_cancel
            .clone();
        assert!(app.dirty_tab_ids().is_empty(), "the fixture starts clean");

        // `requested = true` is what eframe reports for Alt+F4 / WM_CLOSE. A
        // bare Context suffices: the clean branch sends no viewport command.
        let ctx = egui::Context::default();
        app.handle_close_request_with(&ctx, true);

        assert!(
            cancel.load(Ordering::SeqCst),
            "the clean OS close set the sidecar cancel flag"
        );
        assert!(
            render_cancel.is_cancelled(),
            "the clean OS close cancelled the render token"
        );
        assert!(
            app.edit.ocr_job.is_none(),
            "the clean OS close dropped the job"
        );
        assert!(
            app.status().contains("canceled"),
            "status: {}",
            app.status()
        );
        assert!(
            app.pending_close.is_none() && !app.close_window_after_resolve,
            "a clean close must not raise the unsaved-changes prompt"
        );

        // Keep the dirty path intact: Alt+F4 on a dirty document still prompts,
        // so the app stays alive and OCR is not cancelled before the choice.
        assert!(app.set_active_document_title("Dirty before close").is_ok());
        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));
        let dirty_cancel = app
            .edit
            .ocr_job
            .as_ref()
            .expect("a running job")
            .cancel
            .clone();
        app.handle_close_request_with(&ctx, true);
        assert!(app.pending_close.is_some(), "a dirty close must prompt");
        assert!(
            !dirty_cancel.load(Ordering::SeqCst),
            "the dirty close keeps OCR running until the prompt resolves"
        );
        reset_ocr();

        // On Windows the same clean branch is proved against a controllable
        // stand-in sidecar: the close must kill the child and remove its
        // private work directory before the process would exit. No
        // process::exit is called. The worker reports the exact child it
        // spawned and the test reads that child's liveness from its own handle.
        #[cfg(all(windows, feature = "pdfium"))]
        {
            use super::super::ocr::test_support as ocr_test;
            let _guard = ocr_test::LIVE_SIDECAR_LOCK
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            reset_ocr();
            ocr_test::clear_sidecar();
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "pdfxi-ocr-clean-os-close-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir(&root).expect("create the clean-close work directory");
            let (spec, spawned_rx) = ocr_test::blocking_sidecar(root.clone());
            ocr_test::set_sidecar(spec);

            let mut app = ocr_image_app("clean-os-close-real");
            assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));
            assert!(
                app.edit.ocr_job.as_ref().expect("a live job").is_live(),
                "start_page_ocr must store a real worker for the clean close to join"
            );
            let spawned = spawned_rx
                .recv_timeout(Duration::from_secs(30))
                .expect("the OCR worker must spawn its sidecar before the clean OS close");
            let _cleanup =
                ocr_test::StandInCleanup::new(spawned.child.clone(), Some(spawned.root.clone()));
            ocr_test::assert_sidecar_alive(
                &spawned.child,
                spawned.pid,
                "before the clean OS close",
            );

            app.handle_close_request_with(&ctx, true);

            assert!(
                app.edit.ocr_job.is_none(),
                "the clean OS close dropped the live job"
            );
            ocr_test::assert_sidecar_dead(&spawned.child, spawned.pid, "after the clean OS close");
            assert!(
                !root.exists(),
                "the private work directory survived the clean OS close"
            );
            ocr_test::clear_sidecar();
        }
    }

    #[test]
    fn ocr_failure_keeps_manual_recognize_available() {
        reset_ocr();
        super::super::ocr::test_support::set_completion(Err(OcrError::Failed(
            "the OCR engine is unavailable".to_owned(),
        )));
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));

        app.poll_ocr();

        assert!(app.edit.ocr_job.is_none());
        assert!(app.status().contains("failed"), "status: {}", app.status());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(760.0, 720.0))
            .build_state(
                |ctx, app| {
                    app.edit_tool_ui(ctx);
                },
                app,
            );
        harness.run();
        assert!(
            !harness
                .get_by_label("Recognize text")
                .accesskit_node()
                .is_disabled(),
            "manual re-OCR stays available after a failure"
        );
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn ocr_timeout_is_reported() {
        reset_ocr();
        super::super::ocr::test_support::set_completion(Err(OcrError::Timeout));
        let mut app = ocr_image_app("image");
        assert!(app.start_ocr_job(0, OcrMode::Editable, None, true));

        app.poll_ocr();

        assert!(app.edit.ocr_job.is_none());
        assert!(
            app.status().contains("timed out"),
            "status: {}",
            app.status()
        );
        assert!(
            app.status().contains("Recognize text"),
            "the explicit re-OCR path remains available"
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(760.0, 720.0))
            .build_state(
                |ctx, app| {
                    app.edit_tool_ui(ctx);
                },
                app,
            );
        harness.run();
        assert!(
            !harness
                .get_by_label("Recognize text")
                .accesskit_node()
                .is_disabled(),
            "manual re-OCR stays enabled after a timeout"
        );
    }

    /// A deterministic solid 8x8 RGB PNG.
    fn solid_png() -> Vec<u8> {
        png_of([220, 40, 90])
    }

    fn png_of(color: [u8; 3]) -> Vec<u8> {
        let mut raw = Vec::new();
        for _ in 0..8 {
            raw.resize(raw.len() + 1, 0);
            for _ in 0..8 {
                raw.extend_from_slice(&color);
            }
        }
        let mut zlib = vec![0x78, 0x01];
        let length = raw.len() as u16;
        zlib.push(1);
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(&raw);
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&8u32.to_be_bytes());
        ihdr.extend_from_slice(&8u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        push_chunk(&mut png, b"IHDR", &ihdr);
        push_chunk(&mut png, b"IDAT", &zlib);
        push_chunk(&mut png, b"IEND", &[]);
        png
    }

    fn push_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        png.extend_from_slice(kind);
        png.extend_from_slice(data);
        png.extend_from_slice(&[0, 0, 0, 0]);
    }

    fn adler32(data: &[u8]) -> u32 {
        let mut a = 1u32;
        let mut b = 0u32;
        for byte in data {
            a = (a + u32::from(*byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        (b << 16) | a
    }
}
