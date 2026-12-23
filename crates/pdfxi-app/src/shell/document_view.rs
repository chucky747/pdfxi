//! Document canvas, page pill, and raster/texture helpers.

use crate::design::{Palette, motion, radii};
#[cfg(feature = "pdfium")]
use crate::raster::RasterKey;
#[cfg(feature = "pdfium")]
use crate::ui::LiveTexture;
use crate::ui::*;
use crate::{CanvasLayout, CanvasPoint, CanvasRect, CanvasSize, FindMatch, PaneRect};
#[cfg(feature = "pdfium")]
use crate::{Rotation, uv_quad_for_rotation};

/// Paint a cached page texture into `rect`, rotating the texture UVs so the
/// raster appears turned rather than stretched into a swapped page rectangle.
///
/// The four UV corners come from [`uv_quad_for_rotation`]; they are assigned to
/// the displayed rectangle's corners in `(top-left, top-right, bottom-right,
/// bottom-left)` order and drawn as two triangles. This is a pure GPU-side
/// transform - no re-render or blocking I/O is involved.
#[cfg(feature = "pdfium")]
fn paint_rotated_image(
    painter: &egui::Painter,
    texture_id: egui::TextureId,
    rect: egui::Rect,
    rotation: Rotation,
) {
    let uv = uv_quad_for_rotation(rotation);
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    let mut mesh = egui::Mesh::with_texture(texture_id);
    for (corner, (u, v)) in corners.iter().zip(uv.iter()) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *corner,
            uv: egui::pos2(*u, *v),
            color: egui::Color32::WHITE,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// Whether the canvas layer owns the pointer at a position that an `egui` area
/// could be covering.
///
/// BUG-018: the canvas paints on the central panel's layer, while the Sign
/// card, the Place signature card, the Help window and every other card are
/// `egui` areas painted above it. [`egui::Context::layer_id_at`] reports the
/// topmost *interactable* area under a position, so a position covered by one
/// of them does not belong to the canvas: pressing, dragging, deleting,
/// placing and the placement cues all have to skip it. `layer_at == None`
/// means no area covers the position (or the pointer is outside the window),
/// and the canvas keeps the gesture exactly as before.
#[must_use]
pub(crate) fn canvas_owns_pointer(layer_at: Option<egui::LayerId>, canvas: egui::LayerId) -> bool {
    layer_at.is_none_or(|layer| layer == canvas)
}

/// [`canvas_owns_pointer`] resolved through `ui` for `pointer`.
///
/// `None` (no pointer in this frame) counts as owned: only an overlay drawn
/// over the pointer takes the gesture away, never the absence of a pointer.
#[must_use]
pub(crate) fn canvas_owns_pointer_at(ui: &egui::Ui, pointer: Option<egui::Pos2>) -> bool {
    pointer.is_none_or(|pos| canvas_owns_pointer(ui.ctx().layer_id_at(pos), ui.layer_id()))
}

/// Whether the canvas owns `pointer` both by layer and by visible area.
///
/// BUG-032: every shell bar and panel (title bar, command bar, find bar, rail,
/// Pages, Tools, status line and bottom bar) is a separate `egui` panel drawn
/// on the *same* background layer as the canvas, so a layer check alone accepts
/// a press over them. The visible canvas is the document view's clip
/// rectangle; a pointer outside it belongs to a panel even when the layer
/// matches. `None` (no pointer in this frame) counts as owned.
#[must_use]
pub(crate) fn canvas_owns_canvas_pointer(ui: &egui::Ui, pointer: Option<egui::Pos2>) -> bool {
    pointer.is_none_or(|pos| canvas_owns_pointer_at(ui, Some(pos)) && ui.clip_rect().contains(pos))
}

/// The visible canvas region for one document pane.
///
/// [`Self::new`] records the pane's visible document area, so every canvas
/// gesture can require both the background layer and this rectangle
/// ([`Self::owns`]). The shell draws its bars and side panels before the
/// central panel, so the central panel's clip rectangle never includes them; in
/// a split view each pane's scope clips to its own half.
///
/// The region is deliberately **not** reserved with `egui::Ui::interact`:
/// that created a `Custom` widget with no accessible name, which UI Automation
/// reported as an unnamed invokable control in every document and forms shell
/// (T-0453). Layer plus rectangle containment is enough to exclude the shell
/// bars and panels, and the canvas itself exposes no interactive node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CanvasGate {
    /// The visible canvas rectangle in screen points.
    rect: egui::Rect,
}

impl CanvasGate {
    /// Record the pane's visible area as the canvas region.
    ///
    /// The region is the pane's clip rectangle intersected with its allocated
    /// area, never the whole screen: the shell bars and panels are separate
    /// `egui` panels and lie outside it (BUG-032). Call it on the pane's own
    /// `Ui` before any inner-margin frame: `Frame::show` keeps the parent clip,
    /// so building the gate inside the frame would drop the 18-point paint
    /// margin while the page raster and the preview still reach it (T-0454).
    pub(crate) fn new(ui: &egui::Ui) -> Self {
        let rect = ui.clip_rect().intersect(ui.max_rect());
        Self { rect }
    }

    /// Whether a canvas gesture may act at `pointer`.
    ///
    /// All three conditions must hold: the canvas layer owns the position (no
    /// `egui` area covers it), the position is inside the visible canvas
    /// rectangle, and it is inside the pane's clip rectangle. `None` counts as
    /// owned because it cannot start a gesture.
    pub(crate) fn owns(&self, ui: &egui::Ui, pointer: Option<egui::Pos2>) -> bool {
        pointer.is_none_or(|pos| {
            canvas_owns_pointer_at(ui, Some(pos))
                && self.rect.contains(pos)
                && ui.clip_rect().contains(pos)
        })
    }
}

impl PdfxiApp {
    /// Rasterize the pages visible in `layout` into the cache (PDFium build only).
    ///
    /// A fresh [`CancellationToken`] is scoped to this frame; the renderer
    /// checks it between steps so a closed document can stop outstanding work.
    /// Each raster is keyed by that page's effective rotation, matching the
    /// rotation used when painting the cached texture below.
    #[cfg(feature = "pdfium")]
    pub(crate) fn ensure_rasters(&mut self, layout: &CanvasLayout, pixel_ratio: f32) {
        let Some(renderer) = self.pdfium_renderer.as_ref() else {
            return;
        };
        let scroll = CanvasPoint::new(self.scroll_x, self.scroll_y);
        let token = self.raster_cancel.clone();
        match self.raster_cache.ensure_visible_capped_at(
            renderer,
            layout,
            scroll,
            pixel_ratio,
            &token,
            RASTERS_PER_FRAME,
            &mut |_| {},
        ) {
            Ok(_) => {}
            Err(error) => self.fail(format!("Render error: {error}")),
        }
    }

    /// Render `page` into the raster cache at `scale` device pixels per PDF
    /// point when it is not cached yet.
    ///
    /// Presentation mode paints one page at a time and cannot reuse the canvas
    /// visibility pass, so it renders the presented page synchronously. The
    /// cache key matches what [`Self::raster_texture`] asks for, so the bitmap
    /// is reused across frames and only re-rendered after a scale change.
    #[cfg(feature = "pdfium")]
    pub(crate) fn ensure_presentation_raster(&mut self, page: usize, scale: f32) {
        let Some(renderer) = self.pdfium_renderer.as_ref() else {
            return;
        };
        let key = RasterKey::new(page, scale, Rotation::Deg0);
        if self.raster_cache.contains(key) {
            return;
        }
        let token = self.raster_cancel.clone();
        match renderer.render_page(PageIndex::new(page), scale, &token, &mut |_| {}) {
            Ok(rendered) => self.raster_cache.put(key, rendered),
            Err(error) => self.fail(format!("Render error: {error}")),
        }
    }

    /// Presentation rendering is a no-op without the native renderer.
    ///
    /// Presentation mode always paints the placeholder page when PDFium is not
    /// compiled in, so there is no raster to fill. The no-op keeps the
    /// `ui`-without-`pdfium` build compiling without weakening the pdfium path.
    #[cfg(not(feature = "pdfium"))]
    pub(crate) fn ensure_presentation_raster(&mut self, _page: usize, _scale: f32) {}

    /// Upload the cached raster for `page` into a reusable `egui` texture.
    ///
    /// Returns `None` when the page is not cached or its pixel buffer is not a
    /// valid tightly packed RGBA image. The handle is reused across frames and
    /// only re-uploaded when the scale or rotation key changes.
    #[cfg(feature = "pdfium")]
    pub(crate) fn raster_texture(
        &mut self,
        ctx: &egui::Context,
        page: usize,
        scale: f32,
        rotation: Rotation,
    ) -> Option<egui::TextureHandle> {
        let key = RasterKey::new(page, scale, rotation);
        // Clone out of the cache so the pixel borrow does not overlap the
        // mutable borrow of the texture map below.
        let raster = self.raster_cache.get(key)?.clone();
        let width = raster.width() as usize;
        let height = raster.height() as usize;
        let pixels = raster.pixels();
        let expected = width.checked_mul(height)?.checked_mul(4)?;
        if width == 0 || height == 0 || pixels.len() != expected {
            return None;
        }
        let image = || egui::ColorImage::from_rgba_unmultiplied([width, height], pixels);
        let scale_bits = key.scale_bits();
        let rotation_degrees = key.rotation_degrees();
        let generation = self.render_generation;
        match self.textures.get_mut(&page) {
            Some(live)
                if live.scale_bits == scale_bits
                    && live.rotation == rotation_degrees
                    && live.generation == generation => {}
            Some(live) => {
                live.handle.set(image(), egui::TextureOptions::LINEAR);
                live.scale_bits = scale_bits;
                live.rotation = rotation_degrees;
                live.generation = generation;
            }
            None => {
                let handle = ctx.load_texture(
                    format!("pdfxi-page-{page}"),
                    image(),
                    egui::TextureOptions::LINEAR,
                );
                self.textures.insert(
                    page,
                    LiveTexture {
                        handle,
                        scale_bits,
                        rotation: rotation_degrees,
                        generation,
                    },
                );
            }
        }
        self.textures.get(&page).map(|live| live.handle.clone())
    }

    /// Whether the canvas may draw interactive form widgets this frame.
    ///
    /// Widgets are suppressed only while a placement or comment press is held,
    /// so one press cannot both place/select and toggle a field. An open Place
    /// signature card on its own changes nothing: the user keeps typing in the
    /// card, and the page's fields stay usable between gestures.
    #[must_use]
    pub(crate) fn canvas_form_widgets_active(&self) -> bool {
        !self.signature_place.press_held && !self.comments.press_held
    }

    /// Render the document canvas, or the empty Home state with no document.
    ///
    /// With a split active this paints the active tab twice, each pane at its
    /// own scroll offset, with the configured divider between them.
    pub(crate) fn canvas_ui(&mut self, ui: &mut egui::Ui) {
        if self.state.active_tab().is_none() {
            self.canvas_content_ui(ui);
            return;
        }
        let Some(split) = self.split else {
            self.canvas_content_ui(ui);
            return;
        };
        let width = ui.available_width().max(1.0);
        let height = ui.available_height().max(1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let viewport = PaneRect::new(0, 0, width as u32, height as u32);
        let Ok(geometry) = split.layout.geometry(viewport) else {
            self.canvas_content_ui(ui);
            return;
        };
        let base = ui.min_rect().left_top();
        let mut scroll = split.scroll;
        for (index, pane) in [geometry.first, geometry.second].into_iter().enumerate() {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_wrap)]
            let rect = egui::Rect::from_min_size(
                base + egui::vec2(pane.x as f32, pane.y as f32),
                egui::vec2(pane.width as f32, pane.height as f32),
            );
            let saved = (self.scroll_x, self.scroll_y);
            self.scroll_x = scroll[index].x;
            self.scroll_y = scroll[index].y;
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                self.canvas_content_ui(ui);
            });
            scroll[index] = CanvasPoint::new(self.scroll_x, self.scroll_y);
            self.scroll_x = saved.0;
            self.scroll_y = saved.1;
        }
        if let Some(view) = self.split.as_mut() {
            view.scroll = scroll;
        }
        let palette = Palette::for_mode(self.theme);
        #[allow(clippy::cast_precision_loss)]
        let divider = egui::Rect::from_min_size(
            base + egui::vec2(
                geometry.divider.rect.x as f32,
                geometry.divider.rect.y as f32,
            ),
            egui::vec2(
                geometry.divider.rect.width as f32,
                geometry.divider.rect.height as f32,
            ),
        );
        ui.painter().rect_filled(divider, 0.0, palette.border);
    }

    /// Render one canvas pane, or the empty Home state with no document.
    pub(crate) fn canvas_content_ui(&mut self, ui: &mut egui::Ui) {
        let palette = Palette::for_mode(self.theme);
        // T-0454: the interaction gate is the whole visible pane, not the
        // frame's inner content rect. The 18-point inner margin is only paint
        // padding: `Frame::show` keeps the parent clip, so the page raster, the
        // comment preview and the placement cue all reach into that strip while
        // `clip_rect ∩ max_rect` inside the frame stopped one margin short.
        // Building the gate before the frame makes the gate, the clip and the
        // preview agree, so a click six points inside the pane edge still maps.
        let canvas = CanvasGate::new(ui);
        egui::Frame::new()
            .fill(palette.canvas)
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                if self.state.active_tab().is_none() {
                    self.empty_home_ui(ui, palette);
                    return;
                }
                self.refresh_signature_readout();
                // DESIGN.md 9.2: a tab switch crossfades the page content over
                // m-base. Every activation of another tab starts a fresh fade;
                // reduced motion is instant.
                let fade = motion::animate_in(
                    ui.ctx(),
                    egui::Id::new("pdfxi.tab-crossfade"),
                    egui::Id::new(self.state.active_tab_id()),
                    motion::Token::Base,
                );
                #[cfg(test)]
                ui.ctx()
                    .data_mut(|data| data.insert_temp(egui::Id::new("pdfxi.tab-fade"), fade));
                ui.multiply_opacity(fade);
                let viewport = CanvasSize::new(ui.available_width(), ui.available_height());
                let origin = ui.min_rect().left_top();
                // BUG-071: a question owns the frame. The scrim and the disabled
                // shell stop pointer widgets, but the canvas reads raw wheel,
                // drag and press state, so gate every one of them here too.
                let question_open = self.modal_open().is_some();
                // egui reports Ctrl+wheel and trackpad pinch as a zoom delta and
                // keeps them out of the scroll delta. Resolve that delta before
                // the layout is built so the canvas paints the new scale in the
                // same frame, anchored under the pointer.
                let (zoom_delta, zoom_pointer) = ui.input(|input| {
                    (
                        input.zoom_delta(),
                        input
                            .pointer
                            .hover_pos()
                            .or_else(|| input.pointer.interact_pos()),
                    )
                });
                // DESIGN.md 6.12/10: wheel (and Ctrl+wheel) over the rail, a
                // panel or a floating card belongs to that surface, never to
                // the document behind it. The gate is the whole visible pane,
                // including the 18 pt paint margin, so the strip beside the
                // page still scrolls; only the shell outside it or an Area
                // (card, popup, menu) under the pointer takes the wheel away.
                let pointer_over_canvas = canvas.owns(ui, zoom_pointer);
                let zoomed =
                    if !question_open && (zoom_delta - 1.0).abs() > 0.001 && pointer_over_canvas {
                        // egui smooths the zoom over several frames; keep painting
                        // until the delta settles instead of waiting for the next
                        // wheel event.
                        ui.ctx().request_repaint();
                        layout_for_state(&self.state, viewport, &self.page_sizes).and_then(|old| {
                            self.zoom_canvas_at(&old, zoom_delta, zoom_pointer, origin, viewport)
                        })
                    } else {
                        None
                    };
                let Some(layout) =
                    zoomed.or_else(|| layout_for_state(&self.state, viewport, &self.page_sizes))
                else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(48.0);
                        ui.label(egui::RichText::new(canvas_placeholder(&self.state)).weak());
                    });
                    return;
                };

                // Fill the LRU cache with real rasters before painting. This
                // happens only with PDFium; otherwise the placeholder stands.
                #[cfg(feature = "pdfium")]
                let pixels_per_point = ui.ctx().pixels_per_point();
                #[cfg(feature = "pdfium")]
                self.ensure_rasters(&layout, pixels_per_point);

                let origin = ui.min_rect().left_top();
                // Centre a page narrower than the viewport; wider pages keep
                // normal left-aligned scrolling with no extra offset.
                let pad_x = canvas_pad_x(&layout, viewport);
                let text_tool = super::comments::text_tool_owns_press(
                    self.edit.active,
                    self.note_tool_active(),
                    self.state.active_tool(),
                );
                let (
                    mut scroll_delta,
                    hover,
                    mut pressed,
                    mut released,
                    mut dragging,
                    mut delete_pressed,
                    mut double_clicked,
                ) = ui.input(|input| {
                    let pointer = &input.pointer;
                    let pressed = pointer.primary_pressed();
                    (
                        input.smooth_scroll_delta,
                        // `interact_pos` is present on the frame of a press
                        // even when `hover_pos` is not; using both makes a
                        // drag anchor reliably on the first frame.
                        pointer.interact_pos().or_else(|| pointer.hover_pos()),
                        pressed,
                        pointer.primary_released(),
                        pointer.primary_down() && !pressed,
                        input.key_pressed(egui::Key::Delete),
                        pointer.button_double_clicked(egui::PointerButton::Primary),
                    )
                });
                if question_open {
                    scroll_delta = egui::Vec2::ZERO;
                    pressed = false;
                    released = false;
                    dragging = false;
                    delete_pressed = false;
                    double_clicked = false;
                } else if !pointer_over_canvas {
                    // DESIGN.md 6.12: wheel over a panel or the rail scrolls
                    // that surface only; the document keeps its offset.
                    scroll_delta = egui::Vec2::ZERO;
                }

                // Scroll, clamped to the laid-out content (never blocks on I/O).
                let scrolled = canvas_scroll_from_wheel(
                    CanvasPoint::new(self.scroll_x, self.scroll_y),
                    scroll_delta,
                );
                let scrolled = layout.clamp_scroll(scrolled.x, scrolled.y);
                self.scroll_x = scrolled.x;
                self.scroll_y = scrolled.y;

                // A thumbnail click scrolls the canvas to that page. The scroll
                // is applied here because this is where a layout is available.
                if let Some(page) = self.pending_page_scroll.take() {
                    self.scroll_y = scroll_offset_for_page(&layout, page);
                }

                // Opening a signed document reveals its signature block instead
                // of leaving it below the initial viewport.
                if let Some(page) = self.pending_signature_scroll.take()
                    && self.signature_badge_visible()
                {
                    self.scroll_y = self.signature_scroll_target(&layout, page, viewport.height);
                }

                // A find navigation request scrolls the current match into view
                // once a layout is available, using the pure helper below.
                if self.pending_scroll {
                    if let Some(page) = self.find.current().map(FindMatch::page) {
                        self.scroll_y = scroll_offset_for_page(&layout, page);
                    }
                    self.pending_scroll = false;
                }

                // A card that placed something without a layout (the Place
                // signature card) asks for the rectangle to be revealed now
                // (BUG-053).
                if let Some((page, rect)) = self.pending_reveal.take() {
                    let revealed = reveal_rect_scroll(
                        &layout,
                        page,
                        rect,
                        viewport,
                        CanvasPoint::new(self.scroll_x, self.scroll_y),
                    );
                    self.scroll_x = revealed.x;
                    self.scroll_y = revealed.y;
                }

                // Keep the thumbnail pane's active tile in sync with canvas
                // scrolling. A change asks the pane to scroll that row into view
                // on its next frame; an unchanged frame leaves manual pane
                // scrolling alone.
                let _ = self.sync_active_page_from_canvas(&layout);

                // BUG-032: the canvas paints on the same background layer as
                // the title bar, command bar, find bar, rail, Pages, Tools,
                // status line and bottom bar, so the layer alone cannot decide
                // whether a press belongs to the page: a click over a bar or a
                // thumbnail would map onto a hidden part of the page (placing
                // an armed signature, selecting or deleting a hidden note).
                // Reserve the visible document pane as the canvas interaction
                // region and require every gesture to land inside it as well as
                // on the canvas layer. The gate is built before the frame, so it
                // covers the pane's full visible area including the paint margin
                // (T-0454).
                let pointer_owned = !question_open && canvas.owns(ui, hover);

                // Signature placement: while the Place signature card is armed,
                // a visible-canvas press places the signature at the pointer and
                // owns the press, so no text selection or comment lands under
                // it. A press over any shell bar or panel is not the canvas.
                let card_owns_pointer = self.signature_card_owns_pointer(hover);
                if pressed && card_owns_pointer {
                    // The card's own window owns the gesture even before the
                    // page is armed; the release must not reach a form widget.
                    self.signature_place.press_held = true;
                }
                let signature_press_owned = pressed
                    && pointer_owned
                    && self.signature_placement_armed()
                    && self.signature_place_press(&layout, origin, pad_x, hover);

                // Resolve the pointer once and decide whether a comment owns the
                // press before text selection or a form widget can see it. A
                // comment label drawn over a form field must not also toggle or
                // type the widget, and a press on a note must not start a text
                // selection underneath it. The PDF point is only computed for a
                // gated pointer, so no mapping can run for a bar or panel press.
                let pointer_pdf = if pointer_owned {
                    hover.and_then(|pos| {
                        let point =
                            screen_to_canvas(pos, origin, self.scroll_x - pad_x, self.scroll_y);
                        let (page, x_down, y_down) = layout.page_point(point)?;
                        self.page_local_to_pdf(page, x_down, y_down)
                            .map(|pdf| (page, pdf.x, pdf.y))
                    })
                } else {
                    None
                };
                // A press on a note selects and drags it. Nothing else is
                // consulted about the thread popup: its window is an `egui`
                // area, so `pointer_owned` is already false under it while a
                // press outside it belongs to the canvas. A stale popup flag
                // therefore cannot swallow page presses (BUG-052), and a
                // visible popup does not block notes outside its own window.
                let comment_press_target = if pressed
                    && pointer_owned
                    && !self.edit.active
                    && !signature_press_owned
                    && !card_owns_pointer
                    && !self.note_tool_active()
                    && !self.note_draft_open()
                {
                    pointer_pdf.and_then(|(page, x, y)| {
                        self.comment_hit_test_object(page, x, y)
                            .map(|object| (page, object, x, y))
                    })
                } else {
                    None
                };
                let comment_press_owned = comment_press_target.is_some();
                if pressed {
                    self.comments.press_held = comment_press_owned;
                }

                // Text drag: anchor on press, advance the head while dragging.
                // The press must land on the gated canvas, but once the drag is
                // active the release is honored even when the pointer has moved
                // over a shell bar or outside the pane clip: the gesture began
                // on the page, so ignoring the release would leave the last
                // frame's head and status stale (T-0453).
                //
                // Only a drag that began on the page counts. A finished
                // selection must not follow a later press on a card or a bar:
                // pressing Redact used to stretch it to the text behind the
                // button (BUG-225).
                if pressed {
                    self.selection.end_drag();
                }
                if text_tool && !signature_press_owned && !comment_press_owned && !card_owns_pointer
                {
                    let point = hover.map(|pos| {
                        screen_to_canvas(pos, origin, self.scroll_x - pad_x, self.scroll_y)
                    });
                    if pressed && pointer_owned {
                        if let Some(point) = point {
                            self.selection.begin_at(point, &layout, &self.text_pages);
                        }
                    } else if dragging
                        && self.selection.is_dragging()
                        && let Some(point) = point
                    {
                        self.selection.update_to(point, &layout, &self.text_pages);
                    }
                    if released && self.selection.is_dragging() {
                        // Record the final head position when it still maps to
                        // the page; a release below the last line then reaches
                        // the end of the text instead of stopping short.
                        if let Some(point) = point {
                            self.selection.update_to(point, &layout, &self.text_pages);
                        }
                        let selected = self.selected_text();
                        if !selected.is_empty() {
                            self.status =
                                format!("Selected {} characters", selected.chars().count());
                            // The status line is drawn before the canvas, so the
                            // new text appears on the next frame. Without this
                            // request UI Automation never sees the selection.
                            ui.ctx().request_repaint();
                        }
                    }
                }
                if released {
                    self.selection.end_drag();
                }

                // Edit PDF tool: hit-test, move, resize and place text. The
                // tool owns the pointer only while it is active and the canvas
                // owns the pointer position. A release is always delivered, so
                // a drag that began on the page finishes even when the pointer
                // is over a panel or outside the pane clip (T-0454); the last
                // page-mapped position is the one committed, because a pointer
                // the canvas does not own is not mapped onto a hidden page
                // point behind a bar. A slow frame can hold a press and its
                // release together: the press still counts only on the page, or
                // a click on the card would drop the selection (BUG-227).
                if self.edit.active
                    && (pointer_owned || released)
                    && !signature_press_owned
                    && !card_owns_pointer
                {
                    self.edit_tool_pointer(
                        &layout,
                        origin,
                        pad_x,
                        super::edit_tool::CanvasPointer {
                            hover: if pointer_owned { hover } else { None },
                            pressed: pressed && pointer_owned,
                            released,
                            double_clicked,
                        },
                    );
                    if delete_pressed && let Err(error) = self.delete_selection() {
                        self.edit.error = Some(error);
                    }
                }

                // Comment tool: one click places a note and opens its draft.
                if !self.edit.active
                    && pointer_owned
                    && !signature_press_owned
                    && !card_owns_pointer
                    && self.note_tool_active()
                    && !self.note_draft_open()
                    && pressed
                    && let Some(pos) = hover
                {
                    let point = screen_to_canvas(pos, origin, self.scroll_x - pad_x, self.scroll_y);
                    if let Some((page, x, y_down)) = layout.page_point(point) {
                        self.begin_note_draft_at_pointer(page, x, y_down);
                    }
                }

                // Comment selection and drag: a press on a note, stamp or ink
                // annotation selects the topmost one and anchors a drag; the
                // release commits the net move as one undoable session edit. An
                // active comment drag keeps updating even while the pointer
                // crosses another overlay, like a text selection does. A drawn
                // thread window still excludes presses inside its own area
                // through `pointer_owned`; it does not block notes elsewhere
                // (BUG-052).
                if !self.edit.active
                    && (pointer_owned || released || self.comment_drag_active())
                    && !signature_press_owned
                    && !card_owns_pointer
                    && !self.note_tool_active()
                    && !self.note_draft_open()
                {
                    if pressed && pointer_owned {
                        if let Some((page, object, x, y)) = comment_press_target {
                            self.begin_comment_drag_object_at_screen(page, object, x, y, hover);
                        } else {
                            self.clear_comment_selection();
                        }
                    } else if dragging && let Some((_, x, y)) = pointer_pdf {
                        self.update_comment_drag_at_screen(x, y, hover);
                    }
                    if released && self.comment_drag_active() {
                        let (x, y) = pointer_pdf.map_or_else(
                            || self.comment_drag_pointer().unwrap_or_default(),
                            |(_, x, y)| (x, y),
                        );
                        self.finish_comment_drag_at_screen(x, y, hover);
                    }
                }

                // Record the pages this frame actually shows so Delete can act
                // on a note the user can see in Continuous view, where the tab's
                // `current_page` is only one of several visible pages.
                self.record_visible_comment_pages(&layout, origin, pad_x, ui.clip_rect());

                // Delete removes only the selected comment, independent of the
                // Undo history, while no document edit tool or text field owns
                // the key and no overlay covers the pointer.
                if delete_pressed
                    && pointer_owned
                    && !self.edit.active
                    && !self.note_tool_active()
                    && !ui.ctx().wants_keyboard_input()
                {
                    self.delete_selected_comment();
                }

                // Report the page under the cursor in canvas coordinates.

                #[cfg(feature = "pdfium")]
                let ctx = ui.ctx().clone();
                let painter = ui.painter();
                let stroke = ui.visuals().widgets.inactive.fg_stroke;
                for page in layout.pages() {
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(
                            origin.x + page.rect.x - self.scroll_x + pad_x,
                            origin.y + page.rect.y - self.scroll_y,
                        ),
                        egui::vec2(page.rect.width, page.rect.height),
                    );
                    #[cfg(feature = "pdfium")]
                    if let Some(texture) = self.raster_texture(
                        &ctx,
                        page.page,
                        page.scale * pixels_per_point,
                        page.rotation,
                    ) {
                        // Paint the real page raster inside the rotated page
                        // rectangle, rotating its UVs to match the view.
                        paint_rotated_image(painter, texture.id(), rect, page.rotation);
                        continue;
                    }
                    // Without a cached raster (or without PDFium), draw the
                    // outlined page rectangle.
                    painter.rect(
                        rect,
                        0.0,
                        egui::Color32::TRANSPARENT,
                        stroke,
                        egui::StrokeKind::Outside,
                    );
                }

                // Highlight every find match; the current one gets a stronger
                // fill and an outline. Geometry is computed by pure helpers so
                // the coordinate mapping is testable without a window. A closed
                // find bar draws nothing: the result list is cleared on close
                // and on a document change, so no other file's match can leak
                // onto this page (BUG-043).
                let current_index = self.find.current_index();
                let mut highlights: Vec<(egui::Rect, bool)> = Vec::new();
                if self.find_open {
                    for (index, find_hit) in self.find.matches().iter().enumerate() {
                        let Some(local) = match_rect(find_hit, &self.text_pages) else {
                            continue;
                        };
                        // Map the page-local match rectangle forward through the
                        // page's effective rotation so highlights follow the
                        // rotated page instead of stretching with it.
                        let Some(mapped) = layout.page_rect_to_canvas(find_hit.page(), local)
                        else {
                            continue;
                        };
                        let rect = egui::Rect::from_min_size(
                            egui::pos2(
                                origin.x + mapped.x - self.scroll_x + pad_x,
                                origin.y + mapped.y - self.scroll_y,
                            ),
                            egui::vec2(mapped.width, mapped.height),
                        );
                        highlights.push((rect, Some(index) == current_index));
                    }
                }
                for (rect, is_current) in highlights {
                    let fill = if is_current {
                        egui::Color32::from_rgba_unmultiplied(255, 196, 0, 130)
                    } else {
                        egui::Color32::from_rgba_unmultiplied(255, 230, 80, 70)
                    };
                    painter.rect_filled(rect, radii::corner(radii::R1), fill);
                    if is_current {
                        painter.rect_stroke(
                            rect,
                            radii::corner(radii::R1),
                            egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(255, 180, 0)),
                            egui::StrokeKind::Outside,
                        );
                    }
                }

                // Text selection: paint the selected span boxes above the
                // rasters and find highlights, below the interactive overlays.
                for rect in self.selection_screen_rects(&layout, origin, pad_x) {
                    painter.rect_filled(
                        rect,
                        radii::corner(radii::R1),
                        egui::Color32::from_rgba_unmultiplied(40, 110, 200, 95),
                    );
                }

                // Edit PDF selection rectangle and resize handles, above the
                // page rasters and find highlights.
                self.edit_tool_overlay(painter, &layout, origin, pad_x);

                // Form field widgets from the real AcroForm, drawn at their
                // page rectangles with the same mapping as the find and
                // annotation overlays. Text fields take focus and typing;
                // checkboxes toggle on click. A press that the signature card or
                // a comment owns suppresses them until release, so one click
                // cannot also toggle a field under the pointer; an open card by
                // itself leaves the fields usable.
                if self.canvas_form_widgets_active() {
                    self.form_widgets_ui(ui, &layout, origin, pad_x);
                }

                // E-signed chip: a label above the typed signature note, shown
                // only while the badge predicate holds for this tab.
                self.signature_badge_ui(ui, &layout, origin, pad_x);

                // Comment overlay: ghost placement marker, readable note labels
                // and the selection/drag outline, above the rasters and below
                // the thread popup.
                self.comment_overlay_ui(ui, &layout, origin, pad_x);

                // Place signature ghost: the real 220x56 pt rectangle at the
                // pointer with the armed mode's preview inside it.
                self.signature_preview_ui(ui, &layout, origin, pad_x);

                // Thread popup anchored beside the selected annotation.
                self.annotation_popup_ui(ui, &layout, origin, pad_x);

                // The signature gesture ends on a button-up frame, when form
                // widgets become interactive again. A release the app never saw
                // (focus loss) keeps them hidden only until the next button-up.
                if !pressed && !dragging {
                    self.signature_place.press_held = false;
                    self.comments.press_held = false;
                }

                // Persist the active tab's final scroll position so a later tab
                // switch can restore exactly where the user left this document.
                if let Some(tab) = self.state.active_tab_mut() {
                    tab.set_scroll_offset(CanvasPoint::new(self.scroll_x, self.scroll_y));
                }
            });
    }

    /// Apply an egui zoom delta to the active document zoom around `pointer`.
    ///
    /// `layout` is the pre-zoom layout. The rebuilt layout is returned so the
    /// caller can paint the new scale in the same frame. `pointer` is a screen
    /// position; the canvas point under it stays put, and the scroll is clamped
    /// to the new content bounds.
    fn zoom_canvas_at(
        &mut self,
        layout: &CanvasLayout,
        factor: f32,
        pointer: Option<egui::Pos2>,
        origin: egui::Pos2,
        viewport: CanvasSize,
    ) -> Option<CanvasLayout> {
        if !factor.is_finite() || factor <= 0.0 {
            return None;
        }
        let old_scale = layout.scale();
        if !old_scale.is_finite() || old_scale <= 0.0 {
            return None;
        }
        let target = Zoom::custom(old_scale * factor);
        if target.scale() == Some(old_scale) {
            return None;
        }
        if self.state.set_zoom(target).is_err() {
            return None;
        }
        let new_layout = layout_for_state(&self.state, viewport, &self.page_sizes)?;
        let new_scale = new_layout.scale();
        if !new_scale.is_finite() || new_scale <= 0.0 {
            return None;
        }
        let rel = pointer.map_or(
            egui::vec2(viewport.width * 0.5, viewport.height * 0.5),
            |pos| egui::vec2(pos.x - origin.x, pos.y - origin.y),
        );
        let scroll = zoom_anchored_scroll(
            CanvasPoint::new(self.scroll_x, self.scroll_y),
            rel,
            canvas_pad_x(layout, viewport),
            canvas_pad_x(&new_layout, viewport),
            new_scale / old_scale,
        );
        let clamped = new_layout.clamp_scroll(scroll.x, scroll.y);
        self.scroll_x = clamped.x;
        self.scroll_y = clamped.y;
        self.status = format!("Zoom: {target}");
        Some(new_layout)
    }

    /// Map the current text selection into screen rectangles for painting.
    ///
    /// Text spans are stored top-down in page points (the same frame as the
    /// page geometry), so a span box goes straight through
    /// [`CanvasLayout::page_rect_to_canvas`] and then through the origin,
    /// scroll and centring transform the page rasters use.
    fn selection_screen_rects(
        &self,
        layout: &CanvasLayout,
        origin: egui::Pos2,
        pad_x: f32,
    ) -> Vec<egui::Rect> {
        let Some(selection) = self.selection.selection() else {
            return Vec::new();
        };
        if selection.is_empty() {
            return Vec::new();
        }
        let mut rects = Vec::new();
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
            for span in page.spans() {
                let span_start = cursor;
                let span_end = cursor + span.text.chars().count();
                cursor = span_end;
                if span_end <= start || span_start >= end || span.width <= 0.0 || span.height <= 0.0
                {
                    continue;
                }
                let local = CanvasRect::new(span.x, span.y, span.width, span.height);
                let Some(mapped) = layout.page_rect_to_canvas(page_index, local) else {
                    continue;
                };
                rects.push(egui::Rect::from_min_size(
                    egui::pos2(
                        origin.x + mapped.x - self.scroll_x + pad_x,
                        origin.y + mapped.y - self.scroll_y,
                    ),
                    egui::vec2(mapped.width, mapped.height),
                ));
            }
        }
        rects
    }

    #[allow(dead_code)]
    fn cache_usage(&self) -> (usize, usize) {
        #[cfg(feature = "pdfium")]
        {
            (self.raster_cache.bytes(), self.raster_cache.max_bytes())
        }
        #[cfg(not(feature = "pdfium"))]
        {
            (0, 256 * 1024 * 1024)
        }
    }
}
