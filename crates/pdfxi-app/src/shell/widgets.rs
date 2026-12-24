//! Shared shell widgets: panel frames, icon buttons, and caption chrome.

use crate::design::typography::TypeRole;
use crate::design::{
    ButtonKind, ButtonState, Icon, Palette, TitlePalette, icon, metrics, motion, radii, space,
};
use crate::settings::WindowControlStyle;

// T-0515: every button painted through `shell_button` during a test frame.
//
// The call-site kind tests read this list and then sample the rendered frame,
// so a screen cannot claim one button kind while painting another. It is
// thread-local because every test renders on its own thread.
#[cfg(test)]
thread_local! {
    pub(crate) static PAINTED_BUTTONS: std::cell::RefCell<Vec<PaintedButton>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// One button painted during a test frame and the state that chose its fill.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct PaintedButton {
    /// The visible label / accessible name argument.
    pub(crate) label: String,
    /// The button kind the call site passed.
    pub(crate) kind: ButtonKind,
    /// The button rectangle in points.
    pub(crate) rect: egui::Rect,
    /// Whether the button owned keyboard focus.
    pub(crate) focused: bool,
    /// Whether the pointer hovered it.
    pub(crate) hovered: bool,
    /// Whether the button was enabled.
    pub(crate) enabled: bool,
}

/// Clear the recorded buttons before drawing a test frame.
#[cfg(test)]
pub(crate) fn reset_painted_buttons() {
    PAINTED_BUTTONS.with(|buttons| buttons.borrow_mut().clear());
}

/// The buttons painted since [`reset_painted_buttons`], in paint order.
#[cfg(test)]
pub(crate) fn painted_buttons() -> Vec<PaintedButton> {
    PAINTED_BUTTONS.with(|buttons| buttons.borrow().clone())
}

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
    // With a document open the smallest window leaves about 343 points; the
    // list inside a card needs them more than the page below it does.
    let bottom = (page.height() - 340.0).clamp(8.0, 76.0);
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
///
/// Warm-tinted from the palette (never generic black), matching the elevation
/// e4 scrim token.
pub(crate) fn scrim_color(dark: bool) -> egui::Color32 {
    Palette::for_mode(if dark {
        crate::design::ThemeMode::Dark
    } else {
        crate::design::ThemeMode::Light
    })
    .scrim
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
pub(crate) fn question_scrim(ctx: &egui::Context, dark: bool, reveal: f32, interactive: bool) {
    let rect = ctx.content_rect();
    let color = scrim_color(dark).gamma_multiply(reveal.clamp(0.0, 1.0));
    egui::Area::new(egui::Id::new("pdfxi-question-scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(rect.min)
        .interactable(interactive)
        // Only the named layer inside is a control (BUG-228).
        .sense(egui::Sense::hover())
        .show(ctx, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(rect.size(), egui::Sense::click_and_drag());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Behind the open question")
            });
            ui.painter().rect_filled(rect, 0.0, color);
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

/// The painted label colour for a labelled command-bar tool.
///
/// T-0515: an active tool used the accent red on the soft accent fill, which is
/// 4.12:1 in the light theme. The fill and the accent icon still mark the
/// active tool; the label uses the body text colour so it clears 4.5:1.
fn tool_label_color(palette: Palette, enabled: bool, active: bool, hovered: bool) -> egui::Color32 {
    if !enabled {
        palette.disabled_text()
    } else if active || hovered {
        palette.text
    } else {
        palette.text_muted
    }
}

// T-0539: the rectangles whose shared ring was painted, so a test at a real
// chrome call site can prove its focused control reaches this paint path.
#[cfg(test)]
thread_local! {
    static FOCUS_RINGS: std::cell::RefCell<Vec<egui::Rect>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Paint the shared keyboard-focus ring around a small control.
///
/// DESIGN.md 6.13: 2 pt in the text colour with a 1 pt offset, painted inside
/// the control's allocated rect so it never clips at a panel edge. Only
/// keyboard or programmatic focus reaches this path (`Response::has_focus`);
/// a mouse click on a button does not focus it.
pub(crate) fn paint_focus_ring(ui: &egui::Ui, response: &egui::Response) {
    if response.has_focus() {
        #[cfg(test)]
        FOCUS_RINGS.with(|rings| rings.borrow_mut().push(response.rect));
        crate::design::components::paint_focus_ring(
            ui.painter(),
            response.rect,
            radii::R2,
            ui.visuals().text_color(),
        );
    }
}

/// A borderless icon button used across the shell.
pub(crate) fn shell_icon_button(
    ui: &mut egui::Ui,
    palette: Palette,
    glyph: Icon,
    size: f32,
    label: &str,
) -> egui::Response {
    // T-0515: every icon button is at least a 24-point target. The clamped
    // size drives both the hit area and the glyph box; no production caller
    // asks for less than 24, so this only guards the factory.
    let size = size.max(MIN_TARGET);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    // Report the real enabled state so a disabled icon button is disabled in
    // the accessibility tree too, and paint it muted (egui suppresses hover
    // for disabled widgets, so this is the only disabled visual cue).
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    // DESIGN.md 9.1/9.2: hover and press are m-fast colour transitions on the
    // same rect, so the target never moves under the pointer.
    let hover = motion::animate(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        motion::Token::Fast,
    );
    let press = motion::animate(
        ui.ctx(),
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        motion::Token::Fast,
    );
    if hover > 0.0 || press > 0.0 {
        let wash = motion::mix(
            motion::mix(egui::Color32::TRANSPARENT, palette.surface_hover, hover),
            palette.accent_soft,
            press,
        );
        ui.painter()
            .rect_filled(rect, radii::corner(radii::R2), wash);
    }
    let color = if !enabled {
        palette.disabled_text()
    } else {
        motion::mix(palette.text_muted, palette.text, hover.max(press))
    };
    icon(ui.painter(), rect.shrink(size * 0.27), glyph, color);
    paint_focus_ring(ui, &response);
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
    // T-0515: a 24-point target; the 12-point circle stays the visible light.
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(MIN_TARGET, MIN_TARGET), egui::Sense::click());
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
    shell_tooltip(response, ui, hover_text)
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
    // T-0515: the title-bar icon buttons share the 24-point minimum target.
    let size = size.max(MIN_TARGET);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    // m-fast hover/press wash on the fixed target (DESIGN.md 9.2).
    let hover = motion::animate(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        motion::Token::Fast,
    );
    let press = motion::animate(
        ui.ctx(),
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        motion::Token::Fast,
    );
    if hover > 0.0 || press > 0.0 {
        let wash = motion::mix(
            motion::mix(egui::Color32::TRANSPARENT, palette.hover, hover),
            palette.accent_soft,
            press,
        );
        ui.painter()
            .rect_filled(rect, radii::corner(radii::R2), wash);
    }
    let color = motion::mix(palette.text_muted, palette.text, hover.max(press));
    icon(ui.painter(), rect.shrink(size * 0.27), glyph, color);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            radii::corner(radii::inner(radii::R2, 1.0)),
            egui::Stroke::new(2.0_f32, palette.text),
            egui::StrokeKind::Inside,
        );
    }
    response
}

/// Text inside the unread badge: the real count up to 99, then `99+`.
#[must_use]
pub(crate) fn badge_text(unread: usize) -> String {
    if unread > 99 {
        "99+".to_owned()
    } else {
        unread.to_string()
    }
}

/// [`title_icon_button`] with a small count dot on its top-right corner.
///
/// The number is painted, not laid out, so it adds no AccessKit node and no
/// width to the row. The accessible name carries the same count the badge
/// paints, so a screen reader hears "Notifications, 3 unread"; the button
/// keeps its fixed label for the healthy state too (BUG-076 review).
pub(crate) fn title_icon_button_badged(
    ui: &mut egui::Ui,
    palette: TitlePalette,
    glyph: Icon,
    size: f32,
    label: &str,
    unread: usize,
) -> egui::Response {
    let response = title_icon_button(ui, palette, glyph, size, label);
    let name = format!("{label}, {} unread", badge_text(unread));
    accessible_name(&response, &name);
    if unread > 0 {
        // The same compact pill as the rail badge: r-full, accent fill,
        // on-accent mono numerals (DESIGN.md 6.4/6.6).
        crate::design::components::paint_badge(
            ui,
            egui::pos2(response.rect.right(), response.rect.top()),
            &badge_text(unread),
            &Palette::for_mode(palette.mode()),
        );
    }
    // BUG-115: the healthy zero state used to return before the tooltip, so the
    // bell was the only title-bar control with no hover explanation. It now
    // always says what the button is, and for 100+ the same `99+` wording the
    // badge paints.
    let explanation = match unread {
        0 => "No unread notifications".to_owned(),
        1 => "1 unread notification".to_owned(),
        2..=99 => format!("{unread} unread notifications"),
        _ => "99+ unread notifications".to_owned(),
    };
    shell_tooltip(response, ui, explanation)
}

/// Centre of the glyph inside a labelled tool button, from its left edge.
const TOOL_GLYPH_CENTER: f32 = 11.0;
/// Left edge of the painted label, from the button's left edge.
const TOOL_TEXT_LEFT: f32 = 21.0;
/// Space kept after the label, so text never touches the right edge.
const TOOL_TEXT_RIGHT: f32 = 3.0;

/// Exact width of a labelled tool button for `label`, in UI points.
///
/// The command bar measures this before painting to decide whether the full
/// labels fit the panel. Using the same galley-based calculation as the button
/// itself keeps the responsive decision and the painted geometry in sync.
#[must_use]
pub(crate) fn shell_tool_button_width(ui: &egui::Ui, label: &str) -> f32 {
    tool_button_width_for(ui, label, TypeRole::Label)
}

/// Exact width of a labelled tool button in `role`, in UI points.
fn tool_button_width_for(ui: &egui::Ui, label: &str, role: TypeRole) -> f32 {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), role.font_id_in(ui), egui::Color32::WHITE);
    galley.size().x + TOOL_TEXT_LEFT + TOOL_TEXT_RIGHT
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
    tool_button_with_height(
        ui,
        palette,
        glyph,
        label,
        active,
        metrics::CONTROL,
        TypeRole::Label,
    )
}

/// One tool row in a panel: the labelled button at the 28 pt row height.
///
/// DESIGN.md 5.2/6.5: rows are 28 pt high with an 8 pt inset, one 16 pt glyph,
/// a 12 pt label and an optional right-aligned shortcut. Same paint and state
/// semantics as [`shell_tool_button`].
pub(crate) fn shell_tool_row(
    ui: &mut egui::Ui,
    palette: Palette,
    glyph: Icon,
    label: &str,
    active: bool,
) -> egui::Response {
    tool_button_with_height(
        ui,
        palette,
        glyph,
        label,
        active,
        crate::design::components::ROW_HEIGHT,
        crate::design::components::ROW_LABEL,
    )
}

/// Shared implementation of the labelled tool button at an explicit height
/// and label role.
fn tool_button_with_height(
    ui: &mut egui::Ui,
    palette: Palette,
    glyph: Icon,
    label: &str,
    active: bool,
    height: f32,
    label_role: TypeRole,
) -> egui::Response {
    let width = tool_button_width_for(ui, label, label_role);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    // m-fast colour transition for hover and press (DESIGN.md 9.2); the rect
    // and its neighbours never move.
    let hover = motion::animate(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        motion::Token::Fast,
    );
    let press = motion::animate(
        ui.ctx(),
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        motion::Token::Fast,
    );
    let background = if active {
        palette.accent_soft
    } else {
        motion::mix(
            motion::mix(egui::Color32::TRANSPARENT, palette.surface_hover, hover),
            palette.accent_soft,
            press,
        )
    };
    ui.painter()
        .rect_filled(rect, radii::corner(radii::R2), background);
    let color = if !enabled {
        palette.disabled_text()
    } else if active {
        palette.accent
    } else {
        palette.text
    };
    icon(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + TOOL_GLYPH_CENTER, rect.center().y),
            egui::Vec2::splat(metrics::GLYPH),
        ),
        glyph,
        color,
    );
    ui.painter().text(
        egui::pos2(rect.left() + TOOL_TEXT_LEFT, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        label_role.font_id_in(ui),
        tool_label_color(palette, enabled, active, hover > 0.5 || press > 0.5),
    );
    if enabled && response.has_focus() {
        // BUG-074 review: the toolbar had no keyboard-focus cue. A 2 pt ring
        // in the body text colour matches `shell_button` and is visible on
        // both themes. It stays inside the allocated rect (DESIGN.md 6.13).
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            radii::corner(radii::inner(radii::R2, 1.0)),
            egui::Stroke::new(2.0_f32, palette.text),
            egui::StrokeKind::Inside,
        );
    }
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
    // m-fast hover/press transition on the fixed 32 pt rect (DESIGN.md 9.2).
    let hover = motion::animate(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        motion::Token::Fast,
    );
    let press = motion::animate(
        ui.ctx(),
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        motion::Token::Fast,
    );
    let background = if active {
        palette.accent_soft
    } else {
        motion::mix(
            motion::mix(egui::Color32::TRANSPARENT, palette.surface_hover, hover),
            palette.accent_soft,
            press,
        )
    };
    ui.painter()
        .rect_filled(rect, radii::corner(radii::R2), background);
    let color = if !enabled {
        palette.disabled_text()
    } else if active {
        palette.accent
    } else {
        motion::mix(palette.text_muted, palette.text, hover.max(press))
    };
    icon(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(metrics::GLYPH)),
        glyph,
        color,
    );
    if enabled && response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            radii::corner(radii::inner(radii::R2, 1.0)),
            egui::Stroke::new(2.0_f32, palette.text),
            egui::StrokeKind::Inside,
        );
    }
    response
}

/// Thin vertical separator.
pub(crate) fn shell_divider(ui: &mut egui::Ui, palette: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(space::S8, space::S24), egui::Sense::hover());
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
        .margin(egui::Margin::symmetric(
            crate::design::components::INPUT_PADDING.x as i8,
            crate::design::components::INPUT_PADDING.y as i8,
        ))
        .min_size(egui::vec2(0.0, crate::design::components::INPUT_HEIGHT))
        .vertical_align(egui::Align::Center)
}

/// The multi-line partner of `text_box`.
pub(crate) fn text_area(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::multiline(text).margin(egui::Margin::symmetric(
        space::CONTROL_PADDING_X as i8,
        space::S8 as i8,
    ))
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
    let name = shell_tooltip(ui.label(label), ui, help);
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

/// Linear blend of two button states for an animated transition.
fn blend_button_state(from: ButtonState, to: ButtonState, t: f32) -> ButtonState {
    ButtonState {
        fill: motion::mix(from.fill, to.fill, t),
        text: motion::mix(from.text, to.text, t),
        border: motion::mix(from.border, to.border, t),
    }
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
    shell_button_impl(ui, palette, label, kind, None, metrics::CONTROL)
}

/// The 28 pt compact form of [`shell_button`] for dense rows (DESIGN.md 6.2).
pub(crate) fn shell_compact_button(
    ui: &mut egui::Ui,
    palette: Palette,
    label: &str,
    kind: ButtonKind,
) -> egui::Response {
    shell_button_impl(ui, palette, label, kind, None, metrics::COMPACT)
}

/// [`shell_button`] with a caller-chosen rectangle, for grid rows.
///
/// The bookmark dock paints five equal two-column actions; giving the shared
/// helper the same size keeps those rows on the shared disabled and ring
/// treatment instead of egui's opacity-only disabled look (BUG-103).
pub(crate) fn shell_button_sized(
    ui: &mut egui::Ui,
    palette: Palette,
    label: &str,
    kind: ButtonKind,
    size: egui::Vec2,
) -> egui::Response {
    shell_button_impl(ui, palette, label, kind, Some(size), metrics::CONTROL)
}

fn shell_button_impl(
    ui: &mut egui::Ui,
    palette: Palette,
    label: &str,
    kind: ButtonKind,
    size: Option<egui::Vec2>,
    height: f32,
) -> egui::Response {
    let style = palette.button_style(kind);
    let enabled = ui.is_enabled();
    let response = ui
        .scope(|ui| {
            // The requested component height is also the minimum interact
            // height, so a compact button really is 28 pt instead of egui's
            // 32 pt default floor (DESIGN.md 6.2).
            ui.spacing_mut().interact_size.y = height;
            // DESIGN.md 9.2: hover/press colour transitions run at m-fast. egui
            // paints a Button before returning its response, so the transition
            // reads the previous frame's state for this widget's auto id; the
            // rect and the layout never change.
            let id = ui.next_auto_id();
            let previous = ui.ctx().read_response(id);
            let hovered = previous.as_ref().is_some_and(|response| response.hovered());
            let held = previous
                .as_ref()
                .is_some_and(|response| response.is_pointer_button_down_on());
            // egui paints the active visual for keyboard focus too (BUG-123
            // review), so the press transition follows focus as well as a held
            // pointer.
            let focused = previous
                .as_ref()
                .is_some_and(|response| response.has_focus());
            let hover_t = motion::animate(ui.ctx(), id.with("hover"), hovered, motion::Token::Fast);
            let press_t = motion::animate(
                ui.ctx(),
                id.with("press"),
                held || focused,
                motion::Token::Fast,
            );
            let (idle, hovered, pressed) = if enabled {
                let hovered = blend_button_state(style.idle, style.hovered, hover_t);
                (
                    hovered,
                    hovered,
                    blend_button_state(hovered, style.pressed, press_t),
                )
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
            let button = egui::Button::new(label).min_size(size.unwrap_or(egui::vec2(0.0, height)));
            match size {
                Some(size) => ui.add_sized(size, button),
                None => ui.add(button),
            }
        })
        .inner;
    if enabled && response.has_focus() {
        // Keyboard/programmatic focus only (DESIGN.md 6.13, focus-visible):
        // a mouse press never paints this ring. The 2 pt ring is painted
        // inside the button's own rect, so the 4-point and 6-point item
        // spacing used by the Protect card and the bookmark grid never
        // receives it on the next control. On the accent-filled Main/Danger
        // focus visual the ring uses the on-accent label token: the text token
        // is only 2.37:1 there, while on-accent clears the 3.7 3:1 floor.
        let ring = match kind {
            ButtonKind::Main | ButtonKind::Danger => palette.on_accent(),
            ButtonKind::Normal => palette.text,
        };
        ui.painter().rect_stroke(
            response.rect.shrink(1.0),
            radii::corner(radii::inner(radii::R2, 1.0)),
            egui::Stroke::new(2.0_f32, ring),
            egui::StrokeKind::Inside,
        );
    }
    #[cfg(test)]
    PAINTED_BUTTONS.with(|buttons| {
        buttons.borrow_mut().push(PaintedButton {
            label: label.to_owned(),
            kind,
            rect: response.rect,
            focused: response.has_focus(),
            hovered: response.hovered(),
            enabled,
        });
    });
    response
}

/// The smallest allowed interactive target, matching WCAG 2.5.8.
pub(crate) const MIN_TARGET: f32 = 24.0;

/// Tooltip text at the DESIGN.md 10 caption size (10.5 pt).
///
/// egui's tooltip frame already uses the `panel` fill and the e2 popup shadow
/// from [`crate::design::apply`], and its default delay is 500 ms. Only the
/// type role is caller-supplied, so the shell's icon-only controls pass their
/// tooltip through this helper.
pub(crate) fn tooltip_text(ui: &egui::Ui, label: &str) -> egui::RichText {
    // One source for the tooltip role: the design component contract.
    crate::design::components::tooltip_text(ui, label)
}

/// Attach a tooltip at the shared caption role, panel fill and e2 shadow.
///
/// Every shell tooltip goes through this instead of `Response::on_hover_text`,
/// so the 10.5 pt caption size from DESIGN.md 10 is not only on the command
/// bar. The frame fill, popup shadow and 500 ms delay come from
/// [`crate::design::apply`].
pub(crate) fn shell_tooltip(
    response: egui::Response,
    ui: &egui::Ui,
    label: impl Into<String>,
) -> egui::Response {
    let label = label.into();
    response.on_hover_text(tooltip_text(ui, &label))
}

/// A compact secondary action that still meets the 24-point target.
///
/// `Ui::small_button` is about 18 points tall. These actions sit in side-panel
/// rows and comment threads where the surrounding row is short, so the target
/// is raised to [`MIN_TARGET`] instead of shrinking to the text.
pub(crate) fn shell_small_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let response = ui.add(egui::Button::new(label).min_size(egui::vec2(0.0, MIN_TARGET)));
    paint_focus_ring(ui, &response);
    response
}

/// A frameless row label that is a real 24-point click target.
///
/// Used for the Files, Recent and Starred rows. A `selectable_label` is only
/// as tall as its text; a document title that is the only way to open a file
/// must not be a sub-24-point target.
pub(crate) fn shell_row_label(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let response = ui.add(
        egui::Button::new(label)
            .frame(false)
            .min_size(egui::vec2(0.0, MIN_TARGET)),
    );
    paint_focus_ring(ui, &response);
    response
}

/// The mark a full-row choice paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChoiceMark {
    /// A radio circle: one of a mutually exclusive set.
    Radio,
    /// A checkbox square: independent on/off.
    Checkbox,
}

/// Widest a choice row may grow, in points.
///
/// The Settings popover is 200-220 pt wide; a row is never wider than this even
/// when its parent Ui reports a whole screen of available width.
pub(crate) const CHOICE_ROW_MAX: f32 = 240.0;

/// A radio or checkbox whose whole label row is the hit target.
///
/// DESIGN.md 6.7/10: the visible glyph is never the only hit area. egui's
/// `RadioButton` already senses its circle and text, but the empty space after
/// the label inside a settings row is not part of it - the observed "Light
/// radio only reacted on its circle" defect. This allocates the full available
/// width (bounded by [`CHOICE_ROW_MAX`]) at a 32 pt row height, senses the
/// whole rect, and reports the selected state and the label to AccessKit.
pub(crate) fn shell_choice_row(
    ui: &mut egui::Ui,
    palette: Palette,
    mark: ChoiceMark,
    selected: bool,
    label: &str,
) -> egui::Response {
    // A bounded row: inside an auto-sized popup `available_width` can be the
    // whole screen, which used to stretch the Settings popover to ~600 pt.
    // A hostile non-finite width degrades to the minimum instead of NaN.
    let available = ui.available_width();
    let width = if available.is_finite() {
        available.clamp(MIN_TARGET, CHOICE_ROW_MAX)
    } else {
        MIN_TARGET
    };
    choice_row_impl(ui, palette, mark, selected, label, width)
}

/// An inline checkbox on the shared choice-row paint path.
///
/// The row is only as wide as its mark, gap, label and inset, so it fits in a
/// horizontal bar (the find bar) while keeping the 16 pt `r-1` box, the accent
/// checked fill, the whole-label hit target and the shared focus ring. The
/// caller owns the boolean, exactly like `Ui::checkbox`.
pub(crate) fn shell_checkbox(
    ui: &mut egui::Ui,
    palette: Palette,
    checked: bool,
    label: &str,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        TypeRole::Body.font_id_in(ui),
        palette.text,
    );
    // Inline form: the 8 pt leading inset and icon gap stay, the trailing
    // inset is dropped so a horizontal bar keeps its width.
    let width = (crate::design::components::ROW_INSET
        + metrics::GLYPH
        + space::ICON_LABEL
        + galley.size().x)
        .clamp(MIN_TARGET, CHOICE_ROW_MAX);
    choice_row_impl(ui, palette, ChoiceMark::Checkbox, checked, label, width)
}

/// Shared paint path of the full-row choice and the inline checkbox.
fn choice_row_impl(
    ui: &mut egui::Ui,
    palette: Palette,
    mark: ChoiceMark,
    selected: bool,
    label: &str,
    width: f32,
) -> egui::Response {
    // The standard control height, or the caller's tighter row (a dense card
    // list sets 24), never below the pointer minimum.
    let height = ui.spacing().interact_size.y.max(MIN_TARGET);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let enabled = response.enabled();
    let widget = match mark {
        ChoiceMark::Radio => egui::WidgetType::RadioButton,
        ChoiceMark::Checkbox => egui::WidgetType::Checkbox,
    };
    response.widget_info(|| egui::WidgetInfo::selected(widget, enabled, selected, label));

    // m-fast hover/press wash, colour only (DESIGN.md 9.2).
    let hover = motion::animate(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        motion::Token::Fast,
    );
    let press = motion::animate(
        ui.ctx(),
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        motion::Token::Fast,
    );
    if hover > 0.0 || press > 0.0 {
        let wash = motion::mix(
            motion::mix(egui::Color32::TRANSPARENT, palette.surface_hover, hover),
            palette.accent_soft,
            press,
        );
        ui.painter()
            .rect_filled(rect, radii::corner(radii::R2), wash);
    }

    let mark_rect = egui::Rect::from_center_size(
        egui::pos2(
            rect.left() + crate::design::components::ROW_INSET + metrics::GLYPH * 0.5,
            rect.center().y,
        ),
        egui::Vec2::splat(metrics::GLYPH),
    );
    let (fg, edge) = if !enabled {
        (palette.disabled_text(), palette.disabled_border())
    } else if selected {
        (palette.on_accent(), palette.accent)
    } else {
        (palette.text, palette.control_border)
    };
    match mark {
        ChoiceMark::Radio => {
            // A 16 pt circle: radius 8, as in DESIGN.md 6.7.
            ui.painter()
                .circle_stroke(mark_rect.center(), 8.0, egui::Stroke::new(1.2_f32, edge));
            if selected {
                // The inner dot is the accent, not the on-accent label: a
                // white dot on the panel would be invisible.
                ui.painter().circle_filled(mark_rect.center(), 3.6, edge);
            }
        }
        ChoiceMark::Checkbox => {
            // The full 16x16 box (DESIGN.md 6.7), not a 14 pt inset.
            ui.painter().rect(
                mark_rect,
                radii::corner(radii::R1),
                if selected { edge } else { palette.field },
                egui::Stroke::new(1.0_f32, edge),
                egui::StrokeKind::Inside,
            );
            if selected {
                icon(ui.painter(), mark_rect, Icon::Check, fg);
            }
        }
    }
    ui.painter().text(
        egui::pos2(mark_rect.right() + space::ICON_LABEL, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        TypeRole::Body.font_id_in(ui),
        if enabled {
            palette.text
        } else {
            palette.disabled_text()
        },
    );
    if enabled && response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            radii::corner(radii::inner(radii::R2, 1.0)),
            egui::Stroke::new(2.0_f32, palette.text),
            egui::StrokeKind::Inside,
        );
    }
    response
}

/// Give a menu the width of its widest row: the label plus both insets.
///
/// Without this a row takes all the space the menu could have, which is most
/// of the window in a popup, or only the width of a combo box (BUG-191,
/// BUG-192). `least` is the width the rows have to fill, such as the inside of
/// a menu that is as wide as its combo box.
pub(crate) fn fit_menu_width<'a>(
    ui: &mut egui::Ui,
    least: f32,
    labels: impl IntoIterator<Item = &'a str>,
) {
    let font = TypeRole::Body.font_id_in(ui);
    let widest = labels
        .into_iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(label.to_owned(), font.clone(), egui::Color32::PLACEHOLDER)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    let row = widest.ceil() + 2.0 * crate::design::components::MENU_ITEM_INSET;
    ui.set_width(row.max(least));
}

/// The body of a popup menu: as wide as its rows, never taller than `tallest`,
/// and scrolling when it does not fit.
pub(crate) fn shell_menu_body<'a>(
    ui: &mut egui::Ui,
    tallest: f32,
    labels: impl IntoIterator<Item = &'a str>,
    add_rows: impl FnOnce(&mut egui::Ui),
) {
    let tallest = tallest.max(80.0);
    // When the menu scrolls, its bar gets room of its own beside the rows.
    let bar = &mut ui.spacing_mut().scroll;
    bar.floating_allocated_width = bar.bar_width + bar.bar_outer_margin + 2.0;
    egui::ScrollArea::vertical()
        .max_height(tallest)
        // Without this the menu shrinks and hides its lower items.
        .min_scrolled_height(tallest)
        .show(ui, |ui| {
            fit_menu_width(ui, 0.0, labels);
            #[cfg(test)]
            let inside = ui.clip_rect();
            #[cfg(test)]
            ui.ctx()
                .data_mut(|data| data.insert_temp(egui::Id::new("pdfxi.menu-inside"), inside));
            ui.spacing_mut().interact_size.y = space::S24;
            ui.spacing_mut().item_spacing.y = space::S2;
            add_rows(ui);
        });
}

/// One menu row on the shared menu language (DESIGN.md 6.9).
///
/// The row is 28 pt high with an 8 pt inset and a 12 pt label, fills the menu
/// width, and gives hover and keyboard focus the same `surface_hover`
/// highlight (never two different ones). `selected` paints the shared
/// selection style for a menu that lists the current choice. A label wider
/// than the row ends in an ellipsis; its accessible name stays whole. A row
/// that gets the keyboard focus scrolls into view. The caller keeps its click
/// handling and closes the menu.
pub(crate) fn shell_menu_item(
    ui: &mut egui::Ui,
    palette: Palette,
    label: &str,
    selected: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, crate::design::components::MENU_ITEM_HEIGHT),
        egui::Sense::click(),
    );
    let enabled = response.enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, selected, label)
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let selection = palette.selection();
    let highlighted = response.hovered() || response.has_focus();
    let fill = if !enabled {
        palette.disabled_fill()
    } else if selected {
        selection.fill
    } else if response.is_pointer_button_down_on() {
        palette.accent_soft
    } else if highlighted {
        palette.surface_hover
    } else {
        egui::Color32::TRANSPARENT
    };
    if fill != egui::Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, radii::corner(radii::R2), fill);
    }
    if selected {
        ui.painter().rect_stroke(
            rect,
            radii::corner(radii::R2),
            egui::Stroke::new(1.0_f32, selection.border),
            egui::StrokeKind::Inside,
        );
    }
    let inset = crate::design::components::MENU_ITEM_INSET;
    let color = if enabled {
        palette.text
    } else {
        palette.disabled_text()
    };
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        TypeRole::Body.font_id_in(ui),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 2.0 * inset);
    let galley = ui.painter().layout_job(job);
    let at = egui::pos2(rect.left() + inset, rect.center().y - galley.size().y * 0.5);
    #[cfg(test)]
    ui.ctx().data_mut(|data| {
        let text = egui::Rect::from_min_size(at, galley.size());
        data.insert_temp(
            egui::Id::new(("pdfxi.menu-row", label)),
            (rect, text, galley.elided),
        );
    });
    ui.painter().galley(at, galley, color);
    if enabled && response.has_focus() {
        crate::design::components::paint_focus_ring(ui.painter(), rect, radii::R2, palette.text);
    }
    response
}

/// The 1.2 s busy pulse phase, in 0..=1 (DESIGN.md 9.2).
///
/// The busy indicator is a soft opacity pulse, not a perpetual spinner, and
/// the period is exactly 1.2 seconds. Pure so the period is testable.
#[must_use]
pub(crate) fn busy_pulse(time: f64) -> f32 {
    let phase = (time / 1.2) * std::f64::consts::TAU;
    (phase.sin() * 0.5 + 0.5) as f32
}

/// Whether the busy indicator animates in this frame.
///
/// DESIGN.md 9.4: with reduced motion on it is a static label, never a pulse.
#[must_use]
pub(crate) fn busy_animates(ctx: &egui::Context) -> bool {
    !motion::reduced(ctx)
}

/// The busy indicator's text.
///
/// Reduced motion names the state plainly ("Working…") and keeps the specific
/// message after it; the animated form shows only the specific message beside
/// the pulsing dot.
#[must_use]
pub(crate) fn busy_text(message: &str, reduced: bool) -> String {
    if reduced {
        format!("Working… {message}")
    } else {
        message.to_owned()
    }
}

/// A state-bound busy indicator: a 1.2 s pulse plus its message, or a static
/// "Working…" label under reduced motion.
///
/// Only drawn while a job is running, so nothing loops when idle. Where a job
/// exposes a determinate fraction, the caller draws its own progress bar; these
/// two call sites (assistant contact and Diagnose send) do not, which is
/// recorded as a limit rather than faked.
pub(crate) fn shell_busy(ui: &mut egui::Ui, message: &str, palette: Palette) -> egui::Response {
    let reduced = !busy_animates(ui.ctx());
    ui.horizontal(|ui| {
        if reduced {
            ui.label(egui::RichText::new(busy_text(message, true)).color(palette.text_muted))
        } else {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
            let time = ui.input(|input| input.time);
            let alpha = busy_pulse(time);
            ui.painter().circle_filled(
                rect.center(),
                3.0 + 1.0 * alpha,
                palette.accent.gamma_multiply(0.45 + 0.55 * alpha),
            );
            ui.ctx().request_repaint();
            ui.label(egui::RichText::new(busy_text(message, false)).color(palette.text_muted))
        }
    })
    .inner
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

/// One chosen file in a card list: its name, its folder and a Remove button.
///
/// The button takes its room first, so a long path is shortened with an
/// ellipsis and never squeezes the button (BUG-232). Pointing at the name shows
/// the whole path. Returns `true` when Remove was pressed.
pub(crate) fn chosen_file_row(ui: &mut egui::Ui, palette: Palette, path: &std::path::Path) -> bool {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let folder = path
        .parent()
        .map(|folder| folder.display().to_string())
        .filter(|folder| !folder.is_empty());
    let mut remove = false;
    let height = if folder.is_some() { 40.0 } else { MIN_TARGET };
    // The card's scroll bar is drawn over the right edge.
    let width = (ui.available_width() - 12.0).max(80.0);
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            // Two files can have the same name in different folders.
            let accessible = match &folder {
                Some(folder) => format!("Remove {name} in {folder}"),
                None => format!("Remove {name}"),
            };
            remove = shell_button_named(ui, palette, "Remove", &accessible, ButtonKind::Danger)
                .clicked();
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let whole = tooltip_text(ui, &path.display().to_string());
                ui.add(egui::Label::new(&name).truncate())
                    .on_hover_text(whole);
                if let Some(folder) = folder {
                    let folder = egui::RichText::new(folder)
                        .font(TypeRole::Caption.font_id_in(ui))
                        .weak();
                    ui.add(egui::Label::new(folder).truncate());
                }
            });
        },
    );
    remove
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
/// It paints through [`shell_button`] with [`ButtonKind::Main`], so the accent
/// tokens, the shared disabled tokens and the 2 pt hover/focus ring are the
/// same as every other main action (BUG-103). The deferred widget keeps the
/// existing `ui.add(primary_button(palette, label))` call shape.
pub(crate) fn primary_button(palette: Palette, label: &str) -> PrimaryButton<'_> {
    PrimaryButton { palette, label }
}

/// The deferred widget behind [`primary_button`].
pub(crate) struct PrimaryButton<'a> {
    palette: Palette,
    label: &'a str,
}

impl egui::Widget for PrimaryButton<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        // The shared implementation, not the `shell_button` factory: this is
        // the same paint path, and the no-dead-controls scanner reads the
        // factory name at a call site (the caller of `primary_button`
        // dispatches the action).
        shell_button_impl(
            ui,
            self.palette,
            self.label,
            ButtonKind::Main,
            None,
            metrics::CONTROL,
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::design::{ButtonKind, Palette, ThemeMode, apply, contrast_ratio};
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::rc::Rc;

    /// Physical pixels per UI point for the design pictures. The review asks
    /// for 1.0 scale, where a 1 pt checkbox edge is exactly one pixel.
    const SCALE: f32 = 1.0;

    /// The controls that painted the shared ring since the last reset.
    pub(crate) fn focus_rings() -> Vec<egui::Rect> {
        FOCUS_RINGS.with(|rings| rings.borrow().clone())
    }

    /// Clear the recorded focus rings before drawing a test frame.
    pub(crate) fn reset_focus_rings() {
        FOCUS_RINGS.with(|rings| rings.borrow_mut().clear());
    }

    pub(crate) struct Frame {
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
        scale: f32,
    ) {
        let p: Vec<egui::Pos2> = v.iter().map(|vertex| vertex.pos * scale).collect();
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

    pub(crate) fn write_bmp(path: &std::path::Path, frame: &Frame) {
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
    pub(crate) fn draw_scene(
        theme: ThemeMode,
        size: egui::Vec2,
        pointer: Option<egui::Pos2>,
        press: bool,
        steps: usize,
        draw: &mut dyn FnMut(&mut egui::Ui, &Cell<Option<egui::Rect>>),
    ) -> (Frame, Option<egui::Rect>) {
        draw_scene_scaled(SCALE, theme, size, pointer, press, steps, draw)
    }

    /// [`draw_scene`] at an explicit physical scale, for the 1.5x and 2x ring
    /// pictures (BUG-103).
    pub(crate) fn draw_scene_scaled(
        scale: f32,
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
        let (width, height) = ((size.x * scale) as usize, (size.y * scale) as usize);
        let mut frame = Frame {
            width,
            height,
            pixels: vec![egui::Color32::BLACK; width * height],
        };
        for primitive in ctx.tessellate(output.shapes, scale) {
            let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
                continue;
            };
            let Some(texture) = textures.get(&mesh.texture_id) else {
                continue;
            };
            let clip = egui::Rect::from_min_max(
                (primitive.clip_rect.min.to_vec2() * scale).to_pos2(),
                (primitive.clip_rect.max.to_vec2() * scale).to_pos2(),
            );
            for corner in mesh.indices.as_chunks::<3>().0 {
                let vertex = |i: usize| mesh.vertices[corner[i] as usize];
                fill_triangle(
                    &mut frame,
                    clip,
                    [vertex(0), vertex(1), vertex(2)],
                    texture,
                    scale,
                );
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

    /// Render one [`primary_button`] and return its painted frame and rect.
    fn render_primary(
        theme: ThemeMode,
        enabled: bool,
        focus: bool,
        hover: bool,
    ) -> (Frame, egui::Rect) {
        render_primary_at(SCALE, theme, enabled, focus, hover, false)
    }

    /// Render one [`primary_button`] held down by the pointer, so egui paints
    /// its active visual.
    fn render_primary_pressed(theme: ThemeMode) -> (Frame, egui::Rect) {
        render_primary_at(SCALE, theme, true, false, false, true)
    }

    fn render_primary_at(
        scale: f32,
        theme: ThemeMode,
        enabled: bool,
        focus: bool,
        hover: bool,
        press: bool,
    ) -> (Frame, egui::Rect) {
        let palette = Palette::for_mode(theme);
        let size = egui::vec2(260.0, 110.0);
        let mut draw = |ui: &mut egui::Ui, target: &Cell<Option<egui::Rect>>| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                let response = ui
                    .add_enabled_ui(enabled, |ui| ui.add(primary_button(palette, "Continue")))
                    .inner;
                target.set(Some(response.rect));
                if focus {
                    ui.memory_mut(|memory| memory.request_focus(response.id));
                }
            });
        };
        let (_, discovered) = draw_scene_scaled(scale, theme, size, None, false, 1, &mut draw);
        let pointer = if hover || press {
            discovered.map(|rect| rect.center())
        } else {
            None
        };
        let (frame, target) = draw_scene_scaled(scale, theme, size, pointer, press, 6, &mut draw);
        (frame, target.expect("button rect"))
    }

    pub(crate) fn pixel(frame: &Frame, x: f32, y: f32) -> egui::Color32 {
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
                    fill,
                    palette.button_style(kind).disabled.fill,
                    "{theme:?} {kind:?}: disabled fill is not the shared disabled token"
                );
                let label = painted_label_color(&frame, rect, fill);
                let ratio = contrast_ratio(label, fill);
                assert!(
                    ratio >= 4.5,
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

    /// Render one disabled Normal button at the bookmark dock's real 10.5 pt
    /// button font and 72x32 two-column geometry.
    fn render_bookmark_button(theme: ThemeMode) -> (Frame, egui::Rect) {
        let palette = Palette::for_mode(theme);
        let size = egui::vec2(240.0, 90.0);
        let mut draw = |ui: &mut egui::Ui, target: &Cell<Option<egui::Rect>>| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.scope(|ui| {
                    let button_font = TypeRole::Caption.font_id_in(ui);
                    ui.style_mut()
                        .text_styles
                        .insert(egui::TextStyle::Button, button_font);
                    ui.spacing_mut().button_padding = egui::vec2(8.0, 7.0);
                    let response = ui
                        .add_enabled_ui(false, |ui| {
                            shell_button_sized(
                                ui,
                                palette,
                                "Rename",
                                ButtonKind::Normal,
                                egui::vec2(72.0, 32.0),
                            )
                        })
                        .inner;
                    target.set(Some(response.rect));
                });
            });
        };
        let (frame, target) = draw_scene(theme, size, None, false, 2, &mut draw);
        (frame, target.expect("bookmark button rect"))
    }

    /// BUG-123: the bookmark dock sets a 10.5 pt button font so five equal
    /// actions fit two columns. A smaller glyph never paints a
    /// full-coverage pixel, so its darkest anti-aliased pixel measures lower
    /// than the token. There was no bookmark-specific painted assertion; this
    /// one holds the same 4.5:1 floor as the other real-frame button tests.
    #[test]
    fn bookmark_sized_disabled_label_clears_the_text_floor() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let (frame, rect) = render_bookmark_button(theme);
            let fill = button_fill(&frame, rect);
            assert_eq!(
                fill,
                palette.button_style(ButtonKind::Normal).disabled.fill,
                "{theme:?}: bookmark disabled fill is not the shared token"
            );
            let label = painted_label_color(&frame, rect, fill);
            let ratio = contrast_ratio(label, fill);
            assert!(
                ratio >= 4.5,
                "{theme:?}: bookmark disabled label {label:?} on {fill:?} is {ratio}"
            );
        }
    }

    /// DESIGN.md 6.13: a focused Main button paints its 2 pt ring inside its
    /// own rect, in the on-accent ring colour, and it clears 3:1 against the
    /// accent fill.
    #[test]
    fn main_button_focus_ring_is_visible_in_a_real_frame() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let (plain, rect) = render_button(theme, ButtonKind::Main, true, false, false);
            let (focused, focused_rect) = render_button(theme, ButtonKind::Main, true, true, false);
            assert_eq!(rect, focused_rect, "{theme:?}: button moved");
            let x = rect.left() + 2.0;
            let y = rect.center().y;
            let plain_pixel = pixel(&plain, x, y);
            let focus_pixel = pixel(&focused, x, y);
            assert_ne!(
                focus_pixel, plain_pixel,
                "{theme:?}: no focus ring was painted inside the button"
            );
            let ratio = contrast_ratio(focus_pixel, plain_pixel);
            assert!(
                ratio >= 3.0,
                "{theme:?}: focus ring contrast on the accent fill {ratio}"
            );
        }
    }

    /// A hovered Main button changes its fill but paints no focus ring: the
    /// ring is focus-visible only (DESIGN.md 6.13).
    #[test]
    fn main_button_hover_changes_the_fill_without_a_focus_ring() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let (plain, rect) = render_button(theme, ButtonKind::Main, true, false, false);
            let (hovered, hovered_rect) = render_button(theme, ButtonKind::Main, true, false, true);
            assert_eq!(rect, hovered_rect, "{theme:?}: button moved");
            let x = rect.left() - 3.0;
            let y = rect.center().y;
            assert_eq!(
                pixel(&hovered, x, y),
                pixel(&plain, x, y),
                "{theme:?}: hover painted a ring outside the button"
            );
            assert_ne!(
                button_fill(&hovered, hovered_rect),
                button_fill(&plain, rect),
                "{theme:?}: hover did not change the fill"
            );
        }
    }

    /// BUG-103: `primary_button` was still a bare `egui::Button` builder, so
    /// the dialogs' main action had no 2 pt focus ring while
    /// `shell_button(Main)` had one. It now delegates to the shared helper and
    /// paints the ring inside its rect on focus.
    #[test]
    fn primary_button_paints_the_shared_main_ring() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let (plain, rect) = render_primary(theme, true, false, false);
            let (focused, focused_rect) = render_primary(theme, true, true, false);
            assert_eq!(rect, focused_rect, "{theme:?}: button moved");
            let x = rect.left() + 2.0;
            let y = rect.center().y;
            let plain_pixel = pixel(&plain, x, y);
            let focus_pixel = pixel(&focused, x, y);
            assert_ne!(
                focus_pixel, plain_pixel,
                "{theme:?}: primary_button painted no inside ring"
            );
            let ratio = contrast_ratio(focus_pixel, plain_pixel);
            assert!(ratio >= 3.0, "{theme:?}: primary ring contrast {ratio}");
        }
    }

    /// BUG-103 review / DESIGN.md 6.13: the focus ring is painted on keyboard
    /// focus only; hover is carried by the fill change.
    #[test]
    fn primary_button_paints_its_ring_only_on_focus() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let (focus, focus_rect) = render_primary(theme, true, true, false);
            let (hover, hover_rect) = render_primary(theme, true, false, true);
            let (idle, idle_rect) = render_primary(theme, true, false, false);
            assert_eq!(focus_rect, hover_rect, "{theme:?}: button moved");
            let y = focus_rect.center().y;
            // A ring pixel differs from the button fill just inside the edge;
            // a plain fill does not.
            let ring = |frame: &Frame, rect: egui::Rect| {
                pixel(frame, rect.left() + 2.0, y) != pixel(frame, rect.left() + 8.0, y)
            };
            assert!(
                ring(&focus, focus_rect),
                "{theme:?}: the focused frame has no ring"
            );
            assert!(
                !ring(&hover, hover_rect),
                "{theme:?}: hover painted a focus ring"
            );
            assert!(
                !ring(&idle, idle_rect),
                "{theme:?}: idle painted a focus ring"
            );
            let focus_fill = button_fill(&focus, focus_rect);
            let hover_fill = button_fill(&hover, hover_rect);
            let idle_fill = button_fill(&idle, idle_rect);
            assert_ne!(
                hover_fill, idle_fill,
                "{theme:?}: the hover fill is the idle fill"
            );
            assert_ne!(
                focus_fill, hover_fill,
                "{theme:?}: focus and hover use the same fill"
            );
        }
    }

    /// BUG-123 review: the focused Main button paints the active visual, and
    /// the light pressed fill used to be translucent, so white composited to
    /// only 4.14:1. The fill is sampled from the painted frame (the composite
    /// over the panel); the label is the design's on-accent text. Idle, hover,
    /// focus and pressed must all clear 4.5:1 in both themes.
    #[test]
    fn main_button_labels_clear_the_floor_in_real_frames() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let style = palette.button_style(ButtonKind::Main);
            let (idle, idle_rect) = render_primary(theme, true, false, false);
            let (hover, hover_rect) = render_primary(theme, true, false, true);
            let (focus, focus_rect) = render_primary(theme, true, true, false);
            let (pressed, pressed_rect) = render_primary_pressed(theme);
            let states = [
                ("idle", &idle, idle_rect, style.idle.fill),
                ("hover", &hover, hover_rect, style.hovered.fill),
                ("focus", &focus, focus_rect, style.pressed.fill),
                ("pressed", &pressed, pressed_rect, style.pressed.fill),
            ];
            for (state, frame, rect, _) in states {
                let fill = button_fill(frame, rect);
                let ratio = contrast_ratio(palette.on_accent(), fill);
                assert!(
                    ratio >= 4.5,
                    "{theme:?} {state}: label on painted {fill:?} is {ratio}"
                );
            }
            assert_eq!(
                button_fill(&focus, focus_rect),
                button_fill(&pressed, pressed_rect),
                "{theme:?}: focus did not paint the active fill"
            );
            for (state, frame, rect, expected) in states {
                assert_eq!(
                    button_fill(frame, rect),
                    expected,
                    "{theme:?} {state}: the painted fill is not the opaque token"
                );
            }
        }
    }

    /// BUG-103: a disabled `primary_button` used the accent fill at 50%
    /// opacity instead of the shared disabled tokens.
    #[test]
    fn primary_button_disabled_uses_the_shared_disabled_tokens() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let (enabled, enabled_rect) = render_primary(theme, true, false, false);
            let (disabled, disabled_rect) = render_primary(theme, false, false, false);
            let enabled_fill = button_fill(&enabled, enabled_rect);
            let disabled_fill = button_fill(&disabled, disabled_rect);
            assert_eq!(
                disabled_fill,
                palette.button_style(ButtonKind::Main).disabled.fill,
                "{theme:?}: disabled primary_button is not the shared disabled fill"
            );
            assert_ne!(
                enabled_fill, disabled_fill,
                "{theme:?}: disabled primary_button looks enabled"
            );
            let label = painted_label_color(&disabled, disabled_rect, disabled_fill);
            let ratio = contrast_ratio(label, disabled_fill);
            assert!(
                ratio >= 4.5,
                "{theme:?}: disabled primary label {label:?} is {ratio}"
            );
        }
    }

    /// Measure how far the painted focus ring reaches below a button.
    ///
    /// The scan starts just outside the button and walks down in quarter
    /// points; the last non-panel pixel is the outermost ring pixel. This is
    /// independent of any next control, so a ring that reaches into the gap
    /// cannot be hidden by the neighbour's own pixels.
    fn painted_ring_reach(frame: &Frame, rect: egui::Rect, panel: egui::Color32) -> f32 {
        let x = rect.center().x;
        let mut reach = 0.0;
        let mut dy = 0.5;
        while dy <= 8.0 {
            if pixel(frame, x, rect.bottom() + dy) != panel {
                reach = dy;
            }
            dy += 0.25;
        }
        reach
    }

    /// DESIGN.md 6.13: the focus ring is painted inside the button's own
    /// allocated rect, so it can never reach into the 4-point (Protect card)
    /// or 6-point (bookmark grid) gap before the next control.
    #[test]
    fn primary_button_focus_ring_stays_inside_its_rect() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let (frame, rect) = render_primary(theme, true, true, false);
            assert_eq!(
                painted_ring_reach(&frame, rect, palette.panel),
                0.0,
                "{theme:?}: the focus ring painted outside the button rect"
            );
            let inside = pixel(&frame, rect.left() + 2.0, rect.center().y);
            let fill = palette.button_style(ButtonKind::Main).pressed.fill;
            assert!(
                contrast_ratio(inside, fill) >= 3.0,
                "{theme:?}: no 3:1 ring just inside the left edge: {inside:?} on {fill:?}"
            );
        }
    }

    /// BUG-103: the bookmark dock's fixed-size actions must use the shared
    /// disabled cue, not egui's opacity-only disabled look.
    #[test]
    fn sized_shell_buttons_use_the_shared_disabled_tokens() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let style = palette.button_style(ButtonKind::Normal);
            let size = egui::vec2(120.0, 32.0);
            let draw = |enabled: bool| {
                let mut draw = move |ui: &mut egui::Ui, target: &Cell<Option<egui::Rect>>| {
                    ui.add_space(8.0);
                    let response = ui
                        .add_enabled_ui(enabled, |ui| {
                            shell_button_sized(ui, palette, "Rename", ButtonKind::Normal, size)
                        })
                        .inner;
                    target.set(Some(response.rect));
                };
                let (frame, rect) =
                    draw_scene(theme, egui::vec2(160.0, 80.0), None, false, 2, &mut draw);
                (frame, rect.expect("button rect"))
            };
            let (enabled_frame, enabled_rect) = draw(true);
            let (disabled_frame, disabled_rect) = draw(false);
            let enabled_fill = button_fill(&enabled_frame, enabled_rect);
            let disabled_fill = button_fill(&disabled_frame, disabled_rect);
            assert_eq!(
                disabled_fill, style.disabled.fill,
                "{theme:?}: a sized disabled control is not the shared disabled fill"
            );
            assert_ne!(
                enabled_fill, disabled_fill,
                "{theme:?}: a sized disabled control looks enabled"
            );
        }
    }

    /// BUG-103: 1.5x and 2x pictures of the shared Main ring.
    #[test]
    fn primary_button_ring_pictures() {
        let Some(dir) = std::env::var_os("PDFXI_SHOTS")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&dir).expect("picture folder");
        let prefix = std::env::var("PDFXI_SHOTS_PREFIX").unwrap_or_else(|_| "after".to_owned());
        for scale in [1.5_f32, 2.0] {
            for (theme, name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
                for (state, focus, hover) in [("focus", true, false), ("hover", false, true)] {
                    let (frame, _) = render_primary_at(scale, theme, true, focus, hover, false);
                    write_bmp(
                        &dir.join(format!("{prefix}-{name}-ring-{state}-{scale:.1}x.bmp")),
                        &frame,
                    );
                }
                // Enabled and disabled side by side at 1x for the state cue.
                for (state, enabled) in [("enabled", true), ("disabled", false)] {
                    let (frame, _) = render_primary_at(SCALE, theme, enabled, false, false, false);
                    write_bmp(
                        &dir.join(format!("{prefix}-{name}-primary-{state}.bmp")),
                        &frame,
                    );
                }
            }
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

    /// T-0515: compact controls must not be smaller than the 24-point target.
    #[test]
    fn compact_actions_meet_the_24_point_target() {
        use egui_kittest::kittest::Queryable;
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(420.0, 180.0))
            .build_ui(|ui| {
                let _ = shell_small_button(ui, "Reveal");
                let _ = shell_row_label(ui, "Quarterly budget");
            });
        harness.run();
        for label in ["Reveal", "Quarterly budget"] {
            let rect = harness
                .get_by_role_and_label(egui::accesskit::Role::Button, label)
                .rect();
            let height = rect.height() / harness.ctx.pixels_per_point();
            assert!(height >= 23.5, "{label} target is {height} points tall");
        }
    }

    /// T-0515: the icon-button factories clamp every requested size to the
    /// 24-point minimum, so a chrome caller cannot shrink the hit target below
    /// WCAG 2.5.8.
    #[test]
    fn icon_buttons_clamp_to_the_24_point_target() {
        use egui_kittest::kittest::Queryable;
        let palette = Palette::for_mode(ThemeMode::Light);
        let title = crate::design::TitlePalette::for_mode(ThemeMode::Light);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(240.0, 100.0))
            .build_ui(move |ui| {
                let _ = shell_icon_button(ui, palette, Icon::Search, 16.0, "Tiny icon");
                let _ = title_icon_button(ui, title, Icon::Plus, 18.0, "Tiny title icon");
            });
        harness.run();
        for label in ["Tiny icon", "Tiny title icon"] {
            let rect = harness
                .get_by_role_and_label(egui::accesskit::Role::Button, label)
                .rect();
            let height = rect.height() / harness.ctx.pixels_per_point();
            let width = rect.width() / harness.ctx.pixels_per_point();
            assert!(
                height >= 23.5 && width >= 23.5,
                "{label} target is {width}x{height} points"
            );
        }
    }

    /// T-0515: an active labelled tool keeps the accent icon but its label is
    /// body text, so it clears 4.5:1 on the soft selection fill.
    #[test]
    fn active_tool_labels_clear_4_5_on_the_selection_fill() {
        for mode in [
            crate::design::ThemeMode::Light,
            crate::design::ThemeMode::Dark,
        ] {
            let palette = Palette::for_mode(mode);
            let color = tool_label_color(palette, true, true, false);
            let ratio = crate::design::contrast_ratio(color, palette.accent_soft);
            assert!(
                ratio >= 4.5,
                "{mode:?}: active tool label on the selection fill is {ratio}"
            );
        }
    }

    /// Bounding box of the non-background pixels in `frame`.
    fn painted_extent(
        frame: &Frame,
        area: egui::Rect,
        background: egui::Color32,
    ) -> (usize, usize) {
        let left = area.left().max(0.0) as usize;
        let right = (area.right().max(0.0) as usize).min(frame.width);
        let top = area.top().max(0.0) as usize;
        let bottom = (area.bottom().max(0.0) as usize).min(frame.height);
        let mut min_x = usize::MAX;
        let mut max_x = 0usize;
        let mut min_y = usize::MAX;
        let mut max_y = 0usize;
        for y in top..bottom {
            for x in left..right {
                if frame.pixels[y * frame.width + x] != background {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(min_x != usize::MAX, "nothing was painted in {area:?}");
        (max_x - min_x + 1, max_y - min_y + 1)
    }

    /// BUG-074: the AI Assistant sparkle used a 0.42 radius while the star used
    /// 0.38, so it looked larger than the rest in the same 16-point box.
    #[test]
    fn sparkle_matches_the_standard_glyph_extent() {
        let sparkle = glyph_extent(Icon::Sparkle);
        let star = glyph_extent(Icon::Star);
        assert!(
            sparkle.0.abs_diff(star.0) <= 1 && sparkle.1.abs_diff(star.1) <= 1,
            "the AI Assistant glyph {sparkle:?} is larger than the star {star:?}"
        );
    }

    /// BUG-074 review: the two rotate glyphs were tiny squiggles beside their
    /// siblings. Their painted box must be close to the file glyph's and large
    /// enough to read at 16 points.
    #[test]
    fn rotation_glyphs_are_as_large_as_their_siblings() {
        let reference = glyph_extent(Icon::File);
        for glyph in [Icon::RotateLeft, Icon::RotateRight] {
            let extent = glyph_extent(glyph);
            assert!(
                extent.0 >= 12 && extent.1 >= 12,
                "{glyph:?} paints only {extent:?}"
            );
            assert!(
                extent.0 + 1 >= reference.0 && extent.1 + 1 >= reference.1,
                "{glyph:?} {extent:?} is smaller than File {reference:?}"
            );
            assert!(
                extent.0 <= metrics::GLYPH as usize && extent.1 <= metrics::GLYPH as usize,
                "{glyph:?} {extent:?} spills out of the {}-point box",
                metrics::GLYPH
            );
        }
    }

    /// BUG-074 review: Undo and Redo were only covered by an id test, not by a
    /// painted extent. Both must be as legible as their siblings.
    #[test]
    fn undo_and_redo_glyphs_are_large_enough() {
        let reference = glyph_extent(Icon::File);
        for glyph in [Icon::Undo, Icon::Redo] {
            let extent = glyph_extent(glyph);
            assert!(
                extent.0 >= 12 && extent.1 >= 12,
                "{glyph:?} paints only {extent:?}"
            );
            assert!(
                extent.0 + 1 >= reference.0 && extent.1 + 1 >= reference.1,
                "{glyph:?} {extent:?} is smaller than File {reference:?}"
            );
        }
    }

    /// BUG-076 review: the badge used to collapse every count above nine to
    /// `9+`. The real count is kept up to 99, then `99+`.
    #[test]
    fn badge_text_keeps_counts_up_to_ninety_nine() {
        assert_eq!(badge_text(0), "0");
        assert_eq!(badge_text(1), "1");
        assert_eq!(badge_text(9), "9");
        assert_eq!(badge_text(10), "10");
        assert_eq!(badge_text(99), "99");
        assert_eq!(badge_text(100), "99+");
        assert_eq!(badge_text(12_345), "99+");
    }

    /// BUG-076 review: the bell's AccessKit name must carry the same count
    /// the badge paints, including the healthy zero state.
    #[test]
    fn unread_badge_names_its_count() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        for unread in [0, 1, 9, 10, 99, 100] {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(120.0, 80.0))
                .build_ui(|ui| {
                    let palette = TitlePalette::for_mode(ThemeMode::Dark);
                    let _ = title_icon_button_badged(
                        ui,
                        palette,
                        Icon::Bell,
                        26.0,
                        "Notifications",
                        unread,
                    );
                });
            harness.run();
            let name = format!("Notifications, {} unread", badge_text(unread));
            harness.get_by_label(&name);
        }
    }

    /// BUG-115: the 0-unread bell must explain itself on hover; the old helper
    /// returned early for zero and skipped the tooltip entirely.
    #[test]
    fn zero_unread_bell_has_a_tooltip() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(120.0, 80.0))
            .build_ui(|ui| {
                let palette = TitlePalette::for_mode(ThemeMode::Dark);
                let _ = title_icon_button_badged(ui, palette, Icon::Bell, 26.0, "Notifications", 0);
            });
        harness.run();
        let bell = harness.get_by_label("Notifications, 0 unread").rect();
        harness.hover_at(bell.center());
        harness.run_steps(4);
        harness.get_by_label("No unread notifications");
    }

    /// BUG-115 review: a count over 99 shows `99+` in the tooltip exactly as
    /// the badge and the accessible name do.
    #[test]
    fn over_99_bell_tooltip_says_99_plus() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(120.0, 80.0))
            .build_ui(|ui| {
                let palette = TitlePalette::for_mode(ThemeMode::Dark);
                let _ =
                    title_icon_button_badged(ui, palette, Icon::Bell, 26.0, "Notifications", 100);
            });
        harness.run();
        let bell = harness.get_by_label("Notifications, 99+ unread").rect();
        harness.hover_at(bell.center());
        harness.run_steps(4);
        harness.get_by_label("99+ unread notifications");
    }

    /// BUG-115: every chrome icon label is painted through the one
    /// `shell_icon_button`, so the shared ring covers the toolbar zoom pair, the
    /// bottom bar and the side-panel actions. This is the call-site label list;
    /// removing `paint_focus_ring` from the factory fails it. The real bottom
    /// bar and Files panel are also exercised: `bottom_bar::tests::
    /// the_real_bottom_bar_icons_paint_the_shared_ring` and `side_panel::tests::
    /// the_real_panel_icon_actions_paint_the_shared_ring` focus their own
    /// controls and read the same recorded rings.
    #[test]
    fn chrome_icon_buttons_paint_the_shared_ring() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            for label in [
                "Zoom out",
                "Zoom in",
                "Full screen",
                "Present",
                "Refresh",
                "Page options",
                "Add page",
                "Toggle page layout",
            ] {
                let render = |focus: bool| {
                    let (frame, rect) = draw_scene(
                        theme,
                        egui::vec2(160.0, 90.0),
                        None,
                        false,
                        6,
                        &mut |ui, target: &Cell<Option<egui::Rect>>| {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                let glyph = if label == "Full screen" || label == "Present" {
                                    Icon::Fullscreen
                                } else if label == "Zoom out" {
                                    Icon::ZoomOut
                                } else if label == "Zoom in" {
                                    Icon::ZoomIn
                                } else if label == "Refresh" {
                                    Icon::Refresh
                                } else if label == "Page options" {
                                    Icon::More
                                } else if label == "Add page" {
                                    Icon::Plus
                                } else {
                                    Icon::Grid
                                };
                                let response = shell_icon_button(ui, palette, glyph, 24.0, label);
                                target.set(Some(response.rect));
                                if focus {
                                    ui.memory_mut(|memory| memory.request_focus(response.id));
                                }
                            });
                        },
                    );
                    (frame, rect.expect("the icon button was drawn"))
                };
                let (plain, rect) = render(false);
                let (focused, focused_rect) = render(true);
                assert_eq!(rect, focused_rect, "{theme:?} {label}: the button moved");
                // The ring is painted inside the button's rect (6.13).
                let x = rect.left() + 2.0;
                let y = rect.center().y;
                assert_ne!(
                    pixel(&focused, x, y),
                    pixel(&plain, x, y),
                    "{theme:?} {label}: no shared focus ring was painted"
                );
            }
        }
    }

    /// Render one tool button and return its painted frame and rect.
    fn render_tool_button(theme: ThemeMode, compact: bool, focus: bool) -> (Frame, egui::Rect) {
        let palette = Palette::for_mode(theme);
        let size = egui::vec2(260.0, 100.0);
        let mut draw = |ui: &mut egui::Ui, target: &Cell<Option<egui::Rect>>| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                let response = if compact {
                    shell_compact_tool_button(ui, palette, Icon::File, "Open", false)
                } else {
                    shell_tool_button(ui, palette, Icon::File, "Open", false)
                };
                target.set(Some(response.rect));
                if focus {
                    ui.memory_mut(|memory| memory.request_focus(response.id));
                }
            });
        };
        let (frame, rect) = draw_scene(theme, size, None, false, 6, &mut draw);
        (frame, rect.expect("the tool button was drawn"))
    }

    /// BUG-074 review: both toolbar layouts had no keyboard-focus cue.
    #[test]
    fn toolbar_buttons_paint_a_focus_ring() {
        for compact in [false, true] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let (plain, rect) = render_tool_button(theme, compact, false);
                let (focused, focused_rect) = render_tool_button(theme, compact, true);
                assert_eq!(rect, focused_rect, "{theme:?}: the button moved");
                // The ring is painted inside the button's rect (6.13).
                let x = rect.left() + 2.0;
                let y = rect.center().y;
                let plain_pixel = pixel(&plain, x, y);
                let focus_pixel = pixel(&focused, x, y);
                assert_ne!(
                    focus_pixel, plain_pixel,
                    "{theme:?} compact={compact}: no focus ring was painted"
                );
                let ratio = contrast_ratio(focus_pixel, plain_pixel);
                assert!(
                    ratio >= 3.0,
                    "{theme:?} compact={compact}: focus ring contrast {ratio}"
                );
            }
        }
    }

    /// D-05 (DESIGN.md 6.2/6.5/6.9): one height per component role - the
    /// standard control 32, the compact button and menu row 28, the inline
    /// choice 32, and the icon-only target square at the requested size.
    #[test]
    fn the_shared_component_heights_match_the_contract() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 260.0))
            .build_ui(|ui| {
                let palette = Palette::light();
                // The shell's apply sets the 32 pt control height.
                ui.spacing_mut().interact_size.y = 32.0;
                let _ = shell_button(ui, palette, "Standard", ButtonKind::Normal);
                let _ = shell_compact_button(ui, palette, "Compact", ButtonKind::Normal);
                let _ = shell_menu_item(ui, palette, "Menu row", false);
                let _ = shell_checkbox(ui, palette, true, "Inline choice");
                let _ = shell_icon_button(ui, palette, Icon::Home, 28.0, "Icon target");
            });
        harness.run();
        let rect = |label: &str| harness.get_by_label(label).rect();
        assert_eq!(rect("Standard").height(), 32.0, "standard button");
        assert_eq!(rect("Compact").height(), 28.0, "compact button");
        assert_eq!(rect("Menu row").height(), 28.0, "menu row");
        assert_eq!(rect("Inline choice").height(), 32.0, "inline choice");
        let icon = rect("Icon target");
        assert_eq!((icon.width(), icon.height()), (28.0, 28.0), "icon target");
    }

    fn glyph_extent(glyph: Icon) -> (usize, usize) {
        let (frame, _) = draw_scene(
            ThemeMode::Light,
            egui::vec2(48.0, 48.0),
            None,
            false,
            3,
            &mut |ui, _| {
                let center = ui.max_rect().center();
                icon(
                    ui.painter(),
                    egui::Rect::from_center_size(center, egui::Vec2::splat(metrics::GLYPH)),
                    glyph,
                    egui::Color32::BLACK,
                );
            },
        );
        painted_extent(
            &frame,
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(48.0, 48.0)),
            Palette::light().panel,
        )
    }

    /// BUG-074: the labelled toolbar glyph used a 14-point box while the
    /// compact form used 16, so the same command changed size when the bar
    /// collapsed. Both now use [`metrics::GLYPH`].
    #[test]
    fn labelled_and_compact_toolbar_icons_share_one_size() {
        let labelled = button_glyph_extent(false);
        let compact = button_glyph_extent(true);
        assert_eq!(
            labelled, compact,
            "the labelled glyph {labelled:?} and compact glyph {compact:?} differ"
        );
    }

    fn button_glyph_extent(compact: bool) -> (usize, usize) {
        let (frame, rect) = draw_scene(
            ThemeMode::Light,
            egui::vec2(80.0, 56.0),
            None,
            false,
            3,
            &mut |ui, target| {
                let palette = Palette::light();
                let response = if compact {
                    shell_compact_tool_button(ui, palette, Icon::Sparkle, "AI Assistant", false)
                } else {
                    shell_tool_button(ui, palette, Icon::Sparkle, "AI Assistant", false)
                };
                target.set(Some(response.rect));
            },
        );
        let rect = rect.expect("the button was drawn");
        // Only the glyph strip: the labelled form also paints a text label.
        let strip = if compact {
            rect
        } else {
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + 21.0, rect.bottom()))
        };
        painted_extent(&frame, strip, Palette::light().panel)
    }

    /// T-0515: panel icon buttons and compact text actions show the shared
    /// keyboard-focus ring; before this they took focus invisibly.
    #[test]
    fn compact_panel_controls_paint_a_focus_ring() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            for which in ["icon", "small"] {
                let render = |focus: bool| {
                    let (frame, rect) = draw_scene(
                        theme,
                        egui::vec2(160.0, 90.0),
                        None,
                        false,
                        6,
                        &mut |ui, target: &Cell<Option<egui::Rect>>| {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                let response = if which == "icon" {
                                    shell_icon_button(ui, palette, Icon::Gear, 24.0, "Settings")
                                } else {
                                    shell_small_button(ui, "Reveal")
                                };
                                target.set(Some(response.rect));
                                if focus {
                                    ui.memory_mut(|memory| memory.request_focus(response.id));
                                }
                            });
                        },
                    );
                    (frame, rect.expect("the control was drawn"))
                };
                let (plain, rect) = render(false);
                let (focused, focused_rect) = render(true);
                assert_eq!(rect, focused_rect, "{theme:?} {which}: the control moved");
                // The shared ring is painted inside the allocated rect (6.13).
                let x = rect.left() + 2.0;
                let y = rect.center().y;
                let plain_pixel = pixel(&plain, x, y);
                let focus_pixel = pixel(&focused, x, y);
                assert_ne!(
                    focus_pixel, plain_pixel,
                    "{theme:?} {which}: no focus ring was painted"
                );
                let ratio = contrast_ratio(focus_pixel, plain_pixel);
                assert!(
                    ratio >= 3.0,
                    "{theme:?} {which}: focus ring contrast {ratio}"
                );
            }
        }
    }

    /// The scrim is present in both themes and heavier in the dark one, so the
    /// question card keeps the same contrast either way (BUG-071). DESIGN.md
    /// 3.1 requires a warm-tinted shadow, so the scrim is warm-black, not
    /// neutral black.
    #[test]
    fn the_scrim_is_visible_and_theme_aware() {
        let light = scrim_color(false).to_array();
        let dark = scrim_color(true).to_array();
        assert!(light[3] > 0 && dark[3] > 0, "both themes dim the page");
        assert!(dark[3] > light[3], "dark mode dims deeper");
        for (name, scrim) in [("light", light), ("dark", dark)] {
            assert!(scrim[0] > 0, "{name}: the scrim is not black");
            assert!(
                scrim[0] >= scrim[1] && scrim[1] >= scrim[2],
                "{name}: the scrim is warm-tinted: {scrim:?}"
            );
        }
        assert_eq!(
            scrim_color(false),
            Palette::light().scrim,
            "the light scrim is the palette token"
        );
        assert_eq!(
            scrim_color(true),
            Palette::dark().scrim,
            "the dark scrim is the palette token"
        );
    }

    /// One frame of the D-04 component state sheet used by the evidence
    /// suite: choice rows, icon/tool buttons, animated buttons and the busy
    /// indicator.
    pub(crate) fn state_sheet(
        ui: &mut egui::Ui,
        palette: Palette,
        target: &Cell<Option<egui::Rect>>,
    ) {
        ui.add_space(8.0);
        ui.label(TypeRole::Body.strong_in(ui, "Interaction states"));
        ui.add_space(4.0);
        ui.label("Choice rows: the whole row is the target");
        let _ = shell_choice_row(ui, palette, ChoiceMark::Radio, true, "Selected radio");
        let _ = shell_choice_row(ui, palette, ChoiceMark::Radio, false, "Idle radio");
        let _ = shell_choice_row(ui, palette, ChoiceMark::Checkbox, true, "Checked box");
        let _ = shell_choice_row(ui, palette, ChoiceMark::Checkbox, false, "Unchecked box");
        ui.add_space(6.0);
        ui.label("Icon and tool buttons: idle, active, labelled, row");
        ui.horizontal(|ui| {
            let _ = shell_icon_button(ui, palette, Icon::Search, 24.0, "Find");
            let _ = shell_compact_tool_button(ui, palette, Icon::Export, "Export", false);
            let _ = shell_compact_tool_button(ui, palette, Icon::Edit, "Edit", true);
            let _ = shell_tool_button(ui, palette, Icon::Undo, "Undo", false);
        });
        let _ = shell_tool_row(ui, palette, Icon::Highlight, "Highlight", false);
        ui.add_space(6.0);
        ui.label("Buttons: hover target, focused, disabled");
        ui.horizontal(|ui| {
            let _ = shell_button(ui, palette, "Idle", ButtonKind::Normal);
            let hovered = shell_button(ui, palette, "Hover me", ButtonKind::Normal);
            target.set(Some(hovered.rect));
            let focused = shell_button(ui, palette, "Focused", ButtonKind::Main);
            ui.memory_mut(|memory| memory.request_focus(focused.id));
            ui.add_enabled_ui(false, |ui| {
                let _ = shell_button(ui, palette, "Disabled", ButtonKind::Normal);
            });
        });
        ui.add_space(6.0);
        ui.label("Busy indicator: state-bound 1.2 s pulse");
        let _ = shell_busy(ui, "Rendering page 3 of 12", palette);
    }

    /// DESIGN.md 9.2: the busy pulse is a 1.2 s opacity loop in 0..=1.
    #[test]
    fn busy_pulse_has_a_one_point_two_second_period() {
        for step in 0..240 {
            let time = f64::from(step) * 0.05;
            let value = busy_pulse(time);
            assert!(
                (0.0..=1.0).contains(&value),
                "the pulse left 0..=1 at {time}: {value}"
            );
            assert!(
                (value - busy_pulse(time + 1.2)).abs() < 1e-5,
                "the pulse period is not 1.2 s at {time}"
            );
            assert!(
                (value + busy_pulse(time + 0.6) - 1.0).abs() < 1e-5,
                "the pulse is not a smooth sine at {time}"
            );
        }
        assert!((busy_pulse(0.0) - 0.5).abs() < 1e-6);
    }

    /// DESIGN.md 9.4: reduced motion turns the busy indicator into a static
    /// "Working…" label instead of the pulse.
    #[test]
    fn reduced_motion_makes_the_busy_indicator_static() {
        assert_eq!(busy_text("Saving…", true), "Working… Saving…");
        assert_eq!(busy_text("Saving…", false), "Saving…");
        let ctx = egui::Context::default();
        assert!(busy_animates(&ctx), "motion is on by default");
        motion::set_reduced(&ctx, true);
        assert!(!busy_animates(&ctx), "reduced motion stops the pulse");
        assert_eq!(
            motion::duration(&ctx, motion::Token::Slow),
            0.0,
            "every token is instant under reduced motion"
        );
    }

    /// DESIGN.md 6.7/10: the radio/checkbox row is one full-width hit target
    /// with the label as its accessible name, not only the 16 pt glyph. The
    /// row is bounded by [`CHOICE_ROW_MAX`] so it cannot stretch a popup.
    #[test]
    fn the_choice_row_is_a_full_width_named_target() {
        use egui_kittest::kittest::Queryable;

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(320.0, 200.0))
            .build_ui(|ui| {
                let palette = Palette::light();
                let _ = shell_choice_row(ui, palette, ChoiceMark::Radio, true, "Light");
                let _ = shell_choice_row(ui, palette, ChoiceMark::Checkbox, false, "Reduce motion");
            });
        harness.run();
        let light = harness.get_by_label("Light").rect();
        let reduce = harness.get_by_label("Reduce motion").rect();
        for rect in [light, reduce] {
            assert_eq!(
                rect.width(),
                CHOICE_ROW_MAX,
                "a row in a wide panel takes the bounded width, not the screen: {rect:?}"
            );
            assert!(
                rect.height() >= MIN_TARGET,
                "a choice row is {} points tall, below the 24-point pointer target",
                rect.height()
            );
        }

        // In a narrow parent the row fills what it is given.
        let mut narrow = egui_kittest::Harness::builder()
            .with_size(egui::vec2(200.0, 120.0))
            .build_ui(|ui| {
                let _ = shell_choice_row(ui, Palette::light(), ChoiceMark::Radio, false, "Dark");
            });
        narrow.run();
        let dark = narrow.get_by_label("Dark").rect();
        assert!(
            dark.width() < CHOICE_ROW_MAX && dark.width() >= 150.0,
            "a row in a narrow popup must follow the popup width: {dark:?}"
        );
    }

    /// D-05 (DESIGN.md 6.7): the inline checkbox is a whole-label target, not
    /// only its 16 pt box.
    #[test]
    fn the_inline_checkbox_is_a_whole_row_target() {
        use egui_kittest::kittest::Queryable;

        let checked = Rc::new(Cell::new(false));
        let flag = Rc::clone(&checked);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(260.0, 80.0))
            .build_ui(move |ui| {
                ui.spacing_mut().interact_size.y = 32.0;
                if shell_checkbox(ui, Palette::light(), flag.get(), "Inline choice").clicked() {
                    flag.set(!flag.get());
                }
            });
        harness.run();
        let rect = harness.get_by_label("Inline choice").rect();
        // The far right edge: only the full-row sense reaches it.
        let at = egui::pos2(rect.right() - 2.0, rect.center().y);
        for pressed in [None, Some(true), Some(false)] {
            match pressed {
                None => harness.event(egui::Event::PointerMoved(at)),
                Some(pressed) => harness.event(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }),
            }
            harness.step();
        }
        harness.run_steps(2);
        assert!(
            checked.get(),
            "the far edge of the label row must toggle the checkbox"
        );
    }

    /// D-05 (DESIGN.md 6.7): the inline checkbox paints its 16 pt box at the
    /// `r-1` token, not the button `r-2`.
    #[test]
    fn the_inline_checkbox_paints_the_r1_box() {
        let ctx = egui::Context::default();
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = shell_checkbox(ui, Palette::light(), false, "Inline choice");
            });
        });
        let mut boxes = Vec::new();
        for clipped in output.shapes {
            if let egui::Shape::Rect(shape) = clipped.shape
                && (shape.rect.width() - metrics::GLYPH).abs() < 0.01
                && (shape.rect.height() - metrics::GLYPH).abs() < 0.01
            {
                boxes.push(shape.corner_radius.nw);
            }
        }
        assert_eq!(boxes, vec![radii::R1], "the checkbox box radius");
    }

    /// T-0515/DESIGN.md 6.1: even the smallest icon button keeps a 24-point
    /// pointer target when a caller asks for a smaller glyph box.
    #[test]
    fn small_icon_buttons_never_shrink_below_the_24_point_target() {
        use egui_kittest::kittest::Queryable;

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(320.0, 120.0))
            .build_ui(|ui| {
                let _ = shell_icon_button(ui, Palette::light(), Icon::Home, 8.0, "Home");
            });
        harness.run();
        let rect = harness.get_by_label("Home").rect();
        assert!(
            rect.width() >= MIN_TARGET && rect.height() >= MIN_TARGET,
            "the icon target shrank to {rect:?}"
        );
    }

    /// Every painted `shell_button` meets the 24-point pointer minimum.
    #[test]
    fn every_painted_shell_button_meets_the_hit_target() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let mut draw = |ui: &mut egui::Ui, _target: &Cell<Option<egui::Rect>>| {
                let _ = shell_button(ui, palette, "Save", ButtonKind::Main);
            };
            reset_painted_buttons();
            let _ = draw_scene(theme, egui::vec2(240.0, 80.0), None, false, 1, &mut draw);
            let painted = painted_buttons();
            assert!(!painted.is_empty(), "{theme:?}: no button was painted");
            for button in painted {
                assert!(
                    button.rect.width() >= MIN_TARGET && button.rect.height() >= MIN_TARGET,
                    "{theme:?}: {:?} is only {:?}",
                    button.label,
                    button.rect
                );
            }
        }
    }

    /// D-04 observed defect: a Save button centre click was ignored. The whole
    /// allocated rect of the shared button must answer a real pointer click,
    /// not only its label or glyph.
    #[test]
    fn a_shell_button_answers_clicks_across_its_whole_rect() {
        use egui_kittest::kittest::Queryable;

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for place in [0.5_f32, 0.05, 0.95] {
                let clicks = Rc::new(Cell::new(0_usize));
                let counter = Rc::clone(&clicks);
                let palette = Palette::for_mode(theme);
                let mut harness = egui_kittest::Harness::builder()
                    .with_size(egui::vec2(320.0, 120.0))
                    .build_ui(move |ui| {
                        ui.add_space(8.0);
                        if shell_button(ui, palette, "Save", ButtonKind::Main).clicked() {
                            counter.set(counter.get() + 1);
                        }
                    });
                harness.run();
                let rect = harness.get_by_label("Save").rect();
                let at = egui::pos2(rect.left() + rect.width() * place, rect.center().y);
                harness.event(egui::Event::PointerMoved(at));
                harness.step();
                for pressed in [true, false] {
                    harness.event(egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                    harness.step();
                }
                harness.run_steps(2);
                assert_eq!(
                    clicks.get(),
                    1,
                    "{theme:?} at {place}: the click at {at:?} inside {rect:?} was ignored"
                );
            }
        }
    }

    /// D-04 review: a settled pressed frame paints the pressed tokens, not
    /// the idle or hover ones (the earlier capture ended on the first
    /// pointer-down frame and showed idle).
    #[test]
    fn a_settled_pressed_frame_paints_the_pressed_tokens() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let style = palette.button_style(ButtonKind::Normal);
            let target = Rc::new(Cell::new(None));
            let draw_target = Rc::clone(&target);
            let mut draw = move |ui: &mut egui::Ui, out: &Cell<Option<egui::Rect>>| {
                let response = shell_button(ui, palette, "Pressed", ButtonKind::Normal);
                draw_target.set(Some(response.rect));
                out.set(Some(response.rect));
            };
            let size = egui::vec2(200.0, 80.0);
            let _ = draw_scene(theme, size, None, false, 1, &mut draw);
            let pointer = target.get().map(|rect| rect.center());
            // Seven frames: two follow the first pointer-down frame.
            let (frame, rect) = draw_scene(theme, size, pointer, true, 7, &mut draw);
            let rect = rect.expect("button rect");
            let fill = button_fill(&frame, rect);
            assert_eq!(
                fill, style.pressed.fill,
                "{theme:?}: a settled pressed frame must paint the pressed fill"
            );
            assert_ne!(fill, style.idle.fill, "{theme:?}: pressed is idle");
            assert_ne!(fill, style.hovered.fill, "{theme:?}: pressed is hover");
        }
    }
}
