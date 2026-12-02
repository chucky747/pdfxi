//! Fill & Sign signature placement (A-25): typed name, freehand and image.
//!
//! Each mode places an annotation or page content on the active page and
//! commits it as one `DocumentSession::edit`, so it is undoable, saved and
//! reopened. This is Fill & Sign placement, not a certificate signature.
//!
//! The card is modal in intent: choosing a mode arms the page, a ghost follows
//! the pointer and a canvas click places the signature where the pointer is.
//! The card's own Place buttons keep the fixed bottom-right rectangle so a
//! keyboard user can place without aiming.

use std::path::PathBuf;

use pdfxi_edit::{ImageFormat, Point, Rect};

use super::capabilities::Capability;
use super::document_view::canvas_owns_canvas_pointer;
use crate::design::Palette;
use crate::ui::{AppCommand, HelpTopic, PdfxiApp};
use crate::{CanvasLayout, CanvasRect, TabId};

/// Width and height, in PDF points, of a placed signature.
pub(crate) const SIGNATURE_SIZE_PT: (f32, f32) = (220.0, 56.0);

/// The rectangle a signature click at `pointer` would occupy.
///
/// The signature is centred on the pointer and then slid inward so the whole
/// rectangle stays inside `visible`. At an edge the rectangle never shrinks and
/// never leaves the page; this is the same geometry the ghost preview draws and
/// the click commits, so what the user sees is what is written.
///
/// `visible` is the page's CropBox intersected with its MediaBox (the region
/// PDFium displays), in PDF user space (bottom-left origin). `pointer` is in the
/// same frame. A non-finite coordinate degrades to the visible origin, and a
/// visible area smaller than the signature anchors the rectangle at the origin
/// instead of producing an inverted one (a page that small cannot hold the
/// signature, and placement then reports the library's out-of-page error).
#[must_use]
pub fn signature_preview_rect(visible: Rect, pointer: Point, size: (f32, f32)) -> Rect {
    let width = if size.0.is_finite() {
        size.0.max(0.0)
    } else {
        0.0
    };
    let height = if size.1.is_finite() {
        size.1.max(0.0)
    } else {
        0.0
    };
    let clamp_axis = |value: f32, low: f32, high: f32| {
        if value.is_finite() {
            value.clamp(low, high.max(low))
        } else {
            low
        }
    };
    let px = clamp_axis(pointer.x, visible.x0(), visible.x1());
    let py = clamp_axis(pointer.y, visible.y0(), visible.y1());
    let x0 = clamp_axis(px - width / 2.0, visible.x0(), visible.x1() - width);
    let y0 = clamp_axis(py - height / 2.0, visible.y0(), visible.y1() - height);
    Rect::saturating(x0, y0, x0 + width, y0 + height)
}

/// Whether an armed signature card owns a canvas press.
///
/// A press inside the card's own window belongs to the card widgets, so the
/// canvas must not also place a signature under the button that was clicked.
#[must_use]
pub fn signature_placement_owns_press(armed: bool, inside_window: bool) -> bool {
    armed && !inside_window
}

/// The fixed bottom-right rectangle the card's Place buttons use.
fn default_placement_rect(visible: Rect) -> Result<Rect, String> {
    Rect::new(
        (visible.x1() - 36.0 - SIGNATURE_SIZE_PT.0).max(visible.x0()),
        visible.y0() + 36.0,
        visible.x1() - 36.0,
        visible.y0() + 36.0 + SIGNATURE_SIZE_PT.1,
    )
    .map_err(|error| error.to_string())
}

/// How the Place signature card builds the signature.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PlaceMode {
    /// A typed name stamp.
    #[default]
    Typed,
    /// A freehand ink signature.
    Drawn,
    /// An image signature.
    Image,
}

/// State of the Place signature card.
#[derive(Default)]
pub(crate) struct SignaturePlaceState {
    /// Whether the card is visible.
    pub(crate) open: bool,
    /// Tab the card was opened for.
    pub(crate) tab: Option<TabId>,
    /// Selected placement mode.
    pub(crate) mode: PlaceMode,
    /// Typed signer name.
    pub(crate) typed: String,
    /// Normalized freehand points (0..1 in the pad).
    pub(crate) draw_points: Vec<(f32, f32)>,
    /// Chosen image file.
    pub(crate) image_path: Option<PathBuf>,
    /// Typed placement error.
    pub(crate) error: Option<String>,
    /// Whether a page click places the signature right now.
    ///
    /// Set when the user chooses a mode in the card and cleared on open, close,
    /// a successful placement and any tool switch, so a stale ghost can never
    /// outlive the card.
    pub(crate) armed: bool,
    /// Screen rectangle of the card window in the last frame it was drawn.
    ///
    /// A press inside it belongs to the card controls, not to placement.
    pub(crate) window_rect: Option<egui::Rect>,
    /// Whether a canvas press was consumed by this card and the pointer is still
    /// held.
    ///
    /// While set, the canvas leaves form widgets alone so the release cannot
    /// also toggle or focus a field under the pointer: one press, one action.
    /// Cleared by the canvas on the matching release.
    pub(crate) press_held: bool,
}

impl PdfxiApp {
    /// Handle [`AppCommand::PlaceSignature`]: closed opens the card, open
    /// places the selected mode.
    pub(crate) fn handle_place_signature_command(&mut self) {
        if self.signature_place.open {
            match self.signature_place.mode {
                PlaceMode::Typed => self.place_typed_signature(),
                PlaceMode::Drawn => self.place_drawn_signature(),
                PlaceMode::Image => self.place_image_signature(),
            }
        } else {
            self.open_place_signature_dialog();
        }
    }

    /// Open the Place signature card for the active writable document.
    ///
    /// The pre-selected Type mode is armed immediately, so the on-page ghost
    /// previews the default placement before any extra click and a page click
    /// places straight away. The card's own buttons remain the alternative and
    /// still work while the page is armed.
    pub(crate) fn open_place_signature_dialog(&mut self) {
        if !self.capabilities.contains(Capability::Signing) {
            self.status = "Signature placement is not enabled in this build".to_owned();
            return;
        }
        let Some(id) = self.state.active_tab_id() else {
            self.status = "Open a document before placing a signature".to_owned();
            return;
        };
        if self.read_only_tabs.contains(&id) {
            self.status = "The document permissions do not allow changes".to_owned();
            return;
        }
        self.signature_place.open = true;
        self.signature_place.tab = Some(id);
        self.signature_place.mode = PlaceMode::Typed;
        self.signature_place.error = None;
        self.signature_place.draw_points.clear();
        self.signature_place.image_path = None;
        // Arm the pre-selected Type mode at once: the preview is available on
        // the first frame, and a click still places. Choosing another mode
        // re-arms it through `mode_chosen` below.
        self.signature_place.armed = true;
        self.signature_place.window_rect = None;
        self.signature_place.press_held = false;
        // One placement ghost at a time: opening this card disarms the comment
        // tool and drops any comment drag or selection.
        self.clear_comment_interaction();
        if self.signature_place.typed.trim().is_empty() {
            self.signature_place.typed = self.settings.display_name.clone();
        }
        self.status = "Place signature: click the page, or choose Draw or Image".to_owned();
    }

    /// Close the card without changing the document.
    pub(crate) fn close_place_signature_dialog(&mut self) {
        self.signature_place.open = false;
        self.signature_place.armed = false;
        self.signature_place.window_rect = None;
    }

    /// Disarm placement without closing the card (a tool switch, Escape).
    pub(crate) fn clear_signature_placement(&mut self) {
        self.signature_place.armed = false;
        self.signature_place.window_rect = None;
    }

    /// Whether the armed card targets the active document.
    #[must_use]
    pub(crate) fn signature_placement_armed(&self) -> bool {
        self.signature_place.open
            && self.signature_place.armed
            && self.signature_place.tab.is_some()
            && self.signature_place.tab == self.state.active_tab_id()
    }

    /// The writable document, active page and visible CropBox for a placement.
    fn placement_document(&self) -> Result<(TabId, usize, Rect, pdfxi_core::Document), String> {
        let Some(id) = self.state.active_tab_id() else {
            return Err("Open a document first".to_owned());
        };
        if self.signature_place.tab != Some(id) {
            return Err("The signature card belongs to another tab".to_owned());
        }
        if self.read_only_tabs.contains(&id) {
            return Err("The document permissions do not allow changes".to_owned());
        }
        let session = self
            .sessions
            .get(&id)
            .ok_or_else(|| "The document has no open session".to_owned())?;
        let page = self.state.active_tab().map_or(0, |tab| tab.current_page());
        // PDFium displays the CropBox, not the MediaBox, so the card's default
        // corner and a click clamp must use the same visible region.
        let visible = self
            .page_crop_rect(page)
            .ok_or_else(|| "The page has no readable crop box".to_owned())?;
        Ok((id, page, visible, session.document().clone()))
    }

    /// Shared writable target at the card's default bottom-right rectangle.
    fn placement_target(&self) -> Result<(TabId, usize, Rect, pdfxi_core::Document), String> {
        let (id, page, visible, document) = self.placement_document()?;
        Ok((id, page, default_placement_rect(visible)?, document))
    }

    /// Shared writable target at an explicit page and rectangle (canvas click).
    fn placement_target_at(
        &self,
        page: usize,
        rect: Rect,
    ) -> Result<(TabId, usize, Rect, pdfxi_core::Document), String> {
        let (id, _active_page, _media, document) = self.placement_document()?;
        Ok((id, page, rect, document))
    }

    /// Map a page-local point (top-left origin) into screen coordinates.
    ///
    /// Uses the same rotation-aware transform as [`Self::page_local_screen_rect`]
    /// so a ghost drawn from page points lines up on a turned page.
    fn page_local_screen_point(
        &self,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
        page: usize,
        x: f32,
        y: f32,
    ) -> Option<egui::Pos2> {
        let mapped = layout.page_rect_to_canvas(page, CanvasRect::new(x, y, 0.0, 0.0))?;
        Some(egui::pos2(
            origin.x + mapped.x - self.scroll_x + pad_x,
            origin.y + mapped.y - self.scroll_y,
        ))
    }

    /// The page and PDF rectangle a pointer at `pos` would place a signature at.
    ///
    /// Maps the screen position through the same page mapping the raster and
    /// comment overlays use, then clamps with [`signature_preview_rect`] against
    /// the visible CropBox. The pointer is converted through
    /// [`PdfxiApp::page_local_to_pdf`], so the CropBox origin and the page's own
    /// `/Rotate` land the rectangle under the pointer. Returns `None` when the
    /// pointer is not over a laid-out page.
    fn signature_target_at(
        &self,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
        pos: egui::Pos2,
    ) -> Option<(usize, Rect)> {
        let point = crate::ui::screen_to_canvas(pos, origin, self.scroll_x - pad_x, self.scroll_y);
        let (page, x_down, y_down) = layout.page_point(point)?;
        let visible = self.page_crop_rect(page)?;
        let pointer = self.page_local_to_pdf(page, x_down, y_down)?;
        Some((
            page,
            signature_preview_rect(visible, pointer, SIGNATURE_SIZE_PT),
        ))
    }

    /// Whether the card's own window covers `pos`.
    ///
    /// The canvas asks this before any pointer branch, so pressing or dragging
    /// the card never also selects, drags or places something behind it.
    #[must_use]
    pub(crate) fn signature_card_owns_pointer(&self, pos: Option<egui::Pos2>) -> bool {
        self.signature_place.open
            && pos.is_some_and(|pos| {
                self.signature_place
                    .window_rect
                    .is_some_and(|rect| rect.contains(pos))
            })
    }

    /// Place the armed signature at a canvas press, consuming the press.
    ///
    /// Returns `true` when the press belonged to the signature card: either it
    /// landed on a page and a placement ran, or it landed on the card's own
    /// window. A placement error is shown on the card and keeps it open.
    pub(crate) fn signature_place_press(
        &mut self,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
        pointer: Option<egui::Pos2>,
    ) -> bool {
        if !self.signature_placement_armed() {
            return false;
        }
        let Some(pos) = pointer else {
            return false;
        };
        let inside_window = self
            .signature_place
            .window_rect
            .is_some_and(|rect| rect.contains(pos));
        if !signature_placement_owns_press(true, inside_window) {
            // The card owns a press inside its own window: it must not also
            // start a text selection or place a comment behind the card.
            self.signature_place.press_held = true;
            return true;
        }
        let Some((page, rect)) = self.signature_target_at(layout, origin, pad_x, pos) else {
            return false;
        };
        // Hold the gesture until release so the canvas can keep form widgets
        // (which react on release) from acting on the same click.
        self.signature_place.press_held = true;
        let _ = match self.signature_place.mode {
            PlaceMode::Typed => self.place_typed_signature_at(page, rect),
            PlaceMode::Drawn => self.place_drawn_signature_at(page, rect),
            PlaceMode::Image => self.place_image_signature_at(page, rect),
        };
        true
    }

    /// Draw the armed signature ghost and set the placement cursor.
    ///
    /// The ghost is the real 220x56 pt rectangle, clipped to the page, with the
    /// typed name, the normalized freehand polyline or a framed placeholder.
    /// No file is read here: an image signature previews as a frame.
    pub(crate) fn signature_preview_ui(
        &self,
        ui: &egui::Ui,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
    ) {
        if !self.signature_placement_armed() {
            return;
        }
        let Some(pos) = ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .or_else(|| input.pointer.interact_pos())
        }) else {
            return;
        };
        // BUG-018/BUG-032: the ghost and its crosshair are canvas cues, so a
        // position an overlay window owns (Help, a card) or a shell bar/panel
        // outside the visible canvas (BUG-032) gets neither even when a page
        // lies behind it.
        if !canvas_owns_canvas_pointer(ui, Some(pos)) {
            return;
        }
        let inside_window = self
            .signature_place
            .window_rect
            .is_some_and(|rect| rect.contains(pos));
        if !signature_placement_owns_press(true, inside_window) {
            return;
        }
        let Some((page, rect)) = self.signature_target_at(layout, origin, pad_x, pos) else {
            return;
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let Some(local) = self.page_pdf_rect_to_local(page, rect) else {
            return;
        };
        let Some(ghost) = self.page_local_screen_rect(layout, origin, pad_x, page, local) else {
            return;
        };
        let palette = Palette::for_mode(self.theme);
        let clip = self
            .page_screen_rect(layout, origin, pad_x, page)
            .intersect(ui.clip_rect());
        let painter = ui.painter().with_clip_rect(clip);
        painter.rect(
            ghost,
            3.0,
            egui::Color32::from_rgba_unmultiplied(255, 209, 26, 40),
            egui::Stroke::new(1.5_f32, palette.accent),
            egui::StrokeKind::Outside,
        );
        match self.signature_place.mode {
            PlaceMode::Typed => {
                let typed = self.signature_place.typed.trim();
                let text = if typed.is_empty() { "Signature" } else { typed };
                let size = (ghost.height() * 0.5).clamp(7.0, 42.0);
                painter.text(
                    egui::pos2(ghost.left() + 10.0, ghost.center().y),
                    egui::Align2::LEFT_CENTER,
                    text,
                    egui::FontId::proportional(size),
                    palette.text,
                );
            }
            PlaceMode::Drawn => {
                // Map every pad point through the page transform so the ghost
                // stroke matches the committed ink on a rotated page too.
                let points: Vec<egui::Pos2> = self
                    .signature_place
                    .draw_points
                    .iter()
                    .filter_map(|(nx, ny)| {
                        self.page_local_screen_point(
                            layout,
                            origin,
                            pad_x,
                            page,
                            local.x + nx * local.width,
                            local.y + ny * local.height,
                        )
                    })
                    .collect();
                if points.len() >= 2 {
                    painter.add(egui::Shape::line(
                        points,
                        egui::Stroke::new(1.5_f32, palette.text),
                    ));
                }
            }
            PlaceMode::Image => {
                painter.text(
                    ghost.center(),
                    egui::Align2::CENTER_CENTER,
                    "Image signature",
                    egui::FontId::proportional((ghost.height() * 0.3).clamp(7.0, 20.0)),
                    palette.text,
                );
            }
        }
    }

    /// Commit a placed signature as one undoable session edit.
    fn commit_placement(
        &mut self,
        id: TabId,
        candidate: pdfxi_core::Document,
    ) -> Result<(), String> {
        self.sessions
            .get_mut(&id)
            .ok_or_else(|| "The document has no open session".to_owned())?
            .edit(|document| {
                *document = candidate;
                Ok(())
            })
            .map_err(|error| error.to_string())?;
        self.after_session_edit(id);
        Ok(())
    }

    /// Place the typed name as an `Approved` stamp on the active page.
    pub(crate) fn place_typed_signature(&mut self) {
        let _ = self.place_selected(PlaceMode::Typed, None);
    }

    /// Place the typed name at an explicit page rectangle (canvas click).
    pub(crate) fn place_typed_signature_at(
        &mut self,
        page: usize,
        rect: Rect,
    ) -> Result<usize, String> {
        self.place_selected(PlaceMode::Typed, Some((page, rect)))
    }

    fn place_typed_signature_impl(&mut self, at: Option<(usize, Rect)>) -> Result<usize, String> {
        let text = self.signature_place.typed.trim().to_owned();
        if text.is_empty() {
            return Err("Type a signature name first".to_owned());
        }
        let author = self.settings.display_name.clone();
        let (id, page, rect, mut candidate) = match at {
            Some((page, rect)) => self.placement_target_at(page, rect)?,
            None => self.placement_target()?,
        };
        // "Approved" is a standard /Name; the typed text is the visible label.
        pdfxi_edit::add_stamp(&mut candidate, page, rect, "Approved", &text, &author)
            .map_err(|error| error.to_string())?;
        self.commit_placement(id, candidate)?;
        Ok(page)
    }

    /// Place the freehand pad as an `/Ink` annotation on the active page.
    pub(crate) fn place_drawn_signature(&mut self) {
        let _ = self.place_selected(PlaceMode::Drawn, None);
    }

    /// Place the freehand pad at an explicit page rectangle (canvas click).
    pub(crate) fn place_drawn_signature_at(
        &mut self,
        page: usize,
        rect: Rect,
    ) -> Result<usize, String> {
        self.place_selected(PlaceMode::Drawn, Some((page, rect)))
    }

    fn place_drawn_signature_impl(&mut self, at: Option<(usize, Rect)>) -> Result<usize, String> {
        if self.signature_place.draw_points.len() < 2 {
            return Err("Draw a signature first".to_owned());
        }
        let author = self.settings.display_name.clone();
        let (id, page, rect, mut candidate) = match at {
            Some((page, rect)) => self.placement_target_at(page, rect)?,
            None => self.placement_target()?,
        };
        // Pad points are normalized with y increasing downward in the displayed
        // frame. Map that frame back through the page's CropBox and intrinsic
        // rotation, so the committed stroke appears where the ghost drew it on
        // a cropped or `/Rotate`d page.
        let local = self
            .page_pdf_rect_to_local(page, rect)
            .ok_or_else(|| "The page frame is not readable".to_owned())?;
        let points: Vec<Point> = self
            .signature_place
            .draw_points
            .iter()
            .map(|(nx, ny)| {
                self.page_local_to_pdf(
                    page,
                    local.x + nx * local.width,
                    local.y + ny * local.height,
                )
            })
            .collect::<Option<Vec<Point>>>()
            .ok_or_else(|| "A signature point is not a finite page position".to_owned())?;
        pdfxi_edit::add_ink(
            &mut candidate,
            page,
            &[points],
            1.5_f32,
            "Signature",
            &author,
        )
        .map_err(|error| error.to_string())?;
        self.commit_placement(id, candidate)?;
        Ok(page)
    }

    /// Choose a PNG or JPEG image for the Image mode.
    pub(crate) fn choose_signature_image(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Image", &["png", "jpg", "jpeg"])
            .pick_file()
        {
            self.signature_place.image_path = Some(path);
            self.signature_place.error = None;
        }
    }

    /// Place the chosen image as page content on the active page.
    pub(crate) fn place_image_signature(&mut self) {
        let _ = self.place_selected(PlaceMode::Image, None);
    }

    /// Place the chosen image at an explicit page rectangle (canvas click).
    pub(crate) fn place_image_signature_at(
        &mut self,
        page: usize,
        rect: Rect,
    ) -> Result<usize, String> {
        self.place_selected(PlaceMode::Image, Some((page, rect)))
    }

    fn place_image_signature_impl(&mut self, at: Option<(usize, Rect)>) -> Result<usize, String> {
        let path = self
            .signature_place
            .image_path
            .clone()
            .ok_or_else(|| "Choose an image first".to_owned())?;
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        let format = if bytes.starts_with(b"\x89PNG") {
            ImageFormat::Png
        } else if bytes.starts_with(&[0xFF, 0xD8]) {
            ImageFormat::Jpeg
        } else {
            return Err("Choose a PNG or JPEG image".to_owned());
        };
        let (id, page, rect, mut candidate) = match at {
            Some((page, rect)) => self.placement_target_at(page, rect)?,
            None => self.placement_target()?,
        };
        pdfxi_edit::add_image(&mut candidate, page, rect, &bytes, format)
            .map_err(|error| error.to_string())?;
        self.commit_placement(id, candidate)?;
        Ok(page)
    }

    /// Place the selected mode and close the card on success.
    ///
    /// `at` is the explicit page rectangle from a canvas click; `None` uses the
    /// card's fixed bottom-right rectangle. A failure leaves the card open with
    /// the message on it, so the user can correct the input.
    fn place_selected(
        &mut self,
        mode: PlaceMode,
        at: Option<(usize, Rect)>,
    ) -> Result<usize, String> {
        let result = match mode {
            PlaceMode::Typed => self.place_typed_signature_impl(at),
            PlaceMode::Drawn => self.place_drawn_signature_impl(at),
            PlaceMode::Image => self.place_image_signature_impl(at),
        };
        match result {
            Ok(page) => {
                self.signature_place.open = false;
                self.signature_place.armed = false;
                self.signature_place.window_rect = None;
                self.signature_place.error = None;
                if mode == PlaceMode::Drawn {
                    self.signature_place.draw_points.clear();
                }
                let label = match mode {
                    PlaceMode::Typed => "typed",
                    PlaceMode::Drawn => "drawn",
                    PlaceMode::Image => "image",
                };
                self.status = format!("Placed {label} signature on page {}", page + 1);
                Ok(page)
            }
            Err(error) => {
                self.signature_place.error = Some(error.clone());
                Err(error)
            }
        }
    }

    /// Draw the Place signature card.
    pub(crate) fn place_signature_dialog_ui(&mut self, ctx: &egui::Context) {
        if !self.signature_place.open {
            return;
        }
        let mut open = true;
        let mut place = false;
        let mut choose_image = false;
        let mut mode_chosen = false;
        let mut help = false;
        let window = egui::Window::new("Place signature")
            .open(&mut open)
            .resizable(false)
            .default_width(340.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    mode_chosen |= ui
                        .selectable_value(&mut self.signature_place.mode, PlaceMode::Typed, "Type")
                        .clicked();
                    mode_chosen |= ui
                        .selectable_value(&mut self.signature_place.mode, PlaceMode::Drawn, "Draw")
                        .clicked();
                    mode_chosen |= ui
                        .selectable_value(&mut self.signature_place.mode, PlaceMode::Image, "Image")
                        .clicked();
                });
                ui.separator();
                ui.label(
                    egui::RichText::new(
                        "Image signatures are placed as page content and cannot be dragged.",
                    )
                    .small(),
                );
                match self.signature_place.mode {
                    PlaceMode::Typed => {
                        ui.label("Signature name");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.signature_place.typed)
                                .hint_text("Type your name")
                                .desired_width(260.0),
                        );
                        if ui
                            .add_enabled(
                                !self.signature_place.typed.trim().is_empty(),
                                egui::Button::new("Place typed signature"),
                            )
                            .clicked()
                        {
                            place = true;
                        }
                    }
                    PlaceMode::Drawn => {
                        ui.label("Draw your signature in the box");
                        let (response, painter) =
                            ui.allocate_painter(egui::vec2(260.0, 80.0), egui::Sense::drag());
                        let pad = response.rect;
                        painter.rect_filled(pad, 4.0, ui.visuals().extreme_bg_color);
                        if response.dragged()
                            && let Some(pos) = response.interact_pointer_pos()
                        {
                            let nx = ((pos.x - pad.left()) / pad.width()).clamp(0.0, 1.0);
                            let ny = ((pos.y - pad.top()) / pad.height()).clamp(0.0, 1.0);
                            let last = self.signature_place.draw_points.last().copied();
                            if last.is_none_or(|(lx, ly)| (lx - nx).abs() + (ly - ny).abs() > 0.002)
                            {
                                self.signature_place.draw_points.push((nx, ny));
                            }
                        }
                        if self.signature_place.draw_points.len() >= 2 {
                            let points: Vec<egui::Pos2> = self
                                .signature_place
                                .draw_points
                                .iter()
                                .map(|(x, y)| {
                                    egui::pos2(
                                        pad.left() + x * pad.width(),
                                        pad.top() + y * pad.height(),
                                    )
                                })
                                .collect();
                            painter.add(egui::Shape::line(
                                points,
                                egui::Stroke::new(1.5_f32, ui.visuals().text_color()),
                            ));
                        }
                        if ui
                            .add_enabled(
                                self.signature_place.draw_points.len() >= 2,
                                egui::Button::new("Place drawn signature"),
                            )
                            .clicked()
                        {
                            place = true;
                        }
                    }
                    PlaceMode::Image => {
                        if ui.button("Choose image...").clicked() {
                            choose_image = true;
                        }
                        if let Some(path) = &self.signature_place.image_path {
                            ui.label(path.file_name().map_or_else(
                                || path.display().to_string(),
                                |name| name.to_string_lossy().into_owned(),
                            ));
                        }
                        if ui
                            .add_enabled(
                                self.signature_place.image_path.is_some(),
                                egui::Button::new("Place image signature"),
                            )
                            .clicked()
                        {
                            place = true;
                        }
                    }
                }
                if let Some(error) = &self.signature_place.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                if ui.button("Signature placement help").clicked() {
                    help = true;
                }
            });
        if let Some(response) = window {
            self.signature_place.window_rect = Some(response.response.rect);
        }
        if mode_chosen {
            self.signature_place.armed = true;
            self.status = "Click on the page to place the signature".to_owned();
        }
        if !open {
            self.close_place_signature_dialog();
        }
        if choose_image {
            self.choose_signature_image();
        }
        if help {
            // Help draws above the card; the card and its mode stay as they are.
            self.open_help_topic(HelpTopic::PlaceSignature);
        }
        if place {
            self.dispatch(AppCommand::PlaceSignature, Some(ctx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use pdfxi_document::DocumentSession;
    use pdfxi_edit::{AnnotationKind, AnnotationView, list_annotations};

    fn excel_fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
    }

    fn temp_dir() -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/place");
        std::fs::create_dir_all(&dir).expect("create the temp directory");
        dir
    }

    fn letter() -> Rect {
        Rect::new(0.0, 0.0, 612.0, 792.0).expect("letter media box")
    }

    fn near(actual: f32, expected: f32) -> bool {
        (actual - expected).abs() < 0.02
    }

    fn first_of_kind(views: &[AnnotationView], kind: AnnotationKind) -> &AnnotationView {
        views
            .iter()
            .find(|view| view.kind == Some(kind))
            .expect("the placed annotation is listed")
    }

    /// Open a document with the Place signature card open on page 1.
    fn app_with_card() -> (PdfxiApp, crate::TabId) {
        let mut app = PdfxiApp::new();
        app.open_document(&excel_fixture());
        let id = app.state.active_tab_id().expect("the fixture opens");
        app.dispatch(AppCommand::PlaceSignature, None);
        assert!(app.signature_place.open);
        (app, id)
    }

    #[test]
    fn signature_preview_rect_clamps_at_all_four_edges() {
        let media = letter();
        let size = SIGNATURE_SIZE_PT;

        let centre = signature_preview_rect(media, Point::new(306.0, 396.0), size);
        assert!(near(centre.x0(), 196.0) && near(centre.y0(), 368.0));
        assert!(near(centre.width(), 220.0) && near(centre.height(), 56.0));

        let left = signature_preview_rect(media, Point::new(0.0, 396.0), size);
        assert!(near(left.x0(), 0.0), "the left edge stops at the media box");
        assert!(near(left.x1(), 220.0), "the rectangle keeps its width");

        let right = signature_preview_rect(media, Point::new(612.0, 396.0), size);
        assert!(near(right.x1(), 612.0));
        assert!(near(right.x0(), 392.0));

        let bottom = signature_preview_rect(media, Point::new(306.0, 0.0), size);
        assert!(near(bottom.y0(), 0.0));
        assert!(near(bottom.y1(), 56.0));

        let top = signature_preview_rect(media, Point::new(306.0, 792.0), size);
        assert!(near(top.y1(), 792.0));
        assert!(near(top.y0(), 736.0));

        let corner = signature_preview_rect(media, Point::new(0.0, 0.0), size);
        assert!(near(corner.x0(), 0.0) && near(corner.y0(), 0.0));
        assert!(near(corner.x1(), 220.0) && near(corner.y1(), 56.0));

        for rect in [centre, left, right, bottom, top, corner] {
            assert!(rect.x0() >= media.x0() && rect.x1() <= media.x1());
            assert!(rect.y0() >= media.y0() && rect.y1() <= media.y1());
        }
    }

    #[test]
    fn signature_preview_rect_respects_a_media_box_that_starts_away_from_zero() {
        let media = Rect::new(100.0, 50.0, 500.0, 650.0).expect("offset media box");
        let rect = signature_preview_rect(media, Point::new(100.0, 650.0), SIGNATURE_SIZE_PT);
        assert!(near(rect.x0(), 100.0) && near(rect.y1(), 650.0));
        assert!(near(rect.x1(), 320.0) && near(rect.y0(), 594.0));

        // A non-finite pointer degrades to the media origin instead of a NaN box.
        let nan = signature_preview_rect(media, Point::new(f32::NAN, f32::NAN), SIGNATURE_SIZE_PT);
        assert!(nan.x0().is_finite() && nan.y0().is_finite());
        assert!(near(nan.x0(), 100.0) && near(nan.y0(), 50.0));
    }

    #[test]
    fn a_press_inside_the_card_window_does_not_place() {
        assert!(!signature_placement_owns_press(true, true));
        assert!(signature_placement_owns_press(true, false));
        assert!(!signature_placement_owns_press(false, false));
    }

    /// Opening the card arms the pre-selected Type mode, so the ghost is live
    /// before another click and a first page click already places.
    #[test]
    fn opening_the_card_arms_type_and_a_first_page_click_places() {
        let (mut app, id) = app_with_card();
        assert_eq!(app.signature_place.mode, PlaceMode::Typed);
        assert!(
            app.signature_placement_armed(),
            "the pre-selected Type mode is armed on open"
        );
        app.signature_place.typed = "Ada Lovelace".to_owned();
        let layout = crate::CanvasLayout::standard(
            crate::ViewMode::SinglePage,
            crate::Zoom::Custom(1.0),
            crate::CanvasSize::new(800.0, 900.0),
            &[crate::PageSize::new(612.0, 792.0)],
        );
        let page = layout.pages()[0].rect;
        let pos = egui::pos2(page.x + page.width / 2.0, page.y + page.height / 2.0);
        app.signature_place.window_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(10.0, 10.0),
        ));
        assert!(
            app.signature_place_press(&layout, egui::Pos2::ZERO, 0.0, Some(pos)),
            "no extra mode click is needed before the first placement"
        );
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        assert_eq!(
            first_of_kind(&views, AnnotationKind::Stamp).contents,
            "Ada Lovelace"
        );
    }

    /// The open card shows the image limitation in its own text.
    #[test]
    fn the_open_card_states_the_image_placement_limit() {
        let (app, _id) = app_with_card();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_state(|ctx, app| app.place_signature_dialog_ui(ctx), app);
        harness.run();
        harness.get_by_label_contains(
            "Image signatures are placed as page content and cannot be dragged.",
        );
        assert!(harness.state().signature_place.armed);
    }

    /// A press suppresses form widgets; an open card on its own does not.
    #[test]
    fn form_widgets_are_suppressed_by_a_press_not_by_the_card_lifetime() {
        let (mut app, _id) = app_with_card();
        assert!(
            app.canvas_form_widgets_active(),
            "an armed open card must leave the page's fields usable"
        );
        app.signature_place.press_held = true;
        assert!(
            !app.canvas_form_widgets_active(),
            "a held press hides fields"
        );
        app.signature_place.press_held = false;
        app.comments.press_held = true;
        assert!(
            !app.canvas_form_widgets_active(),
            "a comment press hides fields"
        );
        app.comments.press_held = false;
        assert!(app.canvas_form_widgets_active());
    }

    #[test]
    fn the_card_window_owns_pointer_gestures_over_it() {
        let (mut app, _id) = app_with_card();
        let card = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(300.0, 200.0));
        app.signature_place.window_rect = Some(card);
        assert!(app.signature_card_owns_pointer(Some(egui::pos2(50.0, 60.0))));
        assert!(!app.signature_card_owns_pointer(Some(egui::pos2(500.0, 600.0))));
        assert!(!app.signature_card_owns_pointer(None));

        app.close_place_signature_dialog();
        assert!(
            !app.signature_card_owns_pointer(Some(egui::pos2(50.0, 60.0))),
            "a closed card owns nothing"
        );
    }

    #[test]
    fn place_signature_card_has_a_named_help_control_that_opens_its_topic() {
        let (app, _id) = app_with_card();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_state(|ctx, app| app.place_signature_dialog_ui(ctx), app);
        harness.run();
        harness.get_by_label("Signature placement help").click();
        harness.run();

        assert!(harness.state().help_open());
        assert_eq!(
            harness.state().help_topic(),
            Some(HelpTopic::PlaceSignature)
        );
        assert!(
            harness.state().signature_place.open,
            "opening Help must leave the placement card open"
        );
    }

    #[test]
    fn opening_closing_and_switching_tools_disarm_the_page() {
        let (mut app, _id) = app_with_card();
        let card_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(10.0, 10.0));

        app.signature_place.armed = true;
        app.signature_place.window_rect = Some(card_rect);
        app.select_tool(crate::Toolset::TextSelection);
        assert!(!app.signature_place.armed, "a tool switch disarms the page");
        assert!(app.signature_place.window_rect.is_none());

        app.signature_place.armed = true;
        app.open_place_signature_dialog();
        assert!(
            app.signature_place.armed,
            "opening arms the pre-selected Type mode so the preview is immediate"
        );
        assert_eq!(app.signature_place.mode, PlaceMode::Typed);
        assert!(app.signature_placement_armed());
        assert!(app.signature_place.window_rect.is_none());

        app.signature_place.armed = true;
        app.signature_place.window_rect = Some(card_rect);
        app.clear_selection();
        assert!(!app.signature_place.armed, "Escape disarms the page");
        assert!(app.signature_place.window_rect.is_none());

        app.signature_place.armed = true;
        app.signature_place.window_rect = Some(card_rect);
        app.close_place_signature_dialog();
        assert!(!app.signature_place.armed, "closing disarms the page");
        assert!(app.signature_place.window_rect.is_none());
    }

    #[test]
    fn a_canvas_click_places_the_typed_signature_under_the_rotated_offset_pointer() {
        use crate::ui::shell::session::test_support;
        let viewport = crate::CanvasSize::new(1200.0, 900.0);
        let origin = egui::Pos2::ZERO;
        let media = test_support::media_rect(test_support::OFFSET_MEDIA);
        let default = default_placement_rect(media).expect("default rect");
        for (zoom, rotation) in [
            (1.0_f32, crate::Rotation::Deg0),
            (1.75, crate::Rotation::Deg0),
            (1.0, crate::Rotation::Deg90),
            (1.75, crate::Rotation::Deg90),
        ] {
            let (mut app, id) = test_support::app_with_media(
                test_support::OFFSET_MEDIA,
                crate::Zoom::custom(zoom),
                rotation,
            );
            app.open_place_signature_dialog();
            app.signature_place.typed = "Ada Lovelace".to_owned();
            app.signature_place.armed = true;
            app.signature_place.window_rect = None;

            let layout = crate::ui::layout_for_state(app.state(), viewport, &app.page_sizes)
                .expect("the page lays out");
            let pad_x = crate::ui::canvas_pad_x(&layout, viewport);
            let geometry = layout.page(0).expect("page 0");
            let local = (300.0_f32, 400.0_f32);
            let (dx, dy) = crate::canvas::rotate_point(
                local.0,
                local.1,
                geometry.width_pt,
                geometry.height_pt,
                geometry.rotation,
            );
            let screen = egui::pos2(
                origin.x + geometry.rect.x + dx * geometry.scale - app.scroll_x + pad_x,
                origin.y + geometry.rect.y + dy * geometry.scale - app.scroll_y,
            );

            let (page, ghost) = app
                .signature_target_at(&layout, origin, pad_x, screen)
                .expect("the pointer is over the page");
            let expected =
                signature_preview_rect(media, Point::new(320.0, 422.0), SIGNATURE_SIZE_PT);
            assert!(
                near(ghost.x0(), expected.x0())
                    && near(ghost.y0(), expected.y0())
                    && near(ghost.x1(), expected.x1())
                    && near(ghost.y1(), expected.y1()),
                "ghost {ghost:?} != expected {expected:?} at {zoom} {rotation:?}"
            );
            assert_ne!(
                (ghost.x0(), ghost.y0()),
                (default.x0(), default.y0()),
                "the click path must not fall back to the fixed corner"
            );

            assert!(
                app.signature_place_press(&layout, origin, pad_x, Some(screen)),
                "the canvas press places the signature"
            );
            let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
                .expect("annotations read");
            let stamp = first_of_kind(&views, AnnotationKind::Stamp);
            assert!(
                near(stamp.rect.x0(), ghost.x0())
                    && near(stamp.rect.y0(), ghost.y0())
                    && near(stamp.rect.x1(), ghost.x1())
                    && near(stamp.rect.y1(), ghost.y1()),
                "committed {:?} != ghost {:?} at {zoom} {rotation:?}",
                stamp.rect,
                ghost
            );

            // The overlay maps the committed rect back under the pointer, so a
            // /Rotate 90 page lands where the user clicked.
            let local_rect = app
                .page_pdf_rect_to_local(page, stamp.rect)
                .expect("the stamp maps back");
            let mapped = layout
                .page_rect_to_canvas(page, local_rect)
                .expect("the stamp maps to the canvas");
            let pointer =
                crate::ui::screen_to_canvas(screen, origin, app.scroll_x - pad_x, app.scroll_y);
            assert!(
                (mapped.x + mapped.width * 0.5 - pointer.x).abs() < 1.0
                    && (mapped.y + mapped.height * 0.5 - pointer.y).abs() < 1.0,
                "the placed rect must land under the pointer at {zoom} {rotation:?}: \
                 mapped centre {:?} vs pointer {:?}",
                (
                    mapped.x + mapped.width * 0.5,
                    mapped.y + mapped.height * 0.5
                ),
                (pointer.x, pointer.y)
            );
        }
    }

    /// T-0445/BUG-034: on a page whose CropBox is inset and whose own `/Rotate`
    /// is 90, a pointer at a known canvas point maps through the CropBox origin
    /// and the intrinsic rotation; the ghost and the committed stamp share that
    /// rectangle and stay inside the crop.
    #[test]
    fn a_canvas_click_maps_through_the_crop_box_on_an_intrinsic_rotate_90_page() {
        use crate::ui::shell::session::test_support;
        let viewport = crate::CanvasSize::new(1200.0, 900.0);
        let origin = egui::Pos2::ZERO;
        let media = [0, 0, 612, 792];
        let crop = [50, 60, 562, 732];
        let (mut app, id) = test_support::app_with_boxes(
            media,
            Some(crop),
            90,
            crate::Zoom::custom(1.0),
            crate::Rotation::Deg0,
        );
        app.open_place_signature_dialog();
        app.signature_place.typed = "Ada Lovelace".to_owned();
        app.signature_place.armed = true;
        app.signature_place.window_rect = None;

        let layout = crate::ui::layout_for_state(app.state(), viewport, &app.page_sizes)
            .expect("the page lays out");
        let pad_x = crate::ui::canvas_pad_x(&layout, viewport);
        let geometry = layout.page(0).expect("page 0");
        // PDFium reports the CropBox (512 x 672) swapped by the page `/Rotate`.
        assert!((geometry.width_pt - 672.0).abs() < 0.01);
        assert!((geometry.height_pt - 512.0).abs() < 0.01);
        let local = (200.0_f32, 300.0_f32);
        let (dx, dy) = crate::canvas::rotate_point(
            local.0,
            local.1,
            geometry.width_pt,
            geometry.height_pt,
            geometry.rotation,
        );
        let screen = egui::pos2(
            origin.x + geometry.rect.x + dx * geometry.scale - app.scroll_x + pad_x,
            origin.y + geometry.rect.y + dy * geometry.scale - app.scroll_y,
        );

        let (page, ghost) = app
            .signature_target_at(&layout, origin, pad_x, screen)
            .expect("the pointer is over the page");
        // Displayed (200, 300) is PDF (350, 260) after the CropBox origin and
        // the inverse intrinsic quarter turn.
        let expected = signature_preview_rect(
            test_support::visible_rect(Some(crop), media),
            Point::new(350.0, 260.0),
            SIGNATURE_SIZE_PT,
        );
        assert_eq!(expected, Rect::saturating(240.0, 232.0, 460.0, 288.0));
        assert!(
            near(ghost.x0(), expected.x0())
                && near(ghost.y0(), expected.y0())
                && near(ghost.x1(), expected.x1())
                && near(ghost.y1(), expected.y1()),
            "ghost {ghost:?} != expected {expected:?}"
        );

        assert!(
            app.signature_place_press(&layout, origin, pad_x, Some(screen)),
            "the canvas press places the signature"
        );
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let stamp = first_of_kind(&views, AnnotationKind::Stamp);
        assert!(
            near(stamp.rect.x0(), ghost.x0())
                && near(stamp.rect.y0(), ghost.y0())
                && near(stamp.rect.x1(), ghost.x1())
                && near(stamp.rect.y1(), ghost.y1()),
            "committed {:?} != ghost {:?}",
            stamp.rect,
            ghost
        );
        assert!(
            stamp.rect.x0() >= 50.0 && stamp.rect.x1() <= 562.0,
            "the stamp must stay inside the CropBox x range: {:?}",
            stamp.rect
        );
        assert!(
            stamp.rect.y0() >= 60.0 && stamp.rect.y1() <= 732.0,
            "the stamp must stay inside the CropBox y range: {:?}",
            stamp.rect
        );

        // The ghost's local rectangle maps back under the pointer.
        let local_rect = app
            .page_pdf_rect_to_local(page, stamp.rect)
            .expect("the stamp maps back");
        assert!(
            (local_rect.x + local_rect.width * 0.5 - local.0).abs() < 0.05
                && (local_rect.y + local_rect.height * 0.5 - local.1).abs() < 0.05,
            "the placed rect centre {:?} must be the pointer {local:?}",
            (
                local_rect.x + local_rect.width * 0.5,
                local_rect.y + local_rect.height * 0.5
            )
        );
    }

    #[test]
    fn a_drawn_click_ghost_matches_the_committed_ink_rect() {
        use crate::ui::shell::session::test_support;
        let viewport = crate::CanvasSize::new(1200.0, 900.0);
        let origin = egui::Pos2::ZERO;
        for rotation in [crate::Rotation::Deg0, crate::Rotation::Deg90] {
            let (mut app, id) = test_support::app_with_media(
                test_support::OFFSET_MEDIA,
                crate::Zoom::custom(1.0),
                rotation,
            );
            app.open_place_signature_dialog();
            app.signature_place.mode = PlaceMode::Drawn;
            app.signature_place.draw_points = vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
            app.signature_place.armed = true;
            app.signature_place.window_rect = None;

            let layout = crate::ui::layout_for_state(app.state(), viewport, &app.page_sizes)
                .expect("the page lays out");
            let pad_x = crate::ui::canvas_pad_x(&layout, viewport);
            let geometry = layout.page(0).expect("page 0");
            let (dx, dy) = crate::canvas::rotate_point(
                300.0,
                400.0,
                geometry.width_pt,
                geometry.height_pt,
                geometry.rotation,
            );
            let screen = egui::pos2(
                origin.x + geometry.rect.x + dx * geometry.scale - app.scroll_x + pad_x,
                origin.y + geometry.rect.y + dy * geometry.scale - app.scroll_y,
            );
            let (_, ghost) = app
                .signature_target_at(&layout, origin, pad_x, screen)
                .expect("the pointer is over the page");
            assert!(app.signature_place_press(&layout, origin, pad_x, Some(screen)));

            let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
                .expect("annotations read");
            let ink = first_of_kind(&views, AnnotationKind::Pencil);
            assert!(
                (ink.rect.x0() - ghost.x0()).abs() < 2.0
                    && (ink.rect.y0() - ghost.y0()).abs() < 2.0
                    && (ink.rect.x1() - ghost.x1()).abs() < 2.0
                    && (ink.rect.y1() - ghost.y1()).abs() < 2.0,
                "drawn ink {:?} != ghost {ghost:?} at {rotation:?}",
                ink.rect
            );
        }
    }

    #[test]
    fn signature_preview_clamps_at_the_offset_media_edges() {
        use crate::ui::shell::session::test_support;
        let viewport = crate::CanvasSize::new(1200.0, 900.0);
        let origin = egui::Pos2::ZERO;
        let media = test_support::media_rect(test_support::OFFSET_MEDIA);
        let (app, _id) = test_support::app_with_media(
            test_support::OFFSET_MEDIA,
            crate::Zoom::custom(1.0),
            crate::Rotation::Deg0,
        );
        let layout = crate::ui::layout_for_state(app.state(), viewport, &app.page_sizes)
            .expect("the page lays out");
        let pad_x = crate::ui::canvas_pad_x(&layout, viewport);
        let geometry = layout.page(0).expect("page 0");
        let screen_at = |x: f32, y: f32| {
            egui::pos2(
                origin.x + geometry.rect.x + x * geometry.scale - app.scroll_x + pad_x,
                origin.y + geometry.rect.y + y * geometry.scale - app.scroll_y,
            )
        };

        let (_, bottom_left) = app
            .signature_target_at(&layout, origin, pad_x, screen_at(0.0, 790.0))
            .expect("bottom-left press");
        assert!(near(bottom_left.x0(), media.x0()));
        assert!(near(bottom_left.y0(), media.y0()));

        let (_, top_right) = app
            .signature_target_at(&layout, origin, pad_x, screen_at(610.0, 2.0))
            .expect("top-right press");
        assert!(near(top_right.x1(), media.x1()));
        assert!(near(top_right.y1(), media.y1()));
    }

    #[test]
    fn a_canvas_press_places_at_the_pointer_and_a_card_press_does_not() {
        let (mut app, id) = app_with_card();
        app.signature_place.typed = "Alex Signer".to_owned();
        app.signature_place.armed = true;
        let layout = crate::CanvasLayout::standard(
            crate::ViewMode::SinglePage,
            crate::Zoom::Custom(1.0),
            crate::CanvasSize::new(800.0, 900.0),
            &[crate::PageSize::new(612.0, 792.0)],
        );
        let page = layout.pages()[0].rect;
        let pos = egui::pos2(page.x + page.width / 2.0, page.y + page.height / 2.0);
        let origin = egui::Pos2::ZERO;

        // A press on the card's own window belongs to the card controls; it is
        // consumed so nothing is placed behind the card.
        app.signature_place.window_rect = Some(egui::Rect::from_min_size(
            pos - egui::vec2(10.0, 10.0),
            egui::vec2(20.0, 20.0),
        ));
        assert!(
            app.signature_place_press(&layout, origin, 0.0, Some(pos)),
            "the card owns a press inside its own window"
        );
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        assert!(
            views.is_empty(),
            "a click on the card must not place a stamp behind it"
        );
        assert!(
            app.signature_place.press_held,
            "the card holds the gesture until release"
        );
        app.signature_place.press_held = false;

        // The same press with the card out of the way places at the pointer.
        app.signature_place.window_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(10.0, 10.0),
        ));
        assert!(app.signature_place_press(&layout, origin, 0.0, Some(pos)));
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let stamp = first_of_kind(&views, AnnotationKind::Stamp);
        let expected =
            signature_preview_rect(letter(), Point::new(306.0, 396.0), SIGNATURE_SIZE_PT);
        assert!(
            near(stamp.rect.x0(), expected.x0())
                && near(stamp.rect.y0(), expected.y0())
                && near(stamp.rect.x1(), expected.x1())
                && near(stamp.rect.y1(), expected.y1()),
            "the canvas press places at {:?}, expected {expected:?}",
            stamp.rect
        );
        assert!(!app.signature_place.open, "the card closes after placement");
        assert!(!app.signature_place.armed);
        assert!(
            app.signature_place.press_held,
            "the placement gesture is still held until the canvas sees the release"
        );
    }

    #[test]
    fn typed_and_drawn_click_placement_uses_the_pointer_rect_not_the_default() {
        let (mut app, id) = app_with_card();
        app.signature_place.typed = "Alex Signer".to_owned();
        let typed_rect = Rect::new(120.0, 300.0, 340.0, 356.0).expect("typed rect");
        app.place_typed_signature_at(0, typed_rect)
            .expect("the typed signature is placed");

        let default = default_placement_rect(letter()).expect("default rect");
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let stamp = first_of_kind(&views, AnnotationKind::Stamp);
        assert_eq!(stamp.contents, "Alex Signer");
        assert!(
            near(stamp.rect.x0(), typed_rect.x0())
                && near(stamp.rect.y0(), typed_rect.y0())
                && near(stamp.rect.x1(), typed_rect.x1())
                && near(stamp.rect.y1(), typed_rect.y1()),
            "stamp is at {:?}, expected {typed_rect:?}",
            stamp.rect
        );
        assert_ne!(
            (stamp.rect.x0(), stamp.rect.y0()),
            (default.x0(), default.y0()),
            "the click path must not fall back to the card's fixed corner"
        );
        assert!(!app.signature_place.open, "a placement closes the card");
        assert!(!app.signature_place.armed, "a placement disarms the page");
        assert!(app.status().contains("Placed typed signature"));

        let drawn_rect = Rect::new(200.0, 420.0, 420.0, 476.0).expect("drawn rect");
        app.open_place_signature_dialog();
        app.signature_place.mode = PlaceMode::Drawn;
        app.signature_place.draw_points = vec![(0.1, 0.5), (0.5, 0.2), (0.9, 0.6)];
        app.place_drawn_signature_at(0, drawn_rect)
            .expect("the drawn signature is placed");
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let ink = first_of_kind(&views, AnnotationKind::Pencil);
        assert!(
            ink.rect.x0() >= drawn_rect.x0() - 2.0
                && ink.rect.x1() <= drawn_rect.x1() + 2.0
                && ink.rect.y0() >= drawn_rect.y0() - 2.0
                && ink.rect.y1() <= drawn_rect.y1() + 2.0,
            "ink rect {:?} sits inside the pointer rect {drawn_rect:?}",
            ink.rect
        );
        assert!(
            (ink.rect.x0() + ink.rect.x1() - drawn_rect.x0() - drawn_rect.x1()).abs() < 60.0,
            "ink follows the pointer horizontally"
        );
    }

    #[test]
    fn drawn_pad_rows_map_to_the_same_pdf_rows() {
        let (mut app, id) = app_with_card();
        app.signature_place.mode = PlaceMode::Drawn;
        // Both points are on the pad's top row (ny = 0).
        app.signature_place.draw_points = vec![(0.0, 0.0), (1.0, 0.0)];
        let rect = Rect::new(100.0, 300.0, 320.0, 356.0).expect("rect");
        app.place_drawn_signature_at(0, rect)
            .expect("the drawn signature is placed");
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let ink = first_of_kind(&views, AnnotationKind::Pencil);
        assert!(
            ink.rect.y0() > rect.y0() + rect.height() / 2.0,
            "the pad's top row lands at the top of the placement rect, not the bottom: {:?}",
            ink.rect
        );
        assert!(near(ink.rect.y1(), rect.y1() + 1.25));
    }

    fn drag_placed_annotation(app: &mut PdfxiApp, id: crate::TabId, kind: AnnotationKind) {
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let placed = first_of_kind(&views, kind).clone();
        let cx = (placed.rect.x0() + placed.rect.x1()) / 2.0;
        let cy = (placed.rect.y0() + placed.rect.y1()) / 2.0;
        let selected = app
            .comment_hit_test(0, cx, cy)
            .expect("the placed item hits");
        assert_eq!(selected, placed.id);
        assert!(app.begin_comment_drag(0, &selected, cx, cy));
        app.update_comment_drag(cx + 40.0, cy + 30.0);
        assert!(app.finish_comment_drag(cx + 40.0, cy + 30.0));

        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let moved = views
            .iter()
            .find(|view| view.id == placed.id)
            .expect("the moved annotation is still listed");
        assert!(near(moved.rect.x0(), placed.rect.x0() + 40.0));
        assert!(near(moved.rect.y0(), placed.rect.y0() + 30.0));
    }

    #[test]
    fn typed_click_placement_can_be_hit_tested_dragged_and_reopened() {
        let (mut app, id) = app_with_card();
        app.signature_place.typed = "Alex Signer".to_owned();
        let rect = Rect::new(120.0, 300.0, 340.0, 356.0).expect("rect");
        app.place_typed_signature_at(0, rect).expect("placed");

        drag_placed_annotation(&mut app, id, AnnotationKind::Stamp);

        let moved = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read")
            .into_iter()
            .find(|view| view.kind == Some(AnnotationKind::Stamp))
            .expect("stamp");
        let target = temp_dir().join(format!("click-typed-{}.pdf", std::process::id()));
        app.sessions
            .get_mut(&id)
            .expect("session")
            .save_as(&target)
            .expect("save");
        let reopened = DocumentSession::open(&target).expect("reopen");
        let views = list_annotations(reopened.document(), 0).expect("annotations");
        let stamp = first_of_kind(&views, AnnotationKind::Stamp);
        assert!(near(stamp.rect.x0(), moved.rect.x0()));
        assert!(near(stamp.rect.y0(), moved.rect.y0()));
        assert_eq!(stamp.contents, "Alex Signer");
        let _ = std::fs::remove_file(&target);
    }

    #[test]
    fn drawn_click_placement_can_be_hit_tested_dragged_and_reopened() {
        let (mut app, id) = app_with_card();
        app.signature_place.mode = PlaceMode::Drawn;
        app.signature_place.draw_points = vec![(0.1, 0.5), (0.5, 0.2), (0.9, 0.6)];
        let rect = Rect::new(160.0, 360.0, 380.0, 416.0).expect("rect");
        app.place_drawn_signature_at(0, rect).expect("placed");

        drag_placed_annotation(&mut app, id, AnnotationKind::Pencil);

        let moved = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read")
            .into_iter()
            .find(|view| view.kind == Some(AnnotationKind::Pencil))
            .expect("ink");
        let target = temp_dir().join(format!("click-drawn-{}.pdf", std::process::id()));
        app.sessions
            .get_mut(&id)
            .expect("session")
            .save_as(&target)
            .expect("save");
        let reopened = DocumentSession::open(&target).expect("reopen");
        let views = list_annotations(reopened.document(), 0).expect("annotations");
        let ink = first_of_kind(&views, AnnotationKind::Pencil);
        assert!(near(ink.rect.x0(), moved.rect.x0()));
        assert!(near(ink.rect.y0(), moved.rect.y0()));
        let _ = std::fs::remove_file(&target);
    }

    #[test]
    fn typed_signature_stamp_persists_through_save_and_reopen() {
        let mut app = PdfxiApp::new();
        app.open_document(&excel_fixture());
        let id = app.state.active_tab_id().expect("the fixture opens");
        app.dispatch(AppCommand::PlaceSignature, None);
        assert!(app.signature_place.open);
        app.signature_place.typed = "Alex Signer".to_owned();
        app.dispatch(AppCommand::PlaceSignature, None);
        assert!(!app.signature_place.open, "placing closes the card");
        assert!(app.sessions.get(&id).expect("session").is_dirty());

        let annotations = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let stamp = annotations
            .iter()
            .find(|annotation| annotation.kind == Some(AnnotationKind::Stamp))
            .expect("a stamp annotation was added");
        assert_eq!(stamp.contents, "Alex Signer");
        assert_eq!(stamp.stamp_name.as_deref(), Some("Approved"));

        let target = temp_dir().join(format!("typed-{}.pdf", std::process::id()));
        app.sessions
            .get_mut(&id)
            .expect("session")
            .save_as(&target)
            .expect("save");
        let reopened = DocumentSession::open(&target).expect("reopen");
        assert!(
            list_annotations(reopened.document(), 0)
                .expect("annotations")
                .iter()
                .any(|annotation| annotation.kind == Some(AnnotationKind::Stamp)
                    && annotation.contents == "Alex Signer")
        );
        let _ = std::fs::remove_file(&target);
    }

    #[test]
    fn drawn_signature_adds_ink_and_persists() {
        let mut app = PdfxiApp::new();
        app.open_document(&excel_fixture());
        let id = app.state.active_tab_id().expect("the fixture opens");
        app.dispatch(AppCommand::PlaceSignature, None);
        app.signature_place.mode = PlaceMode::Drawn;
        app.signature_place.draw_points = vec![(0.1, 0.5), (0.5, 0.2), (0.9, 0.6)];
        app.dispatch(AppCommand::PlaceSignature, None);
        assert!(!app.signature_place.open);
        assert!(app.sessions.get(&id).expect("session").is_dirty());
        assert!(
            list_annotations(app.sessions.get(&id).expect("session").document(), 0)
                .expect("annotations")
                .iter()
                .any(|annotation| annotation.kind == Some(AnnotationKind::Pencil))
        );

        let target = temp_dir().join(format!("drawn-{}.pdf", std::process::id()));
        app.sessions
            .get_mut(&id)
            .expect("session")
            .save_as(&target)
            .expect("save");
        let reopened = DocumentSession::open(&target).expect("reopen");
        assert!(
            list_annotations(reopened.document(), 0)
                .expect("annotations")
                .iter()
                .any(|annotation| annotation.kind == Some(AnnotationKind::Pencil))
        );
        let _ = std::fs::remove_file(&target);
    }

    #[test]
    fn image_signature_adds_page_content_and_persists() {
        // Valid 1x1 RGBA PNG.
        const TINY_PNG: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];

        let mut app = PdfxiApp::new();
        app.open_document(&excel_fixture());
        let id = app.state.active_tab_id().expect("the fixture opens");
        let image = temp_dir().join("signature.png");
        std::fs::write(&image, TINY_PNG).expect("write the png");

        app.dispatch(AppCommand::PlaceSignature, None);
        app.signature_place.mode = PlaceMode::Image;
        app.signature_place.image_path = Some(image);
        app.dispatch(AppCommand::PlaceSignature, None);
        assert!(!app.signature_place.open);
        assert!(
            app.signature_place.error.is_none(),
            "image placement failed: {:?}",
            app.signature_place.error
        );
        assert!(app.sessions.get(&id).expect("session").is_dirty());

        let target = temp_dir().join(format!("image-{}.pdf", std::process::id()));
        app.sessions
            .get_mut(&id)
            .expect("session")
            .save_as(&target)
            .expect("save");
        let reopened = DocumentSession::open(&target).expect("reopen");
        let content = reopened.document().page_content(0).expect("page content");
        assert!(
            String::from_utf8_lossy(&content).contains("Do"),
            "the image paint operator is present"
        );
        let _ = std::fs::remove_file(&target);
    }
}
