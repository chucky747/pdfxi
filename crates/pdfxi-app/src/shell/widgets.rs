//! Shared shell widgets: panel frames, icon buttons, and caption chrome.

use crate::design::{ButtonKind, ButtonState, Icon, Palette, TitlePalette, icon, metrics};
use crate::settings::WindowControlStyle;

/// Inset between the page edge and a card that opens there.
///
/// It also covers the window frame and title-bar chrome egui adds outside the
/// content width and height, so a card whose content is capped to the inset
/// page still paints inside the real page.
pub(crate) const CARD_INSET: f32 = 40.0;

/// The page (central) area the shell leaves for the document.
///
/// Every floating card is drawn after [`crate::ui::PdfxiApp::shell_ui`], so
/// `Context::available_rect` is exactly the space left after the title bar,
/// command bar, rail, side and tools panels, status line and bottom bar. A card
/// constrained to this rect cannot cover any of that chrome (BUG-071).
pub(crate) fn page_area(ctx: &egui::Context) -> egui::Rect {
    ctx.available_rect()
}

/// The page area inset by [`CARD_INSET`], never inverted.
///
/// A narrow page (assistant plus tools open at 800 wide) cannot spend 40 points
/// on each side and still give a card a usable content width, and a short page
/// cannot spend 76 points below the card. Both insets therefore shrink with the
/// page: the card still keeps its frame and inner margin inside the page, but it
/// is not squeezed into a slot narrower or shorter than its controls.
pub(crate) fn page_card_area(ctx: &egui::Context) -> egui::Rect {
    let page = page_area(ctx);
    // A narrow page also has to leave room for the window's frame and resize
    // border, which egui paints outside the content width: a 178-point content
    // slot yields a 208-point card inside a 216-point page. A wide page can
    // afford the symmetric [`CARD_INSET`].
    let (left, right) = if page.width() < 480.0 {
        (6.0, 32.0)
    } else {
        (CARD_INSET, CARD_INSET)
    };
    let bottom = if page.height() < 320.0 { 8.0 } else { 76.0 };
    let inset = egui::Rect::from_min_max(
        page.min + egui::vec2(left, 0.0),
        page.max - egui::vec2(right, bottom),
    );
    if inset.width().is_finite()
        && inset.height().is_finite()
        && inset.width() > 0.0
        && inset.height() > 0.0
    {
        inset
    } else {
        page
    }
}

/// Where a card that centres itself in the page should sit (BUG-071).
pub(crate) fn page_center(ctx: &egui::Context) -> egui::Pos2 {
    page_area(ctx).center()
}

/// Width of one side of the egui window frame around a card.
///
/// A `Window`'s `default_width`/`max_width` describe the **content** width, and
/// egui paints the frame margin outside it. A card whose content width equals
/// the page width therefore paints its frame outside the page and loses its
/// close button and inner margin. Card widths subtract both frame margins.
pub(crate) const CARD_FRAME_MARGIN: f32 = 8.0;

/// The content width a card may claim inside `page`, leaving the frame visible.
pub(crate) fn card_window_width(page: egui::Rect) -> f32 {
    (page.width() - 2.0 * CARD_FRAME_MARGIN).max(120.0)
}

/// Height of the window title bar and frame that surround a card's content.
///
/// Measured from the 800x400 review: the window rectangle is about this much
/// taller than the content the card lays out. A card body must leave it, plus
/// its pinned footer, inside the page or the window grows and pushes the footer
/// under the page edge.
pub(crate) const CARD_WINDOW_CHROME: f32 = 80.0;

/// A card body height that leaves [`CARD_WINDOW_CHROME`] and up to `reserved`
/// points for a pinned footer, never smaller than a usable scrolling row.
///
/// `reserved` is capped so a card whose caller over-reserves still keeps a body;
/// callers whose footer wraps to three rows must shorten their labels instead of
/// asking for more than two rows at 800x400.
pub(crate) fn card_body_height(page: egui::Rect, reserved: f32) -> f32 {
    (page.height() - CARD_WINDOW_CHROME - reserved.min(120.0)).max(24.0)
}

/// A vertical scrolling card body with a scrollbar that is always visible.
///
/// The bar is the cue that the card is taller than the page at 800x400; without
/// it the cut-off controls look like a dead card (BUG-071 review).
pub(crate) fn card_scroll(id: &str, max_height: f32) -> egui::ScrollArea {
    // `ScrollArea` defaults to a 64-point minimum viewport. A card body that
    // asked for less would silently take 64 and push its pinned footer off the
    // page at 800x400, so the minimum follows the requested height.
    let height = max_height.max(24.0);
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
}

/// Disable a shell surface while a question owns the frame.
///
/// Disabling the [`egui::Ui`] makes every widget in it non-interactive and marks
/// its AccessKit node disabled. A screen reader can then no longer invoke the
/// rail, toolbar, page, panels or status line behind the question even though
/// the scrim alone would only stop pointer presses (BUG-071).
pub(crate) fn block_behind_question(ui: &mut egui::Ui, question_open: bool) {
    if question_open {
        ui.disable();
    }
}

/// The colour of the question scrim; dark mode needs a deeper dim to read.
pub(crate) fn scrim_color(dark: bool) -> egui::Color32 {
    egui::Color32::from_black_alpha(if dark { 150 } else { 90 })
}

/// Paint the dimming scrim behind an open question (BUG-071).
///
/// The scrim is a full-window [`egui::Area`] in [`egui::Order::Middle`], drawn
/// after every card and before the frame ends. Layers therefore stay in this
/// order regardless of when each window first appeared:
///
/// ```text
/// Background shell < Middle cards < Middle scrim < Foreground question
/// ```
///
/// It covers the title bar and rail as well as the page, senses clicks and
/// drags so pointer presses behind the question land on it, and keeps the
/// question windows (drawn in [`egui::Order::Foreground`]) above it.
pub(crate) fn question_scrim(ctx: &egui::Context, dark: bool) {
    let rect = ctx.content_rect();
    let color = scrim_color(dark);
    egui::Area::new(egui::Id::new("pdfxi-question-scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(rect.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(rect.size(), egui::Sense::click_and_drag());
            ui.painter().rect_filled(rect, 0.0, color);
            response
        });
}

/// Panel background frame with horizontal padding.
pub(crate) fn shell_panel_frame(palette: Palette, horizontal: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.panel)
        .inner_margin(egui::Margin {
            left: horizontal,
            right: horizontal,
            top: 0,
            bottom: 0,
        })
}

/// A borderless icon button used across the shell.
pub(crate) fn shell_icon_button(
    ui: &mut egui::Ui,
    palette: Palette,
    glyph: Icon,
    size: f32,
    label: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    // Report the real enabled state so a disabled icon button is disabled in
    // the accessibility tree too, and paint it muted (egui suppresses hover
    // for disabled widgets, so this is the only disabled visual cue).
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if response.hovered() {
        ui.painter().rect_filled(rect, 7.0, palette.surface);
    }
    let color = if !enabled {
        palette.text_muted.gamma_multiply(0.5)
    } else if response.hovered() {
        palette.text
    } else {
        palette.text_muted
    };
    icon(ui.painter(), rect.shrink(size * 0.27), glyph, color);
    response
}

/// A macOS-style traffic light in the custom title bar.
///
/// The three lights are the window controls: red closes, amber minimizes and
/// green toggles maximize. The glyph appears on hover so the bar stays quiet.
pub(crate) fn traffic_light(
    ui: &mut egui::Ui,
    fill: egui::Color32,
    glyph: Icon,
    hover_text: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hover_text));
    let center = rect.center();
    let lit = if response.hovered() {
        fill.gamma_multiply(1.08)
    } else {
        fill
    };
    ui.painter().circle_filled(center, 6.0, lit);
    if response.hovered() {
        icon(
            ui.painter(),
            egui::Rect::from_center_size(center, egui::Vec2::splat(7.0)),
            glyph,
            egui::Color32::from_black_alpha(160),
        );
    }
    response.on_hover_text(hover_text)
}

/// Width of one Windows caption button in the title bar, in UI points.
pub const CAPTION_BUTTON_WIDTH: f32 = 46.0;

/// A window-control action drawn in the custom title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptionAction {
    /// Minimize the window.
    Minimize,
    /// Toggle between maximized and restored.
    ToggleMaximize,
    /// Close the window.
    Close,
}

/// The edge of the title bar that holds the caption buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionSide {
    /// Left edge (macOS traffic lights).
    Left,
    /// Right edge (Windows caption buttons).
    Right,
}

/// Ordered caption buttons for a control style, and the side they occupy.
///
/// The array is ordered left to right exactly as it is drawn.
#[must_use]
pub fn caption_layout(style: WindowControlStyle) -> (CaptionSide, [CaptionAction; 3]) {
    match style {
        WindowControlStyle::Windows => (
            CaptionSide::Right,
            [
                CaptionAction::Minimize,
                CaptionAction::ToggleMaximize,
                CaptionAction::Close,
            ],
        ),
        WindowControlStyle::MacOs => (
            CaptionSide::Left,
            [
                CaptionAction::Close,
                CaptionAction::Minimize,
                CaptionAction::ToggleMaximize,
            ],
        ),
    }
}

/// The viewport command a caption button sends.
#[must_use]
pub fn caption_command(action: CaptionAction, maximized: bool) -> egui::ViewportCommand {
    match action {
        CaptionAction::Minimize => egui::ViewportCommand::Minimized(true),
        CaptionAction::ToggleMaximize => egui::ViewportCommand::Maximized(!maximized),
        CaptionAction::Close => egui::ViewportCommand::Close,
    }
}

/// Draw a native-weight Windows caption glyph.
///
/// Glyphs are 10 pt wide with a one-physical-pixel stroke, snapped to half
/// pixels so they stay crisp hairlines at any scale. The general icon set is
/// deliberately not used here: its strokes are too heavy for caption buttons.
pub(crate) fn caption_glyph(
    painter: &egui::Painter,
    center: egui::Pos2,
    action: CaptionAction,
    maximized: bool,
    color: egui::Color32,
) {
    let pixels = painter.pixels_per_point();
    let snap = |value: f32| ((value * pixels - 0.5).round() + 0.5) / pixels;
    let stroke = egui::Stroke::new(1.0 / pixels, color);
    let cx = snap(center.x);
    let cy = snap(center.y);
    let left = cx - 5.0;
    let right = cx + 5.0;
    let top = cy - 5.0;
    let bottom = cy + 5.0;
    match action {
        CaptionAction::Minimize => {
            painter.line_segment([egui::pos2(left, cy), egui::pos2(right, cy)], stroke);
        }
        CaptionAction::ToggleMaximize if maximized => {
            // Restore: a back square offset up and right behind a front one.
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::pos2(left + 2.0, top),
                    egui::pos2(right, bottom - 2.0),
                ),
                0.0,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::pos2(left, top + 2.0),
                    egui::pos2(right - 2.0, bottom),
                ),
                0.0,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        CaptionAction::ToggleMaximize => {
            painter.rect_stroke(
                egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom)),
                0.0,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        CaptionAction::Close => {
            painter.line_segment([egui::pos2(left, top), egui::pos2(right, bottom)], stroke);
            painter.line_segment([egui::pos2(right, top), egui::pos2(left, bottom)], stroke);
        }
    }
}

/// A borderless icon button on the dark title bar.
pub(crate) fn title_icon_button(
    ui: &mut egui::Ui,
    palette: TitlePalette,
    glyph: Icon,
    size: f32,
    label: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    if response.hovered() {
        ui.painter().rect_filled(rect, 7.0, palette.hover);
    }
    let color = if response.hovered() {
        palette.text
    } else {
        palette.text_muted
    };
    icon(ui.painter(), rect.shrink(size * 0.27), glyph, color);
    response
}

/// Font shared by the labelled tool button and the command bar's width probe.
fn tool_button_font() -> egui::FontId {
    egui::FontId::proportional(12.0)
}

/// Exact width of a labelled tool button for `label`, in UI points.
///
/// The command bar measures this before painting to decide whether the full
/// labels fit the panel. Using the same galley-based calculation as the button
/// itself keeps the responsive decision and the painted geometry in sync.
#[must_use]
pub(crate) fn shell_tool_button_width(ui: &egui::Ui, label: &str) -> f32 {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), tool_button_font(), egui::Color32::WHITE);
    galley.size().x + 40.0
}

/// Toolbar button with an icon and label.
///
/// Like [`shell_icon_button`] and [`shell_compact_tool_button`], this reports
/// the real `response.enabled()` to `WidgetInfo` and mutes the glyph and label
/// when disabled. Callers place some labelled buttons inside
/// `add_enabled_ui(has_document)`; without a document they must be disabled to
/// assistive technology and look disabled, not merely be functionally inert.
/// The enabled, active and hover appearance is unchanged.
pub(crate) fn shell_tool_button(
    ui: &mut egui::Ui,
    palette: Palette,
    glyph: Icon,
    label: &str,
    active: bool,
) -> egui::Response {
    let width = shell_tool_button_width(ui, label);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let background = if active {
        palette.accent_soft
    } else if response.hovered() {
        palette.surface
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 8.0, background);
    let color = if !enabled {
        palette.text_muted.gamma_multiply(0.5)
    } else if active {
        palette.accent
    } else {
        palette.text
    };
    icon(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 15.0, rect.center().y),
            egui::Vec2::splat(14.0),
        ),
        glyph,
        color,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 27.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        tool_button_font(),
        color,
    );
    response
}

/// Icon-only 32 pt tool button for the compact command bar.
///
/// The label is no longer painted but stays the accessible name, and callers
/// attach it as a hover tooltip. The same active/hover/disabled semantics and
/// 8 pt corner radius as `shell_tool_button` are kept; the real
/// `response.enabled()` is reported to `WidgetInfo` just as
/// `shell_icon_button` does, so a disabled compact button is disabled to
/// assistive technology too.
pub(crate) fn shell_compact_tool_button(
    ui: &mut egui::Ui,
    palette: Palette,
    glyph: Icon,
    label: &str,
    active: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let background = if active {
        palette.accent_soft
    } else if response.hovered() {
        palette.surface
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 8.0, background);
    let color = if !enabled {
        palette.text_muted.gamma_multiply(0.5)
    } else if active {
        palette.accent
    } else if response.hovered() {
        palette.text
    } else {
        palette.text_muted
    };
    icon(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(16.0)),
        glyph,
        color,
    );
    response
}

/// Thin vertical separator.
pub(crate) fn shell_divider(ui: &mut egui::Ui, palette: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0, 22.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.center().x, rect.top()),
            egui::pos2(rect.center().x, rect.bottom()),
        ],
        egui::Stroke::new(1.0_f32, palette.border),
    );
}

/// The one single-line text box used by every card and panel (BUG-064).
pub(crate) fn text_box(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .margin(egui::Margin::symmetric(10, 4))
        .min_size(egui::vec2(0.0, metrics::CONTROL))
        .vertical_align(egui::Align::Center)
}

/// The multi-line partner of `text_box`.
pub(crate) fn text_area(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::multiline(text).margin(egui::Margin::symmetric(10, 7))
}

/// A label above a full-width text box, named after the label.
pub(crate) fn labelled_field(
    ui: &mut egui::Ui,
    label: &str,
    field: egui::TextEdit<'_>,
) -> egui::Response {
    let name = ui.label(label);
    ui.add(field.desired_width(f32::INFINITY))
        .labelled_by(name.id)
}

/// A [`labelled_field`] whose label explains itself on hover.
pub(crate) fn explained_field(
    ui: &mut egui::Ui,
    label: &str,
    help: &str,
    field: egui::TextEdit<'_>,
) -> egui::Response {
    let name = ui.label(label).on_hover_text(help);
    ui.add(field.desired_width(f32::INFINITY))
        .labelled_by(name.id)
}

/// Apply one [`ButtonState`] to an egui widget visual.
fn paint_button_state(visual: &mut egui::style::WidgetVisuals, colors: ButtonState) {
    visual.bg_fill = colors.fill;
    visual.weak_bg_fill = colors.fill;
    visual.bg_stroke = egui::Stroke::new(1.0_f32, colors.border);
    visual.fg_stroke = egui::Stroke::new(1.0_f32, colors.text);
}

/// The one text button for the shell (BUG-072).
///
/// `kind` chooses the accent-filled [`ButtonKind::Main`] action, the neutral
/// [`ButtonKind::Normal`] button, or the red-outlined [`ButtonKind::Danger`]
/// button used by Clear, Delete and Remove. Fill, text and outline come from
/// [`Palette::button_style`] for the idle, hovered, pressed and disabled states,
/// so a pressed or hovered label keeps the normal text colour. The label is also
/// the accessible name; callers keep their existing click handling.
pub(crate) fn shell_button(
    ui: &mut egui::Ui,
    palette: Palette,
    label: &str,
    kind: ButtonKind,
) -> egui::Response {
    let style = palette.button_style(kind);
    let enabled = ui.is_enabled();
    let response = ui
        .scope(|ui| {
            let (idle, hovered, pressed) = if enabled {
                (style.idle, style.hovered, style.pressed)
            } else {
                // egui keeps choosing the interactive visuals for a disabled
                // `Sense::click` response, and `Ui::disable` only multiplies its
                // opacity by 0.5. Paint every interactive state from the
                // disabled tokens and undo the parent's dimming, so the button
                // is a neutral muted control (not a pale accent fill) and the
                // label keeps its documented contrast.
                ui.set_opacity(1.0);
                (style.disabled, style.disabled, style.disabled)
            };
            let widgets = &mut ui.style_mut().visuals.widgets;
            paint_button_state(&mut widgets.inactive, idle);
            paint_button_state(&mut widgets.hovered, hovered);
            paint_button_state(&mut widgets.active, pressed);
            paint_button_state(&mut widgets.noninteractive, style.disabled);
            ui.add(egui::Button::new(label))
        })
        .inner;
    if enabled && (response.has_focus() || (kind == ButtonKind::Main && response.hovered())) {
        // The Main fill and its border are the same colour, and the dark hover
        // fill only moves 1.08:1 from idle. A 2 pt body-colour ring gives a
        // visible hover and keyboard-focus cue: 17:1 on the light panel, 15:1
        // on the dark panel, and still 3.7:1 / 3.0:1 on the accent fill.
        ui.painter().rect_stroke(
            response.rect.expand(3.0),
            egui::CornerRadius::same(9),
            egui::Stroke::new(2.0_f32, palette.text),
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// Give a button the full accessible name when the painted label is shortened.
///
/// A narrow card paints `Del`, `Edit`, `Reload`, `Guide` or `Protect` so the
/// footer fits, but a screen reader must still hear the full action. The
/// disabled state is copied from the response so a disabled short button stays
/// disabled in AccessKit.
pub(crate) fn accessible_name(response: &egui::Response, accessible: &str) {
    accessible_name_as(response, egui::WidgetType::Button, accessible);
}

/// [`accessible_name`] for a non-button control such as a checkbox.
pub(crate) fn accessible_name_as(
    response: &egui::Response,
    widget_type: egui::WidgetType,
    accessible: &str,
) {
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(widget_type, enabled, accessible));
}

/// Give a dialog window the full AccessKit name when the painted title is
/// shortened for a narrow page.
///
/// egui labels the window's area with the title it was constructed with, so a
/// short painted title (`Alerts`, `Help`, `Protect`, ...) would also be the
/// only name a screen reader hears. Re-reporting the area's response with a
/// `Window` widget info replaces that label while the painted title stays
/// short enough to fit.
pub(crate) fn accessible_window_name(response: &egui::Response, accessible: &str) {
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Window, true, accessible));
}

/// A [`shell_button`] whose painted text may differ from its accessible name.
pub(crate) fn shell_button_named(
    ui: &mut egui::Ui,
    palette: Palette,
    painted: &str,
    accessible: &str,
    kind: ButtonKind,
) -> egui::Response {
    let response = shell_button(ui, palette, painted, kind);
    if painted != accessible {
        accessible_name(&response, accessible);
    }
    response
}

/// The one filled button that finishes a card or answers a question.
///
/// Kept as a [`egui::Button`] builder for the dialog that already adds it; the
/// colours come from the same Main tokens as [`shell_button`].
pub(crate) fn primary_button(palette: Palette, label: &str) -> egui::Button<'_> {
    let style = palette.button_style(ButtonKind::Main);
    egui::Button::new(egui::RichText::new(label).color(style.idle.text))
        .fill(style.idle.fill)
        .stroke(egui::Stroke::new(1.0_f32, style.idle.border))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{ButtonKind, Palette, ThemeMode, apply, contrast_ratio};
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::rc::Rc;

    /// Physical pixels per UI point for the design pictures. The review asks
    /// for 1.0 scale, where a 1 pt checkbox edge is exactly one pixel.
    const SCALE: f32 = 1.0;

    struct Frame {
        width: usize,
        height: usize,
        pixels: Vec<egui::Color32>,
    }

    fn apply_textures(
        textures: &mut HashMap<egui::TextureId, egui::ColorImage>,
        delta: &egui::TexturesDelta,
    ) {
        for (id, change) in &delta.set {
            let egui::ImageData::Color(image) = &change.image;
            match change.pos {
                None => {
                    textures.insert(*id, (**image).clone());
                }
                Some([left, top]) => {
                    let target = textures.get_mut(id).expect("patched texture exists");
                    for y in 0..image.size[1] {
                        for x in 0..image.size[0] {
                            target[(left + x, top + y)] = image[(x, y)];
                        }
                    }
                }
            }
        }
        for id in &delta.free {
            textures.remove(id);
        }
    }

    fn sample(texture: &egui::ColorImage, u: f32, v: f32) -> [f32; 4] {
        let [w, h] = texture.size;
        let x = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x.fract(), y.fract());
        let mut out = [0.0; 4];
        for (px, py, weight) in [
            (x0, y0, (1.0 - fx) * (1.0 - fy)),
            (x1, y0, fx * (1.0 - fy)),
            (x0, y1, (1.0 - fx) * fy),
            (x1, y1, fx * fy),
        ] {
            for (channel, value) in out.iter_mut().zip(texture[(px, py)].to_array()) {
                *channel += f32::from(value) / 255.0 * weight;
            }
        }
        out
    }

    fn fill_triangle(
        frame: &mut Frame,
        clip: egui::Rect,
        v: [egui::epaint::Vertex; 3],
        texture: &egui::ColorImage,
    ) {
        let p: Vec<egui::Pos2> = v.iter().map(|vertex| vertex.pos * SCALE).collect();
        let area = (p[1] - p[0]).x * (p[2] - p[0]).y - (p[1] - p[0]).y * (p[2] - p[0]).x;
        if area.abs() < 1e-6 {
            return;
        }
        let bounds = egui::Rect::from_points(&p).intersect(clip);
        let x_range = bounds.left().floor().max(0.0) as usize
            ..(bounds.right().ceil().max(0.0) as usize).min(frame.width);
        for y in bounds.top().floor().max(0.0) as usize
            ..(bounds.bottom().ceil().max(0.0) as usize).min(frame.height)
        {
            for x in x_range.clone() {
                let at = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                if !clip.contains(at) {
                    continue;
                }
                let edge = |a: egui::Pos2, b: egui::Pos2| {
                    ((b - a).x * (at - a).y - (b - a).y * (at - a).x) / area
                };
                let w = [edge(p[1], p[2]), edge(p[2], p[0]), edge(p[0], p[1])];
                if w.iter().any(|part| *part < 0.0) {
                    continue;
                }
                let mix = |get: &dyn Fn(&egui::epaint::Vertex) -> f32| {
                    (0..3).map(|i| get(&v[i]) * w[i]).sum::<f32>()
                };
                let texel = sample(texture, mix(&|q| q.uv.x), mix(&|q| q.uv.y));
                let color: Vec<f32> = (0..4)
                    .map(|i| mix(&|q| f32::from(q.color.to_array()[i])) / 255.0 * texel[i])
                    .collect();
                let target = &mut frame.pixels[y * frame.width + x];
                let old = target.to_array();
                let blend = |i: usize| {
                    ((color[i] + f32::from(old[i]) / 255.0 * (1.0 - color[3])) * 255.0).round()
                        as u8
                };
                *target = egui::Color32::from_rgb(blend(0), blend(1), blend(2));
            }
        }
    }

    fn write_bmp(path: &std::path::Path, frame: &Frame) {
        let row = (frame.width * 3).next_multiple_of(4);
        let size = 54 + row * frame.height;
        let mut out = Vec::with_capacity(size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(size as u32).to_le_bytes());
        for value in [0, 54, 40, frame.width as u32, frame.height as u32] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&[1, 0, 24, 0]);
        out.extend_from_slice(&[0; 24]);
        for y in (0..frame.height).rev() {
            let start = out.len();
            for x in 0..frame.width {
                let [r, g, b, _] = frame.pixels[y * frame.width + x].to_array();
                out.extend_from_slice(&[b, g, r]);
            }
            out.resize(start + row, 0);
        }
        std::fs::write(path, out).expect("write the picture");
    }

    /// Draw one scene with a software rasterizer. When `pointer` is set, the
    /// pointer moves there; with `press` the last frames also hold the primary
    /// button down, so a button shows its real hovered or pressed state without
    /// any mouse or window.
    fn draw_scene(
        theme: ThemeMode,
        size: egui::Vec2,
        pointer: Option<egui::Pos2>,
        press: bool,
        steps: usize,
        draw: &mut dyn FnMut(&mut egui::Ui, &Cell<Option<egui::Rect>>),
    ) -> (Frame, Option<egui::Rect>) {
        let ctx = egui::Context::default();
        apply(&ctx, theme);
        if std::env::var_os("PDFXI_SHOTS_LEGACY").is_some() {
            // Reproduce the pre-BUG-072 look for the before pictures: pressed
            // labels were accent red and the light checkbox edge was 0x8c.
            let palette = Palette::for_mode(theme);
            let mut style = (*ctx.style()).clone();
            style.visuals.widgets.active.fg_stroke.color = palette.accent;
            style.visuals.widgets.inactive.bg_stroke.color =
                egui::Color32::from_rgb(0x8c, 0x8c, 0x8c);
            ctx.set_style(style);
        }
        let palette = Palette::for_mode(theme);
        let target = Rc::new(Cell::new(None));
        let mut textures = HashMap::new();
        let mut output = None;
        for step in 0..steps {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(step as f64 * 0.1),
                focused: true,
                ..Default::default()
            };
            if let Some(pos) = pointer {
                input.events.push(egui::Event::PointerMoved(pos));
                if press && step + 2 >= steps {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            let run = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(palette.panel))
                    .show(ctx, |ui| draw(ui, &target));
            });
            apply_textures(&mut textures, &run.textures_delta);
            output = Some(run);
        }
        let output = output.expect("at least one frame ran");
        let (width, height) = ((size.x * SCALE) as usize, (size.y * SCALE) as usize);
        let mut frame = Frame {
            width,
            height,
            pixels: vec![egui::Color32::BLACK; width * height],
        };
        for primitive in ctx.tessellate(output.shapes, SCALE) {
            let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
                continue;
            };
            let Some(texture) = textures.get(&mesh.texture_id) else {
                continue;
            };
            let clip = egui::Rect::from_min_max(
                (primitive.clip_rect.min.to_vec2() * SCALE).to_pos2(),
                (primitive.clip_rect.max.to_vec2() * SCALE).to_pos2(),
            );
            for corner in mesh.indices.as_chunks::<3>().0 {
                let vertex = |i: usize| mesh.vertices[corner[i] as usize];
                fill_triangle(&mut frame, clip, [vertex(0), vertex(1), vertex(2)], texture);
            }
        }
        (frame, target.get())
    }

    fn button_row(
        ui: &mut egui::Ui,
        palette: Palette,
        target: &Cell<Option<egui::Rect>>,
        legacy: bool,
    ) {
        ui.heading("Buttons");
        ui.label("Main, Normal, Danger, disabled and pressed");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if legacy {
                let _ = ui.add(egui::Button::new("Save"));
                let _ = ui.add(egui::Button::new("Cancel"));
                let _ = ui.add(egui::Button::new("Delete"));
                target.set(Some(ui.add(egui::Button::new("Pressed")).rect));
            } else {
                let _ = shell_button(ui, palette, "Save", ButtonKind::Main);
                let _ = shell_button(ui, palette, "Cancel", ButtonKind::Normal);
                let _ = shell_button(ui, palette, "Delete", ButtonKind::Danger);
                target.set(Some(
                    shell_button(ui, palette, "Pressed", ButtonKind::Normal).rect,
                ));
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if legacy {
                ui.add_enabled_ui(false, |ui| {
                    let _ = ui.add(egui::Button::new("Disabled Main"));
                    let _ = ui.add(egui::Button::new("Disabled"));
                    let _ = ui.add(egui::Button::new("Disabled Danger"));
                });
            } else {
                ui.add_enabled_ui(false, |ui| {
                    let _ = shell_button(ui, palette, "Disabled Main", ButtonKind::Main);
                    let _ = shell_button(ui, palette, "Disabled", ButtonKind::Normal);
                    let _ = shell_button(ui, palette, "Disabled Danger", ButtonKind::Danger);
                });
            }
        });
    }

    /// Render one button and return its painted frame and rect.
    fn render_button(
        theme: ThemeMode,
        kind: ButtonKind,
        enabled: bool,
        focus: bool,
        hover: bool,
    ) -> (Frame, egui::Rect) {
        let palette = Palette::for_mode(theme);
        let size = egui::vec2(240.0, 100.0);
        let mut draw = |ui: &mut egui::Ui, target: &Cell<Option<egui::Rect>>| {
            // Keep the button away from the panel edge so a ring can be
            // sampled outside it without clamping.
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                let response = ui
                    .add_enabled_ui(enabled, |ui| shell_button(ui, palette, "Action", kind))
                    .inner;
                target.set(Some(response.rect));
                if focus {
                    ui.memory_mut(|memory| memory.request_focus(response.id));
                }
            });
        };
        let (_, discovered) = draw_scene(theme, size, None, false, 1, &mut draw);
        let pointer = if hover {
            discovered.map(|rect| rect.center())
        } else {
            None
        };
        let (frame, target) = draw_scene(theme, size, pointer, false, 6, &mut draw);
        (frame, target.expect("button rect"))
    }

    fn pixel(frame: &Frame, x: f32, y: f32) -> egui::Color32 {
        let x = x.round().clamp(0.0, (frame.width - 1) as f32) as usize;
        let y = y.round().clamp(0.0, (frame.height - 1) as f32) as usize;
        frame.pixels[y * frame.width + x]
    }

    /// The button fill, sampled in the left padding clear of the label and edge.
    fn button_fill(frame: &Frame, rect: egui::Rect) -> egui::Color32 {
        pixel(frame, rect.left() + 3.0, rect.center().y)
    }

    /// The most contrasting pixel inside the button's central text band.
    fn painted_label_color(frame: &Frame, rect: egui::Rect, fill: egui::Color32) -> egui::Color32 {
        let mut best = fill;
        let mut best_ratio = 1.0_f64;
        let left = (rect.left() + 2.0).max(0.0) as usize;
        let right = (rect.right() - 2.0).min((frame.width - 1) as f32) as usize;
        let top = (rect.center().y - 8.0).max(0.0) as usize;
        let bottom = (rect.center().y + 8.0).min((frame.height - 1) as f32) as usize;
        for y in top..=bottom {
            for x in left..=right {
                let color = frame.pixels[y * frame.width + x];
                let ratio = contrast_ratio(color, fill);
                if ratio > best_ratio {
                    best_ratio = ratio;
                    best = color;
                }
            }
        }
        best
    }

    #[test]
    fn disabled_buttons_paint_neutral_tokens_in_a_real_frame() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            for kind in [ButtonKind::Main, ButtonKind::Normal, ButtonKind::Danger] {
                let (frame, rect) = render_button(theme, kind, false, false, false);
                let fill = button_fill(&frame, rect);
                assert_eq!(
                    fill, palette.surface,
                    "{theme:?} {kind:?}: disabled fill is not the neutral surface"
                );
                let label = painted_label_color(&frame, rect, fill);
                let ratio = contrast_ratio(label, fill);
                assert!(
                    ratio >= 3.0,
                    "{theme:?} {kind:?}: disabled label {label:?} on {fill:?} is {ratio}"
                );
            }
            let (enabled, enabled_rect) =
                render_button(theme, ButtonKind::Main, true, false, false);
            let (disabled, disabled_rect) =
                render_button(theme, ButtonKind::Main, false, false, false);
            assert_ne!(
                button_fill(&enabled, enabled_rect),
                button_fill(&disabled, disabled_rect),
                "{theme:?}: disabled Main looks like enabled Main"
            );
        }
    }

    #[test]
    fn main_button_focus_ring_is_visible_in_a_real_frame() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let (plain, rect) = render_button(theme, ButtonKind::Main, true, false, false);
            let (focused, focused_rect) = render_button(theme, ButtonKind::Main, true, true, false);
            assert_eq!(rect, focused_rect, "{theme:?}: button moved");
            // Clear of the button frame and its 1 pt expansion; only an
            // explicit ring reaches this far.
            let x = rect.left() - 4.0;
            let y = rect.center().y;
            let plain_pixel = pixel(&plain, x, y);
            let focus_pixel = pixel(&focused, x, y);
            assert_ne!(
                focus_pixel, plain_pixel,
                "{theme:?}: no focus ring was painted"
            );
            let ratio = contrast_ratio(focus_pixel, palette.panel);
            assert!(ratio >= 1.5, "{theme:?}: focus ring contrast {ratio}");
        }
    }

    #[test]
    fn main_button_hover_ring_is_visible_in_a_real_frame() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let (plain, rect) = render_button(theme, ButtonKind::Main, true, false, false);
            let (hovered, hovered_rect) = render_button(theme, ButtonKind::Main, true, false, true);
            assert_eq!(rect, hovered_rect, "{theme:?}: button moved");
            let x = rect.left() - 4.0;
            let y = rect.center().y;
            let plain_pixel = pixel(&plain, x, y);
            let hover_pixel = pixel(&hovered, x, y);
            assert_ne!(
                hover_pixel, plain_pixel,
                "{theme:?}: no hover ring was painted"
            );
            let ratio = contrast_ratio(hover_pixel, palette.panel);
            assert!(ratio >= 1.5, "{theme:?}: hover ring contrast {ratio}");
        }
    }

    #[test]
    fn danger_text_has_a_contrast_margin_on_both_surfaces() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(mode);
            let danger = palette.button_style(ButtonKind::Danger);
            for (state, colors) in [("idle", danger.idle), ("hovered", danger.hovered)] {
                let ratio = contrast_ratio(colors.text, colors.fill);
                assert!(ratio >= 5.0, "{mode:?} {state}: danger text {ratio}");
            }
        }
        assert_ne!(
            Palette::light().button_style(ButtonKind::Danger).idle.text,
            Palette::dark().button_style(ButtonKind::Danger).idle.text,
            "danger text should be an explicit per-theme token"
        );
    }

    #[test]
    fn a_main_button_can_take_keyboard_focus() {
        use egui_kittest::kittest::Queryable;
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(420.0, 150.0))
            .build_ui(|ui| {
                let palette = Palette::light();
                let _ = shell_button(ui, palette, "Main action", ButtonKind::Main);
            });
        harness.run();
        harness.get_by_label("Main action").focus();
        harness.run();
        assert!(
            harness.get_by_label("Main action").is_focused(),
            "the Main button did not take keyboard focus"
        );
    }

    fn checkbox_list(ui: &mut egui::Ui, _palette: Palette) {
        ui.heading("Checkboxes");
        let mut printing = true;
        let mut copying = false;
        let mut annotations = false;
        let mut disabled = true;
        ui.add(egui::Checkbox::new(&mut printing, "Printing"));
        ui.add(egui::Checkbox::new(&mut copying, "Copying text and images"));
        ui.add(egui::Checkbox::new(&mut annotations, "Annotations"));
        ui.add_enabled(false, egui::Checkbox::new(&mut disabled, "Disabled option"));
        ui.label("An enabled box keeps a visible 1 pt edge in both themes.");
    }

    #[test]
    fn button_style_pictures() {
        let Some(dir) = std::env::var_os("PDFXI_SHOTS")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&dir).expect("picture folder");
        let prefix = std::env::var("PDFXI_SHOTS_PREFIX").unwrap_or_else(|_| "after".to_owned());
        let legacy = std::env::var_os("PDFXI_SHOTS_LEGACY").is_some();
        for (theme, name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
            let palette = Palette::for_mode(theme);
            let size = egui::vec2(540.0, 210.0);
            let mut draw = |ui: &mut egui::Ui, target: &Cell<Option<egui::Rect>>| {
                button_row(ui, palette, target, legacy);
            };
            // Discover the pressed button's rect, then draw the row with the
            // primary button held down there.
            let (_, target) = draw_scene(theme, size, None, false, 1, &mut draw);
            let pointer = target.map(|rect| rect.center());
            let (frame, _) = draw_scene(theme, size, pointer, true, 6, &mut draw);
            write_bmp(&dir.join(format!("{prefix}-{name}-buttons.bmp")), &frame);

            let size = egui::vec2(540.0, 180.0);
            let mut draw = |ui: &mut egui::Ui, _target: &Cell<Option<egui::Rect>>| {
                checkbox_list(ui, palette);
            };
            let (frame, _) = draw_scene(theme, size, None, false, 2, &mut draw);
            write_bmp(&dir.join(format!("{prefix}-{name}-checkboxes.bmp")), &frame);
        }
    }

    #[test]
    fn shell_button_keeps_its_accessible_name() {
        use egui_kittest::kittest::Queryable;
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(420.0, 150.0))
            .build_ui(|ui| {
                let palette = Palette::light();
                let _ = shell_button(ui, palette, "Main action", ButtonKind::Main);
                let _ = shell_button(ui, palette, "Delete", ButtonKind::Danger);
            });
        harness.run();
        harness.get_by_label("Main action");
        harness.get_by_label("Delete");
    }

    /// The scrim is present in both themes and heavier in the dark one, so the
    /// question card keeps the same contrast either way (BUG-071).
    #[test]
    fn the_scrim_is_visible_and_theme_aware() {
        let light = scrim_color(false).to_array();
        let dark = scrim_color(true).to_array();
        assert!(light[3] > 0 && dark[3] > 0, "both themes dim the page");
        assert!(dark[3] > light[3], "dark mode dims deeper");
        assert_eq!(light[0..3], [0, 0, 0], "the scrim is neutral black");
    }
}
