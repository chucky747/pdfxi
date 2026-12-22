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
use crate::design::typography::TypeRole;
use crate::design::{Palette, ThemeMode, radii};
use crate::ui::{AppCommand, HelpTopic, PdfxiApp};
use crate::{CanvasLayout, CanvasRect, Rotation, TabId};

/// Width and height, in PDF points, of a placed signature as the page is viewed.
pub(crate) const SIGNATURE_SIZE_PT: (f32, f32) = (220.0, 56.0);

/// Largest image file the Place signature card will read.
///
/// The limit accepts an ordinary phone photo of a signature and still bounds
/// the read and decode done when the file is chosen.
const MAX_SIGNATURE_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

/// Padding inside the typed stamp, in PDF points; the ghost text uses the same
/// inset so its fitted size matches the committed label.
const SIGNATURE_TEXT_PADDING_PT: f32 = 6.0;

/// Ink colours for the on-page placement ghost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SignaturePreviewInk {
    /// Typed name label: matches the committed stamp colour.
    typed: egui::Color32,
    /// Freehand stroke: dark ink, like the committed annotation.
    drawn: egui::Color32,
    /// Image placeholder label.
    label: egui::Color32,
}

/// Preview ink for the page ghost.
///
/// The page raster is always light, so the ghost must not borrow the shell's
/// themed text colour: in the dark theme that is pale and almost invisible on
/// the pale yellow ghost fill. The theme is accepted so tests can prove both
/// modes paint identically and readably.
fn signature_preview_ink(_theme: ThemeMode) -> SignaturePreviewInk {
    // The page raster is light in both themes: use the committed stamp red for
    // the typed name, the committed black ink for the stroke, and a dark label.
    SignaturePreviewInk {
        typed: egui::Color32::from_rgb(191, 26, 26),
        drawn: egui::Color32::BLACK,
        label: egui::Color32::from_rgb(26, 26, 26),
    }
}

/// The pale yellow fill the placement ghost paints over the light page.
fn signature_ghost_fill() -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(255, 209, 26, 40)
}

/// The viewed signature size expressed in PDF page space.
///
/// A quarter-turn page swaps the displayed axes, so a 220x56 box as viewed is
/// 56x220 in PDF user space. The annotation and image are written in PDF space
/// and the viewer applies `/Rotate` afterwards.
fn pdf_space_signature_size(rotation: Rotation) -> (f32, f32) {
    if rotation.swaps_dimensions() {
        (SIGNATURE_SIZE_PT.1, SIGNATURE_SIZE_PT.0)
    } else {
        SIGNATURE_SIZE_PT
    }
}

/// Detect a supported signature image from its bytes.
fn signature_image_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG") {
        Some(ImageFormat::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        Some(ImageFormat::Jpeg)
    } else {
        None
    }
}

/// Show the plain placement hint instead of the library's error prefix.
fn signature_image_error(error: pdfxi_edit::TextEditError) -> String {
    match error {
        pdfxi_edit::TextEditError::Png(message)
            if message.starts_with("This PNG uses a format PDFXI cannot place.") =>
        {
            message
        }
        other => other.to_string(),
    }
}

/// Ghost text size in screen pixels, using the committed stamp's fit formula.
///
/// The committed label is sized from the viewed 220x56 box with a 6 pt inset,
/// capped at 24 pt. Scaling that point size by the ghost's displayed height
/// keeps the preview and the written stamp the same size at every zoom.
fn signature_preview_font_px(text: &str, ghost_height: f32) -> f32 {
    let chars = text.chars().count().max(1) as f32;
    let (width, height) = SIGNATURE_SIZE_PT;
    let available = (width - 2.0 * SIGNATURE_TEXT_PADDING_PT).max(1.0);
    let font_pt = (height * 0.35)
        .min(available / (chars * 0.55))
        .clamp(4.0, 24.0);
    let scale = (ghost_height / height).max(0.0);
    (font_pt * scale).max(1.0)
}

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

/// Fit an image's pixel aspect ratio inside a box, in viewed points.
///
/// A zero or non-finite pixel size falls back to the box itself instead of
/// producing an invalid rectangle. The result never exceeds `box_size`.
fn fitted_image_size(pixels: (u32, u32), box_size: (f32, f32)) -> (f32, f32) {
    let pixel_width = pixels.0 as f32;
    let pixel_height = pixels.1 as f32;
    let box_width = if box_size.0.is_finite() {
        box_size.0.max(1.0)
    } else {
        1.0
    };
    let box_height = if box_size.1.is_finite() {
        box_size.1.max(1.0)
    } else {
        1.0
    };
    if !pixel_width.is_finite()
        || !pixel_height.is_finite()
        || pixel_width <= 0.0
        || pixel_height <= 0.0
    {
        return (box_width, box_height);
    }
    let scale = (box_width / pixel_width).min(box_height / pixel_height);
    (pixel_width * scale, pixel_height * scale)
}

/// Fit the image inside a signature rectangle while keeping it centred.
///
/// `rect` is in PDF user space. On a quarter-turned page the viewed box and the
/// PDF box swap their axes, so the fitted size is swapped back before the
/// rectangle is built: the committed image then fills its rectangle exactly and
/// the viewer's `/Rotate` turns it upright without stretching it (BUG-058).
fn fit_image_in_signature_rect(rect: Rect, rotation: Rotation, pixels: (u32, u32)) -> Rect {
    let viewed_box = if rotation.swaps_dimensions() {
        (rect.height(), rect.width())
    } else {
        (rect.width(), rect.height())
    };
    let (viewed_width, viewed_height) = fitted_image_size(pixels, viewed_box);
    let (width, height) = if rotation.swaps_dimensions() {
        (viewed_height, viewed_width)
    } else {
        (viewed_width, viewed_height)
    };
    let center_x = (rect.x0() + rect.x1()) * 0.5;
    let center_y = (rect.y0() + rect.y1()) * 0.5;
    Rect::saturating(
        center_x - width / 2.0,
        center_y - height / 2.0,
        center_x + width / 2.0,
        center_y + height / 2.0,
    )
}

/// Whether an armed signature card owns a canvas press.
///
/// A press inside the card's own window belongs to the card widgets, so the
/// canvas must not also place a signature under the button that was clicked.
#[must_use]
pub fn signature_placement_owns_press(armed: bool, inside_window: bool) -> bool {
    armed && !inside_window
}

/// The fixed bottom-right rectangle the card's Place buttons use, in the viewed
/// page frame (`y` down, origin at the displayed top-left).
///
/// The 36 pt margins are measured on the viewed page for every `/Rotate`, not
/// on the PDF axes, so a turned page still anchors at its viewed bottom-right.
/// `placement_target` maps the result back with `page_local_rect_to_pdf`. The
/// signature size is the viewed 220x56; a page too small to hold it anchors at
/// the viewed origin through [`signature_preview_rect`].
fn default_placement_viewed_rect(visible: Rect, rotation: Rotation) -> Rect {
    let (view_width, view_height) = if rotation.swaps_dimensions() {
        (visible.height(), visible.width())
    } else {
        (visible.width(), visible.height())
    };
    let page = Rect::saturating(0.0, 0.0, view_width, view_height);
    let pointer = Point::new(
        view_width - 36.0 - SIGNATURE_SIZE_PT.0 / 2.0,
        view_height - 36.0 - SIGNATURE_SIZE_PT.1 / 2.0,
    );
    signature_preview_rect(page, pointer, SIGNATURE_SIZE_PT)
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
    /// Decoded pixel size of the chosen image, read once when it is chosen.
    ///
    /// Placement fits the image into the signature box by this ratio, so the
    /// file is never re-read per frame and the preview can draw the real
    /// outline (BUG-058).
    pub(crate) image_size: Option<(u32, u32)>,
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
        self.signature_place.image_size = None;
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

    /// Close the card and drop every field that describes its document.
    ///
    /// The active document changed (a tab switch, an open, or a close), so the
    /// card may never stay open over the new file or Home with the old image
    /// name, freehand points or error (BUG-059). The card's mode, typed name,
    /// chosen image, drawn points and message are per-document and start from
    /// the defaults again; the display name is re-seeded when the card next
    /// opens. A background-tab close never reaches this method.
    pub(crate) fn reset_place_signature_card(&mut self) {
        self.signature_place.open = false;
        self.signature_place.tab = None;
        self.signature_place.mode = PlaceMode::Typed;
        self.signature_place.typed.clear();
        self.signature_place.draw_points.clear();
        self.signature_place.image_path = None;
        self.signature_place.image_size = None;
        self.signature_place.error = None;
        self.signature_place.armed = false;
        self.signature_place.window_rect = None;
        self.signature_place.press_held = false;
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
        let rotation = self
            .page_display_frame(page)
            .map_or(Rotation::Deg0, |frame| frame.rotation);
        let viewed = default_placement_viewed_rect(visible, rotation);
        let rect = self
            .page_local_rect_to_pdf(
                page,
                CanvasRect::new(viewed.x0(), viewed.y0(), viewed.width(), viewed.height()),
            )
            .ok_or_else(|| "The page frame is not readable".to_owned())?;
        Ok((id, page, rect, document))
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
        let rotation = self
            .page_display_frame(page)
            .map_or(Rotation::Deg0, |frame| frame.rotation);
        Some((
            page,
            signature_preview_rect(visible, pointer, pdf_space_signature_size(rotation)),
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
        // The armed image ghost shows the fitted outline, not the whole box:
        // what the user sees is the rectangle that placement commits (BUG-058).
        let rect = if self.signature_place.mode == PlaceMode::Image {
            let rotation = self
                .page_display_frame(page)
                .map_or(Rotation::Deg0, |frame| frame.rotation);
            self.signature_place.image_size.map_or(rect, |pixels| {
                fit_image_in_signature_rect(rect, rotation, pixels)
            })
        } else {
            rect
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let Some(local) = self.page_pdf_rect_to_local(page, rect) else {
            return;
        };
        let Some(ghost) = self.page_local_screen_rect(layout, origin, pad_x, page, local) else {
            return;
        };
        let palette = Palette::for_mode(self.theme);
        let ink = signature_preview_ink(self.theme);
        let clip = self
            .page_screen_rect(layout, origin, pad_x, page)
            .intersect(ui.clip_rect());
        let painter = ui.painter().with_clip_rect(clip);
        painter.rect(
            ghost,
            3.0,
            signature_ghost_fill(),
            egui::Stroke::new(1.5_f32, palette.accent),
            egui::StrokeKind::Outside,
        );
        match self.signature_place.mode {
            PlaceMode::Typed => {
                let typed = self.signature_place.typed.trim();
                let text = if typed.is_empty() { "Signature" } else { typed };
                let size = signature_preview_font_px(text, ghost.height());
                painter.text(
                    ghost.center(),
                    egui::Align2::CENTER_CENTER,
                    text,
                    TypeRole::Title.font_id_sized_in(ui, size),
                    ink.typed,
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
                        egui::Stroke::new(1.5_f32, ink.drawn),
                    ));
                }
            }
            PlaceMode::Image => {
                painter.text(
                    ghost.center(),
                    egui::Align2::CENTER_CENTER,
                    "Image signature",
                    TypeRole::Label.font_id_sized_in(ui, (ghost.height() * 0.3).clamp(7.0, 20.0)),
                    ink.label,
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

    fn place_typed_signature_impl(
        &mut self,
        at: Option<(usize, Rect)>,
    ) -> Result<(usize, Rect), String> {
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
        Ok((page, rect))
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

    fn place_drawn_signature_impl(
        &mut self,
        at: Option<(usize, Rect)>,
    ) -> Result<(usize, Rect), String> {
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
        Ok((page, rect))
    }

    /// Choose a PNG or JPEG image for the Image mode.
    pub(crate) fn choose_signature_image(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Image", &["png", "jpg", "jpeg"])
            .pick_file()
        {
            self.load_signature_image(&path);
        }
    }

    /// Read and validate one signature image, once, when it is chosen.
    ///
    /// The file size is capped before the read, the format is detected from the
    /// bytes, and the decoded pixel size is stored for the aspect fit. A file
    /// that cannot be read or decoded leaves no image selected and reports the
    /// reason on the card, so a later Place click cannot embed a broken image
    /// (BUG-058).
    pub(crate) fn load_signature_image(&mut self, path: &std::path::Path) {
        self.signature_place.image_path = None;
        self.signature_place.image_size = None;
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) => {
                self.signature_place.error = Some(format!("Could not read the image: {error}"));
                return;
            }
        };
        if metadata.len() == 0 {
            self.signature_place.error = Some("The image file is empty".to_owned());
            return;
        }
        if metadata.len() > MAX_SIGNATURE_IMAGE_BYTES {
            self.signature_place.error = Some(format!(
                "The image is larger than {} MB; choose a smaller PNG or JPEG",
                MAX_SIGNATURE_IMAGE_BYTES / (1024 * 1024)
            ));
            return;
        }
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.signature_place.error = Some(format!("Could not read the image: {error}"));
                return;
            }
        };
        let Some(format) = signature_image_format(&bytes) else {
            self.signature_place.error = Some("Choose a PNG or JPEG image".to_owned());
            return;
        };
        match pdfxi_edit::image_dimensions(&bytes, format) {
            Ok((width, height)) if width > 0 && height > 0 => {
                self.signature_place.image_path = Some(path.to_path_buf());
                self.signature_place.image_size = Some((width, height));
                self.signature_place.error = None;
            }
            Ok(_) => {
                self.signature_place.error = Some("The image has no pixels".to_owned());
            }
            Err(error) => {
                self.signature_place.error = Some(signature_image_error(error));
            }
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

    fn place_image_signature_impl(
        &mut self,
        at: Option<(usize, Rect)>,
    ) -> Result<(usize, Rect), String> {
        let path = self
            .signature_place
            .image_path
            .clone()
            .ok_or_else(|| "Choose an image first".to_owned())?;
        if self.signature_place.image_size.is_none() {
            self.load_signature_image(&path);
        }
        let pixels = self.signature_place.image_size.ok_or_else(|| {
            self.signature_place
                .error
                .clone()
                .unwrap_or_else(|| "Choose an image first".to_owned())
        })?;
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        let format = signature_image_format(&bytes)
            .ok_or_else(|| "Choose a PNG or JPEG image".to_owned())?;
        let (id, page, rect, mut candidate) = match at {
            Some((page, rect)) => self.placement_target_at(page, rect)?,
            None => self.placement_target()?,
        };
        let rotation = self
            .page_display_frame(page)
            .map_or(Rotation::Deg0, |frame| frame.rotation);
        let degrees = match rotation {
            Rotation::Deg0 => 0,
            Rotation::Deg90 => 90,
            Rotation::Deg180 => 180,
            Rotation::Deg270 => 270,
        };
        // Fit, centred, inside the requested viewed box. The rectangle handed
        // to the library already has the image's aspect ratio, so the image is
        // never stretched to fill the box (BUG-058). On a quarter turn the
        // fitted size is expressed on the PDF axes and the library pre-rotates
        // it back to upright.
        let rect = fit_image_in_signature_rect(rect, rotation, pixels);
        pdfxi_edit::add_image_rotated(&mut candidate, page, rect, &bytes, format, degrees)
            .map_err(signature_image_error)?;
        self.commit_placement(id, candidate)?;
        Ok((page, rect))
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
            Ok((page, rect)) => {
                // The card places at the page's bottom-right by default, which
                // can be below the viewport on a tall page: ask the canvas to
                // scroll the new signature into view (BUG-053).
                if let Some(local) = self.page_pdf_rect_to_local(page, rect) {
                    self.pending_reveal = Some((page, local));
                }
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
        let palette = Palette::for_mode(self.theme);
        let mut open = true;
        let mut place = false;
        let mut choose_image = false;
        let mut mode_chosen = false;
        let mut help = false;
        let page = super::widgets::page_card_area(ctx);
        let narrow = page.width() < 240.0;
        let body_height = super::widgets::card_body_height(page, if narrow { 90.0 } else { 42.0 });
        let inner_width = (page.width() - 30.0).max(100.0);
        let window = egui::Window::new(if narrow {
            "Place sig."
        } else {
            "Place signature"
        })
        .id(egui::Id::new("Place signature"))
        .open(&mut open)
        .resizable(false)
        .default_pos(page.min)
        .default_width(340.0_f32.min(super::widgets::card_window_width(page)))
        .max_width(super::widgets::card_window_width(page))
        .max_height(page.height())
        .constrain_to(page)
        .show(ctx, |ui| {
            ui.set_max_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            super::widgets::card_scroll("place-signature-body", body_height).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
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
                if page.height() >= 300.0 || matches!(self.signature_place.mode, PlaceMode::Image) {
                    ui.label(
                        egui::RichText::new(
                            "Image signatures are placed as page content and cannot be dragged.",
                        )
                        .small(),
                    );
                }
                match self.signature_place.mode {
                    PlaceMode::Typed => {
                        ui.label("Signature name");
                        ui.add(
                            crate::ui::shell::widgets::text_box(&mut self.signature_place.typed)
                                .hint_text("Type your name")
                                .desired_width(260.0_f32.min(inner_width)),
                        );
                    }
                    PlaceMode::Drawn => {
                        ui.label("Draw your signature in the box");
                        let (response, painter) =
                            ui.allocate_painter(egui::vec2(inner_width, 80.0), egui::Sense::drag());
                        let pad = response.rect;
                        painter.rect_filled(
                            pad,
                            radii::corner(radii::R1),
                            ui.visuals().extreme_bg_color,
                        );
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
                    }
                    PlaceMode::Image => {
                        if super::widgets::shell_button(
                            ui,
                            palette,
                            "Choose image...",
                            crate::design::ButtonKind::Normal,
                        )
                        .clicked()
                        {
                            choose_image = true;
                        }
                        if let Some(path) = &self.signature_place.image_path {
                            ui.label(path.file_name().map_or_else(
                                || path.display().to_string(),
                                |name| name.to_string_lossy().into_owned(),
                            ));
                        }
                    }
                }
                if let Some(error) = &self.signature_place.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
            });
            // The primary place action is pinned below the scrolling form, so it
            // is visible even when the 800x400 body only shows the fields.
            let (place_enabled, place_label, place_accessible) = match self.signature_place.mode {
                PlaceMode::Typed => (
                    !self.signature_place.typed.trim().is_empty(),
                    if narrow {
                        "Place typed"
                    } else {
                        "Place typed signature"
                    },
                    "Place typed signature",
                ),
                PlaceMode::Drawn => (
                    self.signature_place.draw_points.len() >= 2,
                    if narrow {
                        "Place drawn"
                    } else {
                        "Place drawn signature"
                    },
                    "Place drawn signature",
                ),
                PlaceMode::Image => (
                    self.signature_place.image_path.is_some(),
                    if narrow {
                        "Place image"
                    } else {
                        "Place image signature"
                    },
                    "Place image signature",
                ),
            };
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let place_button = ui
                    .add_enabled_ui(place_enabled, |ui| {
                        if narrow {
                            super::widgets::shell_button_named(
                                ui,
                                palette,
                                place_label,
                                place_accessible,
                                crate::design::ButtonKind::Main,
                            )
                        } else {
                            super::widgets::shell_button(
                                ui,
                                palette,
                                place_label,
                                crate::design::ButtonKind::Main,
                            )
                        }
                    })
                    .inner;
                if place_button.clicked() {
                    place = true;
                }
                if super::widgets::shell_button(
                    ui,
                    palette,
                    "Signature placement help",
                    crate::design::ButtonKind::Normal,
                )
                .clicked()
                {
                    help = true;
                }
            });
        });
        if let Some(response) = window {
            if narrow {
                super::widgets::accessible_window_name(&response.response, "Place signature");
            }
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
    use pdfxi_edit::{AnnotationKind, AnnotationView, ObjectKind, list_annotations, list_objects};
    #[cfg(feature = "pdfium")]
    use pdfxi_render::pdfium_backend::PdfiumRenderer;
    #[cfg(feature = "pdfium")]
    use pdfxi_render::{CancellationToken, PageIndex, RenderedPage, Renderer};

    /// Valid 1x1 RGBA PNG with a fully opaque pixel.
    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn excel_fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
    }

    /// A per-call private directory that removes exactly itself on drop.
    ///
    /// The name mixes the tag, the PID, the wall clock in nanoseconds, a
    /// per-process counter and a stack address, so parallel tests and a later
    /// process with a reused PID cannot share a folder (BUG-116). `create_dir`
    /// runs only after the path is proven absent; an `AlreadyExists` race tries
    /// the next name.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn path(&self) -> &std::path::Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn temp_dir(tag: &str) -> TempDir {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/place");
        std::fs::create_dir_all(&root).expect("create the temp directory root");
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
                Ok(()) => return TempDir { path: dir },
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create the temporary directory: {error}"),
            }
        }
        panic!("could not create a fresh signature-place temporary directory");
    }

    /// BUG-116: two calls never share a directory, a stale file in the old
    /// fixed `target/tmp/place` folder cannot be adopted, and the private
    /// directory is removed when its guard drops.
    #[test]
    fn temp_directories_are_private_per_call_and_removed_on_drop() {
        struct RemoveOnDrop(PathBuf);

        impl Drop for RemoveOnDrop {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }

        let legacy = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/place");
        std::fs::create_dir_all(&legacy).expect("create the legacy place root");
        // BUG-126: a real run may own the legacy `signature.png`. The stale
        // simulation uses a PID/nanos-scoped name so it can never overwrite
        // that file, while still leaving a stale artifact in the old folder.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let stale_name = format!("signature-stale-{}-{nanos:x}.png", std::process::id());
        assert_ne!(
            stale_name, "signature.png",
            "a stale simulation must not occupy the fixed producer file name"
        );
        let stale = legacy.join(&stale_name);
        std::fs::write(&stale, b"stale legacy image").expect("write the stale legacy image");
        let _legacy_cleanup = RemoveOnDrop(stale);

        let first = temp_dir("unique");
        let first_path = first.path().to_path_buf();
        let second = temp_dir("unique");
        assert_ne!(
            first_path,
            second.path(),
            "two calls must never share one directory"
        );
        assert!(
            !first.path().join("signature.png").exists(),
            "a fresh directory must not inherit the legacy fixed image"
        );
        assert!(
            !first.path().join(&stale_name).exists(),
            "a fresh directory must not see the stale simulation"
        );
        assert!(first.path().is_dir() && second.path().is_dir());
        drop(first);
        assert!(
            !first_path.exists(),
            "the private directory must be removed on drop"
        );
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

    /// A solid RGB PNG for the aspect-ratio render tests.
    ///
    /// The page embeds the image through `pdfxi_edit`, which ignores the chunk
    /// CRC, so the encoder writes zero CRCs and only the samples matter.
    #[cfg(feature = "pdfium")]
    fn solid_png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
        let mut raw = Vec::new();
        for _ in 0..height {
            raw.resize(raw.len() + 1, 0);
            for _ in 0..width {
                raw.extend_from_slice(&color);
            }
        }
        let mut zlib = vec![0x78, 0x01];
        let mut offset = 0;
        while offset < raw.len() {
            let length = (raw.len() - offset).min(65_535);
            let last = offset + length == raw.len();
            zlib.push(if last { 1 } else { 0 });
            zlib.extend_from_slice(&(length as u16).to_le_bytes());
            zlib.extend_from_slice(&(!(length as u16)).to_le_bytes());
            zlib.extend_from_slice(&raw[offset..offset + length]);
            offset += length;
        }
        let mut a = 1u32;
        let mut b = 0u32;
        for byte in &raw {
            a = (a + u32::from(*byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());

        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        for (kind, data) in [(b"IHDR", ihdr), (b"IDAT", zlib), (b"IEND", Vec::new())] {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            png.extend_from_slice(kind);
            png.extend_from_slice(&data);
            png.extend_from_slice(&[0, 0, 0, 0]);
        }
        png
    }

    /// The bounding box of the drawn image on a rendered page, in points.
    ///
    /// Any pixel that differs from white counts as image; the page is blank, so
    /// the box is exactly the placed picture plus at most its antialiased edge.
    #[cfg(feature = "pdfium")]
    fn rendered_image_box(page: &RenderedPage, scale: f32) -> (f32, f32) {
        let (mut left, mut right) = (u32::MAX, 0u32);
        let (mut top, mut bottom) = (u32::MAX, 0u32);
        for y in 0..page.height() {
            for x in 0..page.width() {
                let index = ((y * page.width() + x) * 4) as usize;
                let pixels = page.pixels();
                if pixels[index] < 250 || pixels[index + 1] < 250 || pixels[index + 2] < 250 {
                    left = left.min(x);
                    right = right.max(x);
                    top = top.min(y);
                    bottom = bottom.max(y);
                }
            }
        }
        assert!(right >= left && bottom >= top, "the image drew no pixels");
        (
            (right - left + 1) as f32 / scale,
            (bottom - top + 1) as f32 / scale,
        )
    }

    /// Place `png` through the real card flow and return the viewed image box.
    #[cfg(feature = "pdfium")]
    fn placed_image_box(
        media: [i64; 4],
        crop: Option<[i64; 4]>,
        rotate: i32,
        rotation: crate::Rotation,
        png: &[u8],
    ) -> (f32, f32) {
        use crate::ui::shell::session::test_support;
        let (mut app, id) =
            test_support::app_with_boxes(media, crop, rotate, crate::Zoom::custom(1.0), rotation);
        app.open_place_signature_dialog();
        app.signature_place.mode = PlaceMode::Image;
        // The directory is private to this call, so the image name is fixed
        // inside it and no parallel test can read a file another is writing.
        let dir = temp_dir("aspect");
        let path = dir.path().join("signature-aspect.png");
        std::fs::write(&path, png).expect("write the test image");
        app.load_signature_image(&path);
        assert!(
            app.signature_place.error.is_none(),
            "the image loads: {:?}",
            app.signature_place.error
        );
        app.place_image_signature();
        assert!(
            app.signature_place.error.is_none(),
            "the image places: {:?}",
            app.signature_place.error
        );
        let session = app.sessions.get(&id).expect("the session");
        let renderer = PdfiumRenderer::from_bytes(session.bytes().to_vec())
            .expect("PDFium opens the edited bytes");
        let scale = 2.0;
        let rendered = renderer
            .render_page(
                PageIndex::new(0),
                scale,
                &CancellationToken::new(),
                &mut |_| {},
            )
            .expect("the edited page renders");
        let _ = std::fs::remove_file(&path);
        rendered_image_box(&rendered, scale)
    }

    /// BUG-058: the fitted size keeps the image's aspect ratio in the box.
    #[test]
    fn an_image_fits_the_signature_box_without_stretching() {
        let box_size = SIGNATURE_SIZE_PT;
        assert!(near(fitted_image_size((240, 240), box_size).0, 56.0));
        assert!(near(fitted_image_size((240, 240), box_size).1, 56.0));
        let wide = fitted_image_size((400, 100), box_size);
        assert!(near(wide.0, 220.0) && near(wide.1, 55.0));
        let tall = fitted_image_size((100, 400), box_size);
        assert!(near(tall.0, 14.0) && near(tall.1, 56.0));

        let full = Rect::new(100.0, 100.0, 320.0, 156.0).expect("a signature box");
        let square = fit_image_in_signature_rect(full, crate::Rotation::Deg0, (240, 240));
        assert!(near(square.width(), 56.0) && near(square.height(), 56.0));
        assert!(near(
            (square.x0() + square.x1()) / 2.0,
            (full.x0() + full.x1()) / 2.0
        ));
        assert!(near(
            (square.y0() + square.y1()) / 2.0,
            (full.y0() + full.y1()) / 2.0
        ));

        // On a quarter turn the PDF box is 56x220 but the viewed fit is still a
        // centred 56x56 square.
        let turned = Rect::new(300.0, 300.0, 356.0, 520.0).expect("a turned box");
        let square = fit_image_in_signature_rect(turned, crate::Rotation::Deg90, (240, 240));
        assert!(near(square.width(), 56.0) && near(square.height(), 56.0));
        assert!(near(
            (square.x0() + square.x1()) / 2.0,
            (turned.x0() + turned.x1()) / 2.0
        ));
        assert!(near(
            (square.y0() + square.y1()) / 2.0,
            (turned.y0() + turned.y1()) / 2.0
        ));
    }

    /// BUG-058 render test: a square PNG is square within one pixel at all four
    /// page rotations.
    #[cfg(feature = "pdfium")]
    #[test]
    fn a_square_image_signature_renders_square_at_every_rotation() {
        let media = [0, 0, 612, 792];
        let png = solid_png(240, 240, [200, 40, 40]);
        for rotation in [
            crate::Rotation::Deg0,
            crate::Rotation::Deg90,
            crate::Rotation::Deg180,
            crate::Rotation::Deg270,
        ] {
            let (width, height) = placed_image_box(media, None, 0, rotation, &png);
            assert!(
                (width - height).abs() <= 1.0,
                "a square image must render square at {rotation:?}: {width} x {height}"
            );
            assert!(
                width <= 58.0 && height <= 58.0,
                "a 240x240 square fits the 56-point box at {rotation:?}: {width} x {height}"
            );
            assert!(width >= 50.0, "the square keeps a useful size: {width}");
        }
    }

    /// BUG-058 render test: wide and tall images fit inside the box.
    #[cfg(feature = "pdfium")]
    #[test]
    fn wide_and_tall_image_signatures_fit_the_box() {
        let media = [0, 0, 612, 792];
        let wide = placed_image_box(
            media,
            None,
            0,
            crate::Rotation::Deg0,
            &solid_png(400, 100, [30, 90, 200]),
        );
        assert!(
            (wide.0 / wide.1 - 4.0).abs() < 0.2,
            "the wide image keeps its 4:1 ratio: {wide:?}"
        );
        assert!(
            wide.0 <= 222.0 && wide.1 <= 58.0,
            "the wide image fits the 220x56 box: {wide:?}"
        );

        let tall = placed_image_box(
            media,
            None,
            0,
            crate::Rotation::Deg90,
            &solid_png(100, 400, [30, 160, 60]),
        );
        assert!(
            (tall.1 / tall.0 - 4.0).abs() < 0.2,
            "the tall image keeps its 1:4 ratio on a turned page: {tall:?}"
        );
        assert!(
            tall.0 <= 58.0 && tall.1 <= 222.0,
            "the tall image fits the turned 220x56 box: {tall:?}"
        );
    }

    /// BUG-058: a CropBox page keeps the aspect ratio too.
    #[cfg(feature = "pdfium")]
    #[test]
    fn a_cropped_page_fits_an_image_signature_without_stretching() {
        let (width, height) = placed_image_box(
            [0, 0, 612, 792],
            Some([50, 60, 562, 732]),
            0,
            crate::Rotation::Deg0,
            &solid_png(240, 240, [120, 40, 160]),
        );
        assert!(
            (width - height).abs() <= 1.0,
            "a square image is square on a CropBox page: {width} x {height}"
        );
    }

    /// BUG-058: an unreadable, oversized or non-image file is refused when it is
    /// chosen, leaving no image selected and a plain message on the card.
    #[test]
    fn choosing_a_bad_image_reports_it_and_selects_nothing() {
        let (mut app, _id) = app_with_card();
        app.signature_place.mode = PlaceMode::Image;

        let dir = temp_dir("bad-image");
        let missing = dir.path().join("does-not-exist-signature.png");
        app.load_signature_image(&missing);
        assert!(app.signature_place.image_path.is_none());
        assert!(
            app.signature_place
                .error
                .as_deref()
                .is_some_and(|message| message.starts_with("Could not read the image")),
            "a missing file is reported: {:?}",
            app.signature_place.error
        );

        let garbage = dir.path().join("garbage.png");
        std::fs::write(&garbage, b"not an image at all").expect("write the bad file");
        app.load_signature_image(&garbage);
        assert!(app.signature_place.image_size.is_none());
        assert_eq!(
            app.signature_place.error.as_deref(),
            Some("Choose a PNG or JPEG image")
        );

        let huge = dir.path().join("huge.png");
        let file = std::fs::File::create(&huge).expect("create the huge file");
        file.set_len(MAX_SIGNATURE_IMAGE_BYTES + 1)
            .expect("size the huge file");
        app.load_signature_image(&huge);
        assert!(app.signature_place.image_path.is_none());
        assert!(
            app.signature_place
                .error
                .as_deref()
                .is_some_and(|message| message.contains("larger than")),
            "the size limit is reported: {:?}",
            app.signature_place.error
        );

        let _ = std::fs::remove_file(&garbage);
        let _ = std::fs::remove_file(&huge);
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
            let (_, _, default, _) = app
                .placement_target()
                .expect("the card has a default placement");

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
            pdf_space_signature_size(Rotation::Deg90),
        );
        assert_eq!(expected, Rect::saturating(322.0, 150.0, 378.0, 370.0));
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

        let (_, _, default, _) = app
            .placement_target()
            .expect("the card has a default placement");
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
        let dir = temp_dir("click-typed");
        let target = dir.path().join("click-typed.pdf");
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
        let dir = temp_dir("click-drawn");
        let target = dir.path().join("click-drawn.pdf");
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

        let dir = temp_dir("typed");
        let target = dir.path().join("typed.pdf");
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

        let dir = temp_dir("drawn");
        let target = dir.path().join("drawn.pdf");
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
        let mut app = PdfxiApp::new();
        app.open_document(&excel_fixture());
        let id = app.state.active_tab_id().expect("the fixture opens");
        let dir = temp_dir("image-signature");
        let image = dir.path().join("signature.png");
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

        let target = dir.path().join("image.pdf");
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

    /// BUG-044: the ghost is painted on the always-light page raster, so every
    /// preview ink must clear 4.5:1 against the ghost fill over white in both
    /// themes rather than borrowing the themed text colour.
    #[test]
    fn preview_ink_stays_readable_on_the_light_ghost_in_both_themes() {
        let fill = signature_ghost_fill();
        let alpha = f64::from(fill.a()) / 255.0;
        let blend =
            |channel: u8| (f64::from(channel) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        let paper_fill = egui::Color32::from_rgb(blend(fill.r()), blend(fill.g()), blend(fill.b()));
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let ink = signature_preview_ink(theme);
            for (kind, color) in [
                ("typed", ink.typed),
                ("drawn", ink.drawn),
                ("image", ink.label),
            ] {
                let ratio = crate::design::contrast_ratio(color, paper_fill);
                assert!(
                    ratio >= 4.5,
                    "{kind} preview ink contrast {ratio:.2} is below 4.5 on the ghost in {theme:?}"
                );
            }
        }
    }

    /// The ghost label uses the committed stamp's fit formula, so it stays
    /// inside the 220x56 box for short and long names.
    #[test]
    fn preview_font_fits_the_signature_box() {
        for text in [
            "Signature",
            "Ada Lovelace",
            "A long signer name that needs every point of the box",
        ] {
            let size = signature_preview_font_px(text, SIGNATURE_SIZE_PT.1);
            let width = text.chars().count() as f32 * size * 0.55;
            assert!(
                width <= SIGNATURE_SIZE_PT.0 - 2.0 * SIGNATURE_TEXT_PADDING_PT + 0.01,
                "{text:?} is {width:.2} pt wide and spills out of the ghost"
            );
            assert!(
                size * 0.7 <= SIGNATURE_SIZE_PT.1 + 0.01,
                "{text:?} is {size:.2} pt tall and spills out of the ghost"
            );
        }
    }

    /// BUG-042: on a /Rotate 90 page the ghost is 220x56 as viewed, so its PDF
    /// box is transposed to 56x220 and the committed stamp maps back onto it.
    #[test]
    fn a_rotate_90_page_ghost_and_stamp_share_the_viewed_signature_box() {
        use crate::ui::shell::session::test_support;
        let viewport = crate::CanvasSize::new(1200.0, 900.0);
        let origin = egui::Pos2::ZERO;
        let (mut app, id) = test_support::app_with_boxes(
            [0, 0, 612, 792],
            None,
            90,
            crate::Zoom::custom(1.0),
            Rotation::Deg0,
        );
        app.open_place_signature_dialog();
        app.signature_place.typed = "Ada Lovelace".to_owned();
        app.signature_place.armed = true;
        app.signature_place.window_rect = None;

        let layout = crate::ui::layout_for_state(app.state(), viewport, &app.page_sizes)
            .expect("the page lays out");
        let pad_x = crate::ui::canvas_pad_x(&layout, viewport);
        let geometry = layout.page(0).expect("page 0");
        let (dx, dy) = crate::canvas::rotate_point(
            200.0,
            300.0,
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
        assert!(
            near(ghost.width(), 56.0) && near(ghost.height(), 220.0),
            "the PDF box must be transposed on /Rotate 90: {ghost:?}"
        );
        let local_ghost = app
            .page_pdf_rect_to_local(page, ghost)
            .expect("the ghost maps to the displayed page");
        assert!(
            near(local_ghost.width, 220.0) && near(local_ghost.height, 56.0),
            "the ghost is 220x56 as viewed: {local_ghost:?}"
        );

        assert!(app.signature_place_press(&layout, origin, pad_x, Some(screen)));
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
        let local_stamp = app
            .page_pdf_rect_to_local(page, stamp.rect)
            .expect("the stamp maps to the displayed page");
        assert!(
            near(local_stamp.width, 220.0) && near(local_stamp.height, 56.0),
            "the committed stamp is 220x56 as viewed: {local_stamp:?}"
        );
    }

    /// BUG-042: an image signature is page content, so its placement matrix
    /// must pre-rotate against the page's `/Rotate` to read upright as viewed.
    #[test]
    fn image_signature_on_a_rotate_90_page_is_upright_as_viewed() {
        use crate::ui::shell::session::test_support;
        let (mut app, id) = test_support::app_with_boxes(
            [0, 0, 612, 792],
            None,
            90,
            crate::Zoom::custom(1.0),
            Rotation::Deg0,
        );
        let dir = temp_dir("rotated-signature");
        let image = dir.path().join("rotated-signature.png");
        std::fs::write(&image, TINY_PNG).expect("write the png");
        app.open_place_signature_dialog();
        app.signature_place.mode = PlaceMode::Image;
        app.signature_place.image_path = Some(image);
        app.place_image_signature_at(0, Rect::saturating(272.0, 90.0, 328.0, 310.0))
            .expect("place the image");
        let content = app
            .sessions
            .get(&id)
            .expect("session")
            .document()
            .page_content(0)
            .expect("page content");
        let content = String::from_utf8_lossy(&content);
        // A 1x1 image is fitted to the 56-point box height and centred, so on
        // /Rotate 90 the PDF-space paint is a 56x56 square.
        assert!(
            content.contains("0.0000 56.0000 -56.0000 0.0000 328.0000 172.0000"),
            "the image paint must be pre-rotated and fitted on /Rotate 90: {content}"
        );
    }

    /// A 16-bit PNG must surface the plain placement hint on the card, without
    /// the library's internal error prefix.
    #[test]
    fn a_16_bit_png_reports_the_plain_place_message() {
        let mut app = PdfxiApp::new();
        app.open_document(&excel_fixture());
        let dir = temp_dir("deep-signature");
        let image = dir.path().join("deep-signature.png");
        let mut bytes = TINY_PNG.to_vec();
        bytes[24] = 16;
        std::fs::write(&image, &bytes).expect("write the 16-bit png");
        app.open_place_signature_dialog();
        app.signature_place.mode = PlaceMode::Image;
        app.signature_place.image_path = Some(image);
        let error = app
            .place_image_signature_at(0, Rect::saturating(72.0, 500.0, 292.0, 556.0))
            .expect_err("a 16-bit PNG must not place");
        assert_eq!(
            error,
            "This PNG uses a format PDFXI cannot place. Save it as a normal 8-bit PNG and try again."
        );
    }

    // ------------------------------------------------------------------
    // PDFium render proof: the committed appearance reads upright
    // ------------------------------------------------------------------

    /// A viewed signature spot well inside both the letter page and its crop.
    #[cfg(feature = "pdfium")]
    fn viewed_signature_rect() -> CanvasRect {
        CanvasRect::new(100.0, 150.0, 220.0, 56.0)
    }

    /// A 2x1 RGBA PNG: red left, blue right.
    #[cfg(feature = "pdfium")]
    fn asymmetric_png() -> Vec<u8> {
        let raw = [0u8, 255, 0, 0, 255, 0, 0, 255, 255];
        let mut zlib = vec![0x78, 0x01, 1];
        zlib.extend_from_slice(&(raw.len() as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
        zlib.extend_from_slice(&raw);
        zlib.extend_from_slice(&png_adler32(&raw).to_be_bytes());
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&2u32.to_be_bytes());
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        png_chunk(&mut png, b"IHDR", &ihdr);
        png_chunk(&mut png, b"IDAT", &zlib);
        png_chunk(&mut png, b"IEND", &[]);
        png
    }

    #[cfg(feature = "pdfium")]
    fn png_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        png.extend_from_slice(kind);
        png.extend_from_slice(data);
        png.extend_from_slice(&[0, 0, 0, 0]);
    }

    #[cfg(feature = "pdfium")]
    fn png_adler32(data: &[u8]) -> u32 {
        let mut a = 1u32;
        let mut b = 0u32;
        for byte in data {
            a = (a + u32::from(*byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        (b << 16) | a
    }

    #[cfg(feature = "pdfium")]
    fn render_saved_page(path: &std::path::Path) -> RenderedPage {
        let bytes = std::fs::read(path).expect("read the saved PDF");
        let renderer = PdfiumRenderer::from_bytes(bytes).expect("PDFium opens the saved PDF");
        renderer
            .render_page(
                PageIndex::new(0),
                1.0,
                &CancellationToken::new(),
                &mut |_| {},
            )
            .expect("PDFium renders the saved page")
    }

    /// Crop one viewed page-local rectangle out of the rendered page.
    #[cfg(feature = "pdfium")]
    fn crop_viewed_rect(
        page: &RenderedPage,
        display_width: f32,
        display_height: f32,
        local: CanvasRect,
    ) -> (usize, usize, Vec<u8>) {
        let scale_x = page.width() as f32 / display_width.max(1.0);
        let scale_y = page.height() as f32 / display_height.max(1.0);
        let page_width = page.width() as usize;
        let page_height = page.height() as usize;
        let x = ((local.x * scale_x).round() as isize).clamp(0, page_width as isize) as usize;
        let y = ((local.y * scale_y).round() as isize).clamp(0, page_height as isize) as usize;
        let width = ((local.width * scale_x).round() as usize).max(1);
        let height = ((local.height * scale_y).round() as usize).max(1);
        let x1 = (x + width).min(page_width);
        let y1 = (y + height).min(page_height);
        let crop_width = x1.saturating_sub(x);
        let crop_height = y1.saturating_sub(y);
        let mut pixels = Vec::with_capacity(crop_width * crop_height * 4);
        if crop_width > 0 {
            for row in y..y1 {
                let start = (row * page_width + x) * 4;
                pixels.extend_from_slice(&page.pixels()[start..start + crop_width * 4]);
            }
        }
        (crop_width, crop_height, pixels)
    }

    #[cfg(feature = "pdfium")]
    fn save_and_render_crop(
        app: &mut PdfxiApp,
        id: TabId,
        local: CanvasRect,
        tag: &str,
    ) -> (usize, usize, Vec<u8>) {
        let dir = temp_dir("render");
        let path = dir.path().join(format!("render-{tag}.pdf"));
        app.sessions
            .get_mut(&id)
            .expect("session")
            .save_as(&path)
            .expect("save the placed signature");
        let reopened = DocumentSession::open(&path).expect("reopen the saved signature");
        assert_eq!(
            reopened.document().page_count().expect("page count"),
            1,
            "the saved signature reopens as one page"
        );
        let rendered = render_saved_page(&path);
        let size = app.page_sizes[0];
        let crop = crop_viewed_rect(&rendered, size.width_pt, size.height_pt, local);
        let _ = std::fs::remove_file(&path);
        crop
    }

    #[cfg(feature = "pdfium")]
    fn place_typed_and_crop(
        rotate: i32,
        crop: Option<[i64; 4]>,
        local: CanvasRect,
        tag: &str,
    ) -> (usize, usize, Vec<u8>) {
        use crate::ui::shell::session::test_support;
        let (mut app, id) = test_support::app_with_boxes(
            [0, 0, 612, 792],
            crop,
            rotate,
            crate::Zoom::custom(1.0),
            Rotation::Deg0,
        );
        app.open_place_signature_dialog();
        app.signature_place.typed = "Ada Lovelace".to_owned();
        let page_rect = app
            .page_local_rect_to_pdf(0, local)
            .expect("the viewed spot maps to PDF");
        app.place_typed_signature_at(0, page_rect)
            .expect("place the typed stamp");
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let stamp = views
            .iter()
            .find(|view| view.kind == Some(AnnotationKind::Stamp))
            .expect("the stamp is listed");
        let placed_local = app
            .page_pdf_rect_to_local(0, stamp.rect)
            .expect("the stamp maps back to the viewed page");
        save_and_render_crop(&mut app, id, placed_local, tag)
    }

    #[cfg(feature = "pdfium")]
    fn place_image_and_crop(
        rotate: i32,
        crop: Option<[i64; 4]>,
        local: CanvasRect,
        tag: &str,
    ) -> (usize, usize, Vec<u8>) {
        use crate::ui::shell::session::test_support;
        let (mut app, id) = test_support::app_with_boxes(
            [0, 0, 612, 792],
            crop,
            rotate,
            crate::Zoom::custom(1.0),
            Rotation::Deg0,
        );
        let dir = temp_dir("asymmetric");
        let image = dir.path().join(format!("asymmetric-{tag}.png"));
        std::fs::write(&image, asymmetric_png()).expect("write the asymmetric png");
        app.open_place_signature_dialog();
        app.signature_place.mode = PlaceMode::Image;
        app.signature_place.image_path = Some(image);
        let page_rect = app
            .page_local_rect_to_pdf(0, local)
            .expect("the viewed spot maps to PDF");
        app.place_image_signature_at(0, page_rect)
            .expect("place the image signature");
        let placed_local = app
            .page_pdf_rect_to_local(0, page_rect)
            .expect("the image rect maps back to the viewed page");
        save_and_render_crop(&mut app, id, placed_local, tag)
    }

    /// Fraction of pixels whose largest channel difference exceeds `tolerance`.
    #[cfg(feature = "pdfium")]
    fn mismatch_fraction(first: &[u8], second: &[u8], tolerance: u8) -> f64 {
        assert_eq!(first.len(), second.len(), "crops must have equal size");
        let pixels = first.len() / 4;
        let differing = first
            .as_chunks::<4>()
            .0
            .iter()
            .zip(second.as_chunks::<4>().0.iter())
            .filter(|(a, b)| {
                a.iter()
                    .zip(b.iter())
                    .map(|(x, y)| u16::from(*x).abs_diff(u16::from(*y)))
                    .max()
                    .unwrap_or(0)
                    > u16::from(tolerance)
            })
            .count();
        differing as f64 / pixels.max(1) as f64
    }

    /// Fraction of pixels that are not near paper white.
    #[cfg(feature = "pdfium")]
    fn ink_fraction(rgba: &[u8]) -> f64 {
        let pixels = rgba.len() / 4;
        let inked = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[..3].iter().any(|channel| *channel < 245))
            .count();
        inked as f64 / pixels.max(1) as f64
    }

    #[cfg(feature = "pdfium")]
    fn turn_180(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(rgba.len());
        for index in (0..width * height).rev() {
            out.extend_from_slice(&rgba[index * 4..index * 4 + 4]);
        }
        out
    }

    #[cfg(feature = "pdfium")]
    fn turn_90(rgba: &[u8], width: usize, height: usize) -> (usize, usize, Vec<u8>) {
        let out_width = height;
        let out_height = width;
        let mut out = vec![0u8; rgba.len()];
        for y in 0..height {
            for x in 0..width {
                let source = (y * width + x) * 4;
                let target = ((x * out_width) + (height - 1 - y)) * 4;
                out[target..target + 4].copy_from_slice(&rgba[source..source + 4]);
            }
        }
        (out_width, out_height, out)
    }

    /// Centre a signature crop in a square white tile so a quarter turn is comparable.
    #[cfg(feature = "pdfium")]
    const RENDER_TILE: usize = 220;

    #[cfg(feature = "pdfium")]
    fn pad_tile(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
        assert!(width <= RENDER_TILE && height <= RENDER_TILE);
        let mut out = vec![255u8; RENDER_TILE * RENDER_TILE * 4];
        let left = (RENDER_TILE - width) / 2;
        let top = (RENDER_TILE - height) / 2;
        for row in 0..height {
            let source = row * width * 4;
            let target = ((top + row) * RENDER_TILE + left) * 4;
            out[target..target + width * 4].copy_from_slice(&rgba[source..source + width * 4]);
        }
        out
    }

    #[cfg(feature = "pdfium")]
    fn assert_rendered_match(
        label: &str,
        reference: &(usize, usize, Vec<u8>),
        actual: &(usize, usize, Vec<u8>),
    ) {
        assert_eq!(
            (actual.0, actual.1),
            (reference.0, reference.1),
            "{label}: crop size"
        );
        assert!(
            ink_fraction(&reference.2) > 0.002,
            "{label}: the reference crop must contain the signature"
        );
        let fraction = mismatch_fraction(&reference.2, &actual.2, 24);
        assert!(
            fraction <= 0.02,
            "{label}: {:.2}% of pixels differ from the upright /Rotate 0 crop",
            fraction * 100.0
        );
    }

    #[cfg(feature = "pdfium")]
    fn assert_not_upright_when_turned(
        label: &str,
        reference: &(usize, usize, Vec<u8>),
        actual: &(usize, usize, Vec<u8>),
    ) {
        let upside_down = turn_180(&actual.2, actual.0, actual.1);
        let fraction = mismatch_fraction(&reference.2, &upside_down, 24);
        assert!(
            fraction > 0.05,
            "{label}: turning the crop 180 degrees overlapped the upright crop ({:.2}%)",
            fraction * 100.0
        );

        let reference_tile = pad_tile(&reference.2, reference.0, reference.1);
        let actual_tile = pad_tile(&actual.2, actual.0, actual.1);
        let (width, height, quarter_turned) = turn_90(&actual_tile, RENDER_TILE, RENDER_TILE);
        assert_eq!((width, height), (RENDER_TILE, RENDER_TILE));
        let fraction = mismatch_fraction(&reference_tile, &quarter_turned, 24);
        assert!(
            fraction > 0.05,
            "{label}: turning the crop 90 degrees overlapped the upright crop ({:.2}%)",
            fraction * 100.0
        );
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn a_typed_stamp_renders_upright_on_every_page_rotation() {
        let local = viewed_signature_rect();
        let base = place_typed_and_crop(0, None, local, "typed-0");
        for rotate in [90, 180, 270] {
            let actual = place_typed_and_crop(rotate, None, local, &format!("typed-{rotate}"));
            assert_rendered_match(&format!("typed /Rotate {rotate}"), &base, &actual);
            assert_not_upright_when_turned(&format!("typed /Rotate {rotate}"), &base, &actual);
        }
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn an_image_signature_renders_upright_on_every_page_rotation() {
        let local = viewed_signature_rect();
        let base = place_image_and_crop(0, None, local, "image-0");
        for rotate in [90, 180, 270] {
            let actual = place_image_and_crop(rotate, None, local, &format!("image-{rotate}"));
            assert_rendered_match(&format!("image /Rotate {rotate}"), &base, &actual);
            assert_not_upright_when_turned(&format!("image /Rotate {rotate}"), &base, &actual);
        }
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn a_moved_typed_stamp_stays_upright_after_save_and_reopen() {
        use crate::ui::shell::session::test_support;
        let local = viewed_signature_rect();
        let base = place_typed_and_crop(0, None, local, "moved-base");
        let (mut app, id) = test_support::app_with_boxes(
            [0, 0, 612, 792],
            None,
            90,
            crate::Zoom::custom(1.0),
            Rotation::Deg0,
        );
        app.open_place_signature_dialog();
        app.signature_place.typed = "Ada Lovelace".to_owned();
        let page_rect = app
            .page_local_rect_to_pdf(0, local)
            .expect("the viewed spot maps to PDF");
        app.place_typed_signature_at(0, page_rect)
            .expect("place the typed stamp");
        drag_placed_annotation(&mut app, id, AnnotationKind::Stamp);
        let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
            .expect("annotations read");
        let moved = views
            .iter()
            .find(|view| view.kind == Some(AnnotationKind::Stamp))
            .expect("the moved stamp is listed");
        let moved_local = app
            .page_pdf_rect_to_local(0, moved.rect)
            .expect("the moved stamp maps back to the viewed page");
        let actual = save_and_render_crop(&mut app, id, moved_local, "moved-90");
        assert_rendered_match("moved typed /Rotate 90", &base, &actual);
        assert_not_upright_when_turned("moved typed /Rotate 90", &base, &actual);
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn a_cropped_rotate_90_page_stamp_renders_upright() {
        let local = viewed_signature_rect();
        let base = place_typed_and_crop(0, None, local, "crop-base");
        let actual = place_typed_and_crop(90, Some([50, 60, 562, 732]), local, "crop-90");
        assert_rendered_match("cropped typed /Rotate 90", &base, &actual);
        assert_not_upright_when_turned("cropped typed /Rotate 90", &base, &actual);
    }

    /// Map a PDF rectangle to the viewed page and assert the card's 36 pt
    /// bottom-right margins and 220x56 size.
    fn assert_viewed_default(app: &PdfxiApp, page: usize, pdf_rect: Rect) -> CanvasRect {
        let viewed = app
            .page_pdf_rect_to_local(page, pdf_rect)
            .expect("the default rectangle maps to the viewed page");
        let size = app.page_sizes[page];
        assert!(
            near(viewed.width, SIGNATURE_SIZE_PT.0) && near(viewed.height, SIGNATURE_SIZE_PT.1),
            "the default rectangle must be 220x56 as viewed, got {viewed:?}"
        );
        assert!(
            near(size.width_pt - (viewed.x + viewed.width), 36.0),
            "right margin must be 36 pt on {size:?}, got {viewed:?}"
        );
        assert!(
            near(size.height_pt - (viewed.y + viewed.height), 36.0),
            "bottom margin must be 36 pt on {size:?}, got {viewed:?}"
        );
        viewed
    }

    #[test]
    fn the_card_default_rect_sits_on_the_viewed_bottom_right_on_every_rotation() {
        use crate::ui::shell::session::test_support;
        for (media, crop) in [
            ([0, 0, 612, 792], None),
            ([0, 0, 612, 792], Some([50, 60, 562, 732])),
            ([20, 30, 632, 822], None),
            ([20, 30, 632, 822], Some([40, 50, 602, 802])),
        ] {
            for rotate in [0, 90, 180, 270] {
                let (mut app, _id) = test_support::app_with_boxes(
                    media,
                    crop,
                    rotate,
                    crate::Zoom::custom(1.0),
                    Rotation::Deg0,
                );
                app.open_place_signature_dialog();
                let (_, page, pdf_rect, _) = app
                    .placement_target()
                    .expect("the card has a default placement");
                assert_viewed_default(&app, page, pdf_rect);
            }
        }
    }

    /// Rotation 0 keeps the exact PDF rectangle the card used before the
    /// viewed-space rewrite.
    #[test]
    fn the_card_default_rect_on_rotation_zero_is_unchanged() {
        use crate::ui::shell::session::test_support;
        for (media, crop, expected) in [
            (
                [0, 0, 612, 792],
                None,
                Rect::saturating(356.0, 36.0, 576.0, 92.0),
            ),
            (
                [0, 0, 612, 792],
                Some([50, 60, 562, 732]),
                Rect::saturating(306.0, 96.0, 526.0, 152.0),
            ),
            (
                [20, 30, 632, 822],
                None,
                Rect::saturating(376.0, 66.0, 596.0, 122.0),
            ),
            (
                [20, 30, 632, 822],
                Some([40, 50, 602, 802]),
                Rect::saturating(346.0, 86.0, 566.0, 142.0),
            ),
        ] {
            let (mut app, _id) = test_support::app_with_boxes(
                media,
                crop,
                0,
                crate::Zoom::custom(1.0),
                Rotation::Deg0,
            );
            app.open_place_signature_dialog();
            let (_, _, actual, _) = app
                .placement_target()
                .expect("the card has a default placement");
            assert!(
                near(actual.x0(), expected.x0())
                    && near(actual.y0(), expected.y0())
                    && near(actual.x1(), expected.x1())
                    && near(actual.y1(), expected.y1()),
                "rotation 0 default {actual:?} != pre-fix {expected:?}"
            );
        }
    }

    #[test]
    fn the_card_default_rect_clamps_on_a_small_page() {
        use crate::ui::shell::session::test_support;
        for (media, expected_y) in [([0, 0, 180, 80], 0.0), ([0, 0, 200, 120], 28.0)] {
            let (mut app, _id) = test_support::app_with_boxes(
                media,
                None,
                0,
                crate::Zoom::custom(1.0),
                Rotation::Deg0,
            );
            app.open_place_signature_dialog();
            let (_, page, pdf_rect, _) = app
                .placement_target()
                .expect("the card has a default placement");
            let viewed = app
                .page_pdf_rect_to_local(page, pdf_rect)
                .expect("the default rectangle maps to the viewed page");
            assert!(
                near(viewed.x, 0.0),
                "the short width anchors at 0: {viewed:?}"
            );
            assert!(
                near(viewed.y, expected_y),
                "the short page clamps vertically to {expected_y}: {viewed:?}"
            );
            assert!(near(viewed.width, 220.0) && near(viewed.height, 56.0));
        }
    }

    #[test]
    fn the_card_place_buttons_use_the_viewed_bottom_right_for_all_modes() {
        use crate::ui::shell::session::test_support;
        let media = [20, 30, 632, 822];
        let crop = Some([40, 50, 602, 802]);
        for rotate in [0, 90, 180, 270] {
            // Typed: the committed stamp is the default rectangle.
            let (mut app, id) = test_support::app_with_boxes(
                media,
                crop,
                rotate,
                crate::Zoom::custom(1.0),
                Rotation::Deg0,
            );
            app.open_place_signature_dialog();
            app.signature_place.typed = "Ada Lovelace".to_owned();
            app.place_typed_signature();
            let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
                .expect("annotations read");
            let stamp = first_of_kind(&views, AnnotationKind::Stamp);
            let typed_viewed = assert_viewed_default(&app, 0, stamp.rect);

            // Drawn: the ink bounds sit inside the same default rectangle.
            let (mut app, id) = test_support::app_with_boxes(
                media,
                crop,
                rotate,
                crate::Zoom::custom(1.0),
                Rotation::Deg0,
            );
            app.open_place_signature_dialog();
            app.signature_place.mode = PlaceMode::Drawn;
            app.signature_place.draw_points = vec![(0.0, 0.0), (1.0, 1.0)];
            app.place_drawn_signature();
            let views = list_annotations(app.sessions.get(&id).expect("session").document(), 0)
                .expect("annotations read");
            let ink = first_of_kind(&views, AnnotationKind::Pencil);
            let ink_viewed = app
                .page_pdf_rect_to_local(0, ink.rect)
                .expect("ink maps to the viewed page");
            assert!(
                ink_viewed.x >= typed_viewed.x - 2.0
                    && ink_viewed.y >= typed_viewed.y - 2.0
                    && ink_viewed.x + ink_viewed.width <= typed_viewed.x + typed_viewed.width + 2.0
                    && ink_viewed.y + ink_viewed.height
                        <= typed_viewed.y + typed_viewed.height + 2.0,
                "drawn ink {ink_viewed:?} must sit inside the default {typed_viewed:?}"
            );
            assert!(
                (ink_viewed.x + ink_viewed.width / 2.0
                    - (typed_viewed.x + typed_viewed.width / 2.0))
                    .abs()
                    < 2.0
                    && (ink_viewed.y + ink_viewed.height / 2.0
                        - (typed_viewed.y + typed_viewed.height / 2.0))
                        .abs()
                        < 2.0,
                "drawn ink must be centred in the default rectangle"
            );

            // Image: the placed image XObject is page content in the same box.
            let (mut app, id) = test_support::app_with_boxes(
                media,
                crop,
                rotate,
                crate::Zoom::custom(1.0),
                Rotation::Deg0,
            );
            let dir = temp_dir("default-image");
            let image = dir.path().join(format!("default-image-{rotate}.png"));
            std::fs::write(&image, TINY_PNG).expect("write the png");
            app.open_place_signature_dialog();
            app.signature_place.mode = PlaceMode::Image;
            app.signature_place.image_path = Some(image);
            app.place_image_signature();
            assert!(
                app.signature_place.error.is_none(),
                "image placement failed: {:?}",
                app.signature_place.error
            );
            let objects = list_objects(app.sessions.get(&id).expect("session").document(), 0)
                .expect("objects read");
            let placed = objects
                .iter()
                .find(|object| object.kind == ObjectKind::Image)
                .expect("the placed image is listed");
            // An image keeps its aspect ratio (BUG-058), so the 1x1 test image
            // is fitted to the box height and centred inside the default box
            // rather than stretched across it.
            let image_viewed = app
                .page_pdf_rect_to_local(0, placed.rect)
                .expect("the image maps to the viewed page");
            assert!(
                near(image_viewed.width, 56.0) && near(image_viewed.height, 56.0),
                "a square image is fitted to 56x56 as viewed: {image_viewed:?}"
            );
            assert!(
                near(
                    image_viewed.x + image_viewed.width / 2.0,
                    typed_viewed.x + typed_viewed.width / 2.0
                ) && near(
                    image_viewed.y + image_viewed.height / 2.0,
                    typed_viewed.y + typed_viewed.height / 2.0
                ),
                "the fitted image is centred in the default box: {image_viewed:?} vs {typed_viewed:?}"
            );
        }
    }
}
