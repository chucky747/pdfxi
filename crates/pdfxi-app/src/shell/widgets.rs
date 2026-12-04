//! Shared shell widgets: panel frames, icon buttons, and caption chrome.

use crate::design::{Icon, Palette, TitlePalette, icon, metrics};
use crate::settings::WindowControlStyle;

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

/// The one filled button that finishes a card or answers a question.
pub(crate) fn primary_button(palette: Palette, label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).color(palette.on_accent()))
        .fill(palette.accent)
        .stroke(egui::Stroke::NONE)
}
