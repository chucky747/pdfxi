//! Native viewer shell built on `egui`/`eframe`.
//!
//! This module is only compiled when the `ui` feature is enabled. It layers a
//! desktop window on top of the UI-agnostic [`AppState`] model: a toolbar, a
//! document tab strip, a command bar, and the document canvas. All
//! document mutations go through [`AppState`] methods, so the state logic stays
//! independent of the window and can be unit tested without one.
//!
//! The canvas draws page rectangles laid out by [`crate::canvas::CanvasLayout`],
//! reports the page under the cursor, and shows copied text from a
//! [`crate::selection::SelectionModel`] in the status line. An in-document find
//! bar drives [`crate::find::FindState`]: matches are highlighted on the page
//! rectangles, the view scrolls to the current match, and Ctrl+C copies the
//! current selection through egui's clipboard API.
//!
//! # Raster integration
//!
//! With the `pdfium` feature enabled, an explicitly opened PDF is bound to
//! a document chosen through the native picker or a dropped file; no fixture is
//! `PdfiumRenderer`. Visible pages are
//! rasterized into [the
//! bounded raster cache](crate::raster::RasterCache), and the active raster is
//! uploaded into an `egui` texture that is painted inside the page rectangle.
//! Without `pdfium`, no native library is loaded and the canvas keeps drawing
//! the outlined page rectangles. All layout, selection, and cache logic lives
//! in window-free modules so it can be tested without this GUI layer.
//!
//! # Thumbnail navigation pane
//!
//! A left side panel lists one thumbnail tile per page, driven by the
//! window-free [`crate::ThumbnailPaneState`]. With `pdfium` the visible tiles are
//! generated through `pdfxi-render`'s LRU [`pdfxi_render::thumbnail::ThumbnailCache`]
//! and uploaded into reusable `egui` textures; otherwise they are drawn as
//! placeholders. Clicking a tile marks that page active and scrolls the canvas
//! to it, while canvas scrolling updates the active tile so the two views stay
//! in sync. Only visible rows (plus a documented prefetch margin) are requested.
//!
//! # Tabbed document interface
//!
//! The top tab strip shows one labelled tile per open document. Selectable
//! labels highlight the active tab and activate on click; each tile also has a
//! close button. `Ctrl+Tab` / `Ctrl+Shift+Tab` walk the strip with wraparound and
//! `Ctrl+W` closes the active tab. Opening the same path twice focuses the
//! existing tab. Closing a dirty document is routed through a
//! `UiClosePolicy` hook so unsaved work is not silently discarded. Each tab
//! keeps its own page, zoom, layout, rotation, and scroll offset, which the
//! shell saves on switch-away and restores on switch-back. An empty Home state
//! is shown while no document is open. All of these paths are exposed as
//! window-free `PdfxiApp` methods so they are unit tested without a GUI.
//!
//! # View rotation and page display
//!
//! The toolbar exposes clockwise/counterclockwise rotation, a rotation reset,
//! and fit page / fit width / actual size controls, each with a keyboard path
//! via [`crate::map_shortcut`]. The status line reports rotation and zoom
//! together. Rotation is per-tab and independent of a PDF page's `/Rotate`; the
//! layout composes them (rotation first, then zoom) so fit modes, hit testing,
//! overlay placement, and scroll clamping all follow what is displayed. Every
//! command goes through [`AppState`] and returns immediately - no UI action
//! performs blocking I/O.
//!

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::OpenError;
use crate::app_log::{AppLog, Area, FailureEvent, Level};
use crate::design::{
    self, Palette, ThemeMode, TitlePalette, elevation, metrics, radii, space, viewport,
};
use crate::presentation::{
    AdvanceState, FitMode, PresentationCommand, PresentationKey, PresentationModel,
    PresentationOutcome, map_presentation_key,
};
use crate::settings::{self, LaunchOptions, LaunchPanel, ThemePreference, WindowControlStyle};
use egui::Key;

/// Most identical fixed failures written to the app log in one minute.
///
/// A slot that toggles between frames, or a retry loop, must not rotate the log
/// file by itself. After the limit one fixed "repeated" warning is written and
/// the rest are suppressed until the window passes.
pub(crate) const MAX_IDENTICAL_FAILURES_PER_MINUTE: usize = 5;

/// Length of the identical-failure rate-limit window.
const FAILURE_RATE_WINDOW: Duration = Duration::from_secs(60);

#[cfg(feature = "pdfium")]
use crate::OwnedSpan;
#[cfg(any(test, feature = "pdfium"))]
use crate::Rotation;
use crate::{
    AppState, CanvasHit, CanvasLayout, CanvasPoint, CanvasRect, CanvasSize, CloseDecision,
    DEFAULT_SPLIT_RATIO, DEFAULT_ZOOM, DocumentTab, FindMatch, FindOptions, FindState, OpenOutcome,
    OwnedTextPage, PageSize, SelectionModel, ShortcutKey, ShortcutModifiers, SplitDirection,
    SplitLayout, TabId, ThumbnailPaneState, Toolset, ViewCommand, ViewMode, Zoom, app_name,
    map_shortcut,
};

#[cfg(feature = "pdfium")]
use crate::raster::RasterCache;
use pdfxi_document::DocumentSession;
#[cfg(feature = "pdfium")]
use pdfxi_render::{CancellationToken, PageIndex, PdfiumRenderer, Renderer};
#[cfg(feature = "pdfium")]
use pdfxi_text::TextExtractor;

#[path = "shell/mod.rs"]
mod shell;

// BUG-082: the one list of open questions and their key owner. Declared here so
// `ui.rs` can call it without shell/mod.rs (shared by other lanes) changing.
#[path = "shell/keyboard.rs"]
mod keyboard;

#[path = "library.rs"]
pub mod library;

pub use shell::capabilities::{Capabilities, Capability, RailItem, ToolRow};
pub use shell::commands::{AppCommand, SplitChoice};
pub use shell::comments::AnnotationEntry;
pub use shell::help::HelpTopic;
use shell::preferences::{self as shell_preferences, ShellPreferences};
pub use shell::session::{
    CloseChoice, ClosePlan, SecretText, plan_close, save_conflict_offers_save_as,
};
pub use shell::user_error::{ErrorKind, UserError};
use shell::widgets::shell_panel_frame;
pub use shell::widgets::{
    CAPTION_BUTTON_WIDTH, CaptionAction, CaptionSide, caption_command, caption_layout,
};

/// An `egui` texture plus the raster key it currently holds.
///
/// Reusing one texture handle and calling [`egui::TextureHandle::set`] on zoom
/// or rotation avoids allocating a new GPU texture every frame.
#[cfg(feature = "pdfium")]
struct LiveTexture {
    handle: egui::TextureHandle,
    scale_bits: u32,
    rotation: u16,
    /// Renderer generation the pixels came from.
    generation: u64,
}

/// Amount by which each zoom-in / zoom-out step changes a custom zoom scale.
const ZOOM_STEP: f32 = 0.25;

/// Pages whose text is extracted synchronously when a document opens.
///
/// Larger documents are filled a couple of pages per frame so opening never
/// blocks the window on text extraction. Find works over the pages extracted
/// so far.
#[cfg(feature = "pdfium")]
const EAGER_TEXT_PAGES: usize = 8;

/// Height of one row in the thumbnail side panel, in UI points.
#[allow(dead_code)]
const THUMB_ROW_HEIGHT: f32 = 140.0;

/// Maximum side (width and height) of a generated thumbnail, in pixels.
#[cfg(feature = "pdfium")]
#[allow(dead_code)]
const THUMB_MAX_SIDE: u32 = 120;

/// Width of a thumbnail tile in the side panel, in UI points.
#[allow(dead_code)]
const THUMB_TILE_WIDTH: f32 = 96.0;

/// Height of a thumbnail tile in the side panel, in UI points.
#[allow(dead_code)]
const THUMB_TILE_HEIGHT: f32 = 124.0;

/// Maximum number of thumbnails generated in a single frame.
///
/// Bounding per-frame work keeps scrolling responsive even for long documents.
#[cfg(feature = "pdfium")]
#[allow(dead_code)]
const THUMBS_PER_FRAME: usize = 4;

/// Maximum page rasters rendered synchronously in one frame.
///
/// A low-zoom spread can intersect many pages; rendering them all in one frame
/// would freeze the window. The rest render on later frames.
#[cfg(feature = "pdfium")]
const RASTERS_PER_FRAME: usize = 2;

/// How the shell handles a close request for a tab with unsaved changes.
///
/// This is the UI-side implementation of the workspace's unsaved-close policy
/// hook. It is a small `Copy` value so every close path (button, `Ctrl+W`, and
/// close-others) can consult it without borrowing the whole application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiClosePolicy {
    /// Discard unsaved changes and close immediately.
    DiscardDirty,
    /// Refuse to close a dirty tab and show a status prompt instead.
    ///
    /// This is the default: it prevents accidental data loss. A production
    /// viewer would raise a save/discard/cancel dialog here; the headless shell
    /// reports the refusal through [`PdfxiApp::status`] so the behavior is
    /// deterministic and testable without a window.
    #[default]
    RequireClean,
}

impl UiClosePolicy {
    /// Translate this policy into a model-level [`CloseDecision`] for `tab`.
    fn decide(self, tab: &DocumentTab) -> CloseDecision {
        match self {
            Self::DiscardDirty => CloseDecision::Close,
            Self::RequireClean if tab.is_dirty() => CloseDecision::Keep,
            Self::RequireClean => CloseDecision::Close,
        }
    }
}

/// Format a one-line status string describing the active document.
///
/// The result contains the active tab's display name, zoom, rotation in
/// degrees, and view-mode label. When no document is open it returns a fixed
/// message. The function is pure and needs no GUI context.
pub fn active_tab_status(state: &AppState) -> String {
    match state.active_tab() {
        Some(tab) => format!(
            "{} | zoom {} | rotation {} deg | view {}",
            tab.display_name(),
            tab.zoom(),
            tab.rotation().degrees(),
            tab.view_mode(),
        ),
        None => "No document open".to_string(),
    }
}

/// Format the placeholder text displayed in the canvas area.
///
/// With an active document this reports the one-based current page and the
/// document's real page count. Without one it prompts the user to open a
/// document. The function is pure and needs no GUI context.
pub fn canvas_placeholder(state: &AppState) -> String {
    match state.active_tab() {
        Some(tab) => format!("Page {} of {}", tab.current_page() + 1, tab.page_count()),
        None => "Open a document to begin".to_string(),
    }
}

/// Lay out the active tab's real pages for a viewport, or `None` with no tab.
///
/// `sizes` are the document's page sizes in points. When a size is missing
/// (a page whose geometry has not been measured yet) a US-Letter rectangle is
/// required for every page; the shell never invents page sizes or text.
pub fn layout_for_state(
    state: &AppState,
    viewport: CanvasSize,
    sizes: &[PageSize],
) -> Option<CanvasLayout> {
    let tab = state.active_tab()?;
    let page_count = tab.page_count();
    // Every page must have a real measured size; when one is missing the
    // caller surfaces an error instead of inventing a Letter page.
    if sizes.len() < page_count {
        return None;
    }
    Some(CanvasLayout::standard_rotated(
        tab.view_mode(),
        tab.zoom(),
        viewport,
        &sizes[..page_count],
        tab.rotation(),
    ))
}

/// Convert a screen-space pointer position into unscrolled canvas coordinates.
///
/// `origin` is the canvas widget's top-left in screen space and `(scroll_x,
/// scroll_y)` is the current scroll offset. This is a pure helper used by the
/// pointer handlers and asserted in unit tests.
pub fn screen_to_canvas(
    pos: egui::Pos2,
    origin: egui::Pos2,
    scroll_x: f32,
    scroll_y: f32,
) -> CanvasPoint {
    CanvasPoint::new(pos.x - origin.x + scroll_x, pos.y - origin.y + scroll_y)
}

/// Apply one frame of wheel input to the canvas scroll offset.
///
/// egui reports a positive `smooth_scroll_delta` when the wheel is pushed away
/// from the user. Subtracting it moves the document toward later content, so
/// wheel-down advances to the next page instead of the previous one.
#[must_use]
pub fn canvas_scroll_from_wheel(scroll: CanvasPoint, delta: egui::Vec2) -> CanvasPoint {
    CanvasPoint::new(scroll.x - delta.x, scroll.y - delta.y)
}

/// Horizontal padding that centres canvas content narrower than the viewport.
#[must_use]
pub fn canvas_pad_x(layout: &CanvasLayout, viewport: CanvasSize) -> f32 {
    let content_right = layout
        .pages()
        .iter()
        .map(|page| page.rect.x + page.rect.width)
        .fold(0.0_f32, f32::max);
    ((viewport.width - content_right) * 0.5).max(0.0)
}

/// Scroll offsets that keep the canvas point under `pointer` fixed when the
/// layout scale changes by `scale_factor`.
///
/// `pointer` is relative to the canvas origin, and `old_pad`/`new_pad` are the
/// centring paddings before and after the zoom. Keeping the point under the
/// cursor is what makes Ctrl+wheel feel like zooming into the page rather than
/// jumping to its top-left corner.
#[must_use]
pub fn zoom_anchored_scroll(
    scroll: CanvasPoint,
    pointer: egui::Vec2,
    old_pad: f32,
    new_pad: f32,
    scale_factor: f32,
) -> CanvasPoint {
    let canvas_x = scroll.x + pointer.x - old_pad;
    let canvas_y = scroll.y + pointer.y;
    CanvasPoint::new(
        scale_factor * canvas_x - pointer.x + new_pad,
        scale_factor * canvas_y - pointer.y,
    )
}

/// Translate an `egui` key into the toolkit-independent [`ShortcutKey`].
///
/// Returning `None` for keys outside the view-command map lets other widgets
/// (notably the find text field) keep their normal key handling.
fn native_shortcut_key(key: Key) -> Option<ShortcutKey> {
    match key {
        Key::R => Some(ShortcutKey::R),
        Key::Num0 => Some(ShortcutKey::Zero),
        Key::Num1 => Some(ShortcutKey::One),
        Key::Num2 => Some(ShortcutKey::Two),
        Key::Equals => Some(ShortcutKey::Equals),
        Key::Minus => Some(ShortcutKey::Minus),
        _ => None,
    }
}

/// Compose the one-line canvas info shown in the status area.
///
/// Reports the page under the cursor and, when a selection exists, appends the
/// copy text. Pure and window-free.
pub fn canvas_info_line(hit: CanvasHit, selection_text: &str) -> String {
    let page_part = match hit {
        CanvasHit::Page(index) => format!("Page {}", index + 1),
        CanvasHit::Gap => "Between pages".to_string(),
        CanvasHit::Outside => "Outside pages".to_string(),
    };
    if selection_text.is_empty() {
        page_part
    } else {
        format!("{page_part} | Selected: {selection_text}")
    }
}

/// Map a find match's character range to a highlight rectangle in page-local
/// points (origin at the page's top-left, `y` increasing downward).
///
/// Character offsets are resolved against the spans of the matched page using
/// the same letter boxes as the text selection. Returns `None` when the
/// page has no spans or the range is empty. The rectangle covers every touched
/// span so multi-line matches are fully highlighted.
pub fn match_rect(hit: &FindMatch, pages: &[OwnedTextPage]) -> Option<CanvasRect> {
    let page = pages.iter().find(|page| page.page_number() == hit.page())?;
    let spans = page.spans();
    if spans.is_empty() || hit.start() >= hit.end() {
        return None;
    }

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let views = crate::SelectableTextPage::spans(page);
    for area in crate::selection::areas_of_range(&views, hit.start(), hit.end()) {
        min_x = min_x.min(area.x);
        max_x = max_x.max(area.x + area.width);
        min_y = min_y.min(area.y);
        max_y = max_y.max(area.y + area.height);
    }

    if min_x.is_finite()
        && max_x.is_finite()
        && min_y.is_finite()
        && max_y.is_finite()
        && max_x > min_x
        && max_y > min_y
    {
        return Some(CanvasRect::new(min_x, min_y, max_x - min_x, max_y - min_y));
    }

    // Zero-width spans cannot form a visible box; fall back to the first span's
    // box so the match is still indicated rather than silently dropped.
    let first = spans.first()?;
    Some(CanvasRect::new(
        first.x,
        first.y,
        first.width.max(1.0),
        first.height.max(1.0),
    ))
}

/// Compute the vertical scroll offset that brings `page` into view.
///
/// The page is centred in the viewport when it is smaller than the viewport and
/// aligned to the top otherwise; the result is clamped to the layout's scroll
/// bounds so it is always finite and non-negative.
pub fn scroll_offset_for_page(layout: &CanvasLayout, page: usize) -> f32 {
    let Some(geometry) = layout.page(page) else {
        return 0.0;
    };
    let viewport_height = layout.viewport().height;
    // A page taller than the viewport cannot be centred; align its top so the
    // first line is visible instead of cutting it off.
    let desired = if geometry.rect.height >= viewport_height {
        geometry.rect.y
    } else {
        geometry.rect.y - (viewport_height - geometry.rect.height) * 0.5
    };
    layout.clamp_scroll(0.0, desired).y
}

/// Scroll offset that brings a page-local `rect` into the visible viewport.
///
/// Used after a card places something without a layout (the Place signature
/// card): the rectangle is scrolled so its bottom edge and its right edge are
/// visible, plus a small margin, when they sit outside the viewport (BUG-053).
/// A rectangle already inside the viewport keeps the current offset, so a
/// placement that is already visible does not jump the page.
pub fn reveal_rect_scroll(
    layout: &CanvasLayout,
    page: usize,
    rect: CanvasRect,
    viewport: CanvasSize,
    current: CanvasPoint,
) -> CanvasPoint {
    let Some(mapped) = layout.page_rect_to_canvas(page, rect) else {
        return current;
    };
    const MARGIN: f32 = 24.0;
    let mut x = current.x;
    if mapped.x < x {
        x = mapped.x - MARGIN;
    } else if mapped.x + mapped.width > x + viewport.width {
        x = mapped.x + mapped.width + MARGIN - viewport.width;
    }
    let mut y = current.y;
    if mapped.y < y {
        y = mapped.y - MARGIN;
    } else if mapped.y + mapped.height > y + viewport.height {
        y = mapped.y + mapped.height + MARGIN - viewport.height;
    }
    layout.clamp_scroll(x, y)
}

/// Determine the active page from a canvas scroll offset.
///
/// The page whose rectangle contains the vertical centre of the viewport wins;
/// if the centre falls in a gap, the page containing the viewport's top edge is
/// used, and finally the closest page above the top edge. This pure helper lets
/// the thumbnail pane follow canvas scrolling without any GUI context.
pub fn active_page_from_canvas_scroll(layout: &CanvasLayout, scroll_y: f32) -> usize {
    let viewport_height = layout.viewport().height;
    let centre = scroll_y + viewport_height.max(0.0) * 0.5;
    let top = scroll_y + 1.0;

    for page in layout.pages() {
        if centre >= page.rect.y && centre < page.rect.y + page.rect.height {
            return page.page;
        }
    }
    for page in layout.pages() {
        if top >= page.rect.y && top < page.rect.y + page.rect.height {
            return page.page;
        }
    }

    let mut best_page = 0usize;
    let mut best_top = f32::NEG_INFINITY;
    for page in layout.pages() {
        if page.rect.y <= scroll_y && page.rect.y > best_top {
            best_top = page.rect.y;
            best_page = page.page;
        }
    }
    best_page
}

/// Locate the bundled curated user guide (a single rendered HTML page).
///
/// The previous Help action opened the whole guide folder, which is a set of
/// raw Markdown files and internal design notes. The installer now ships one
/// readable page and Help opens that file.
fn bundled_user_guide() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        candidates.push(directory.join("docs").join("user-guide.html"));
        if let Some(parent) = directory.parent() {
            candidates.push(parent.join("docs").join("user-guide.html"));
            // A macOS app keeps its documents in Contents/Resources.
            let resources = parent.join("Resources").join("docs");
            candidates.push(resources.join("user-guide.html"));
        }
    }
    candidates.push(PathBuf::from("docs").join("user-guide.html"));
    candidates.into_iter().find(|path| path.is_file())
}

/// Build the application icon shown by the OS window switcher.
fn app_icon() -> egui::IconData {
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let index = ((y * size + x) * 4) as usize;
            if x >= 2 && x + 2 < size && y >= 2 && y + 2 < size {
                rgba[index] = 0xc8;
                rgba[index + 1] = 0x34;
                rgba[index + 2] = 0x2b;
                rgba[index + 3] = 0xff;
                let dx = (x as i32 - 16).abs();
                let dy = (y as i32 - 16).abs();
                if (dx - dy).abs() <= 2 && dx <= 9 {
                    rgba[index] = 0xff;
                    rgba[index + 1] = 0xff;
                    rgba[index + 2] = 0xff;
                }
            }
        }
    }
    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

/// Smallest window, in points (DESIGN.md 5.2 / 8).
///
/// The width fits the bottom bar with the AI Assistant and Tools panels open;
/// the height fits a 1280x720 screen at 150%.
pub(crate) const MIN_WINDOW: [f32; 2] = [metrics::MIN_WINDOW_WIDTH, metrics::MIN_WINDOW_HEIGHT];

/// Test-only: id under which the drawn shell regions are recorded.
#[cfg(test)]
const SHELL_METRICS_ID: &str = "pdfxi.shell.layout_metrics";

/// Test-only snapshot of the shell regions drawn in one frame.
///
/// Lets layout tests read the real rects after the panels and drawers ran,
/// instead of inferring them from widget positions.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct ShellLayoutMetrics {
    /// Full window rect in points.
    viewport: egui::Rect,
    /// Responsive class chosen for the window width.
    class: viewport::ViewportClass,
    /// How the pages panel was presented.
    pages: viewport::PanelPlacement,
    /// How the tools panel was presented.
    tools: viewport::PanelPlacement,
    /// Left icon rail.
    rail: egui::Rect,
    /// Document canvas.
    canvas: egui::Rect,
    /// Region drawers may occupy: beside the rail, below the command bar and
    /// above the status/bottom bars.
    body: egui::Rect,
    /// Drawn pages drawer, when it was presented and not dismissed.
    pages_drawer: Option<egui::Rect>,
    /// Drawn tools drawer.
    tools_drawer: Option<egui::Rect>,
    /// m-slow reveal of the pages drawer (1 when settled or reduced motion).
    pages_reveal: f32,
    /// m-slow reveal of the tools drawer (1 when settled or reduced motion).
    tools_reveal: f32,
}

/// The viewer window as it is first created.
pub(crate) fn window_viewport() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(app_name())
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size(MIN_WINDOW)
        .with_decorations(false)
        .with_resizable(true)
        .with_icon(std::sync::Arc::new(app_icon()))
}

/// Launch the native PDFXI viewer window.
///
/// This is the entry point used by the `pdfxi-ui` binary. It builds a
/// [`eframe::NativeOptions`] with a sensible default viewport and starts the
/// eframe event loop with a default [`PdfxiApp`]. The call returns once the
/// window has been closed; a startup or runtime failure is returned as a
/// readable message so the host can log it and show it to the user instead of
/// writing to a console the GUI subsystem does not have.
pub fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let options = eframe::NativeOptions {
        viewport: window_viewport(),
        ..eframe::NativeOptions::default()
    };

    eframe::run_native(
        app_name(),
        options,
        Box::new(move |_creation_context| {
            let print_requested = arguments.iter().any(|argument| argument == "--print");
            // View-only deep link: open the Nth annotation's thread at startup.
            let open_annotation = arguments.iter().find_map(|argument| {
                argument
                    .strip_prefix("--open-annotation=")
                    .and_then(|value| value.parse::<usize>().ok())
            });
            let launch = settings::parse_launch_arguments(&arguments);
            let mut app = PdfxiApp::new_for_window();
            app.apply_launch_options(&launch);
            app.open_startup_argument(arguments);
            app.apply_launch_title(launch.title.as_deref());
            app.apply_launch_panel(launch.panel);
            app.apply_launch_tool(launch.tool);
            app.apply_launch_help(launch.open_help);
            app.apply_launch_presentation(launch.presentation);
            if let Some(question) = launch.assistant_question {
                app.request_launch_question(question);
            }
            if print_requested {
                app.dispatch(AppCommand::Print, None);
            }
            if let Some(index) = open_annotation
                && let Some(entry) = app.annotations().get(index.saturating_sub(1))
            {
                app.dispatch(
                    AppCommand::OpenAnnotation {
                        page: entry.page,
                        id: entry.view.id.clone(),
                    },
                    None,
                );
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| format!("PDFXI viewer exited with an error: {error}"))
}

/// The eframe application implementing the PDFXI viewer shell.
///
/// It owns an [`AppState`] and renders it as a toolbar, a document tab strip, a
/// command bar, and the document canvas. Every control and keyboard
/// shortcut maps to a method on this type that mutates only the underlying
/// state, keeping behavior testable without a window.
/// A two-pane split of the canvas.
///
/// Each pane keeps its own scroll offset; both show the active tab. The layout
/// math and the ratio live in [`SplitLayout`], so the GUI only stores state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SplitView {
    /// Which way the viewport is divided.
    pub(crate) layout: SplitLayout,
    /// Scroll offset of each pane, first (top/left) then second (bottom/right).
    pub(crate) scroll: [CanvasPoint; 2],
}

impl SplitView {
    /// A split of `direction` at the default ratio, both panes starting at
    /// the current scroll offset.
    pub(crate) fn new(direction: SplitDirection, scroll: CanvasPoint) -> Option<Self> {
        let layout = match direction {
            SplitDirection::Horizontal => SplitLayout::horizontal(DEFAULT_SPLIT_RATIO),
            SplitDirection::Vertical => SplitLayout::vertical(DEFAULT_SPLIT_RATIO),
        }
        .ok()?;
        Some(Self {
            layout,
            scroll: [scroll, scroll],
        })
    }
}

/// The desktop viewer's application state and `egui` shell.
#[derive(Default)]
pub struct PdfxiApp {
    state: AppState,
    status: String,
    /// The status text of the last operation that failed (BUG-193).
    ///
    /// The status line uses the error colour while it still shows this text, so
    /// any later message is neutral again without clearing this.
    failure: Option<String>,
    /// Unsaved-change policy consulted by every tab-close action.
    close_policy: UiClosePolicy,
    /// Typed errors surfaced by recent document-open attempts.
    open_errors: Vec<OpenError>,
    /// Whether the in-app "Open PDF" path dialog is visible.
    open_dialog_open: bool,
    /// Dismissible banner for the most recent open failure.
    open_error_banner: Option<shell::error_banner::ErrorBannerState>,
    /// Real page sizes in points, indexed by page of the active document.
    page_sizes: Vec<PageSize>,
    /// Real selectable text for each page extracted so far.
    text_pages: Vec<OwnedTextPage>,
    /// Pages whose text is still pending, extracted a few per frame.
    pending_text_pages: VecDeque<usize>,
    /// Active shell appearance.
    theme: ThemeMode,
    /// Theme preference that resolves to [`Self::theme`] each frame.
    theme_preference: ThemePreference,
    /// Which window controls the custom title bar draws.
    window_controls: WindowControlStyle,
    /// Full-screen presentation mode: only the page is drawn.
    presentation: bool,
    /// Whether presentation mode still needs to switch the window to full screen.
    presentation_needs_fullscreen: bool,
    /// Slide state while presenting; `None` outside presentation mode.
    presentation_model: Option<PresentationModel>,
    /// Two-pane split of the canvas; `None` when the canvas is one pane.
    split: Option<SplitView>,
    /// Settings as persisted on disk (launch flags never modify this).
    settings: settings::Settings,
    /// Where settings are saved; `None` for viewers that never touch disk.
    settings_path: Option<PathBuf>,
    /// Feature families enabled in this build.
    capabilities: Capabilities,
    /// OpenCode connection screen state and its worker-thread probe.
    assistant: shell::assistant_connect::AssistantConnection,
    /// Per-document assistant conversation and its worker-thread turn.
    assistant_chat: shell::assistant_chat::AssistantChat,
    /// Mirror of the Diagnose temp-data state, so `modal_open` can see an open
    /// preview without reading egui temporary data.
    diagnose: shell::diagnose::DiagnoseUiState,
    /// The question that owned the previous frame.
    ///
    /// A transition into a question closes every egui popup or menu that was
    /// open over the shell, so a foreground menu cannot sit above the scrim
    /// and run an action behind the question (BUG-071 round 6). The comparison
    /// is against this field rather than `is_some()` so a popup the question
    /// itself opens stays open across frames.
    previous_modal: Option<keyboard::ModalKind>,
    /// Whether Pages and Tools were docked in the last frame.
    docked_before: (bool, bool),
    /// Cards that a panel which stopped being docked has just covered.
    covered_cards: Vec<egui::LayerId>,
    /// A launch/deep-link question to ask once an explicit connect succeeds.
    ///
    /// `None` for every normal run: opening the panel never sets it.
    pending_assistant_question: Option<(Option<TabId>, String)>,
    /// Active left rail and side-panel content.
    active_rail: RailItem,
    /// Set when the pages drawer was dismissed by re-clicking its rail entry.
    ///
    /// Only the drawer presentation reads it; a docked pages panel ignores it,
    /// and selecting another rail entry clears it.
    pages_drawer_closed: bool,
    /// Whether the right tools panel is open.
    tools_open: bool,
    /// Tools-panel search query.
    tools_search: String,
    /// Page thumbnails as a grid rather than a list.
    grid_view: bool,
    /// Editable page-number box text.
    page_box: String,
    /// Set while the page-number box owns keyboard focus.
    page_box_focused: bool,
    /// Persisted shell preferences (tools panel visibility).
    shell_prefs: ShellPreferences,
    /// Where shell preferences are saved; `None` for headless viewers.
    shell_prefs_path: Option<PathBuf>,
    /// Local library, recents and stars.
    library: library::Library,
    /// PDFs found in the library folder on the last refresh.
    library_entries: Vec<library::LibraryEntry>,
    /// Whether the library folder has been read this run.
    library_loaded: bool,
    /// Cached storage total for the meter.
    storage_bytes: u64,
    /// One in-flight background storage scan; at most one worker exists.
    storage_scan: Option<library::StorageScanJob>,
    /// Whether the next frame should start a storage scan.
    storage_scan_pending: bool,
    /// Whether the help window is open.
    help_open: bool,
    /// Task topic the open help window scrolls to and highlights.
    help_topic: Option<shell::help::HelpTopic>,
    /// Set when the help window must scroll to [`Self::help_topic`] once.
    help_scroll_pending: bool,
    /// Structured app log writer. Disabled until the shipped window starts it.
    app_log: AppLog,
    /// Whether a start record was written, so `Drop` writes a matching stop.
    app_log_started: bool,
    /// The fixed event last logged for each visible error surface.
    app_log_errors: BTreeMap<&'static str, FailureEvent>,
    /// Identical failure events seen in the current rate-limit window.
    ///
    /// The value is `(window start, events logged, suppression reported)`.
    failure_budget: BTreeMap<FailureEvent, (Instant, usize, bool)>,
    /// A fixed failure reported by a command handler for the next dispatch.
    pending_failure: Option<FailureEvent>,
    /// App log window state.
    app_log_ui: shell::app_log_window::AppLogUiState,
    /// Editable display name in the identity popover.
    identity_name: String,
    /// Whether the identity popover is open.
    identity_open: bool,
    /// One editing session per open tab, keyed by tab id.
    pub(super) sessions: BTreeMap<TabId, DocumentSession>,
    /// The document the shell's per-document state currently describes.
    ///
    /// Compared before every activation so re-activating the tab that is
    /// already active never resets text, selection, Find results or drafts
    /// (BUG-039 regression).
    shell_document: Option<TabId>,
    /// Tabs whose document permissions deny modification.
    pub(super) read_only_tabs: BTreeSet<TabId>,
    /// Open password prompt, if any.
    pub(super) password_prompt: Option<shell::session::PasswordPrompt>,
    /// Open unsaved-changes prompt, if any.
    pub(super) pending_close: Option<shell::session::PendingClose>,
    /// The user asked to close the whole window and a prompt is resolving it.
    pub(super) close_window_after_resolve: bool,
    /// Set when every dirty tab is resolved and the window may close.
    pub(super) request_window_close: bool,
    /// Set when the app must post a real platform close request.
    pub(super) request_platform_close: bool,
    /// Open external-modification dialog, if any.
    pub(super) save_conflict: Option<shell::session::SaveConflict>,
    /// Comments list, rail badge, note draft and thread popup.
    comments: shell::comments::CommentsUiState,
    /// Fill & Sign state: cached AcroForm model, panel, draft and notices.
    forms: shell::forms::FormsUiState,
    /// Certificate signing card and signature verification readout.
    signing: shell::signing::SigningUiState,
    /// Versions of shared review files this run knows, and any conflict.
    shared_review: shell::shared_review::SharedReviewState,
    /// The shared folder's PDF list, read on a worker.
    shared_files: shell::shared_files::SharedFiles,
    /// Fill & Sign typed/drawn/image signature placement card.
    signature_place: shell::signature_place::SignaturePlaceState,
    /// Bookmarks panel state for the active document.
    bookmarks: shell::bookmarks_panel::BookmarksPanelState,
    /// Document properties window state.
    properties_state: shell::bookmarks_panel::DocumentPropertiesState,
    /// Notifications window and its on-disk store.
    notifications: shell::notifications::NotificationsUiState,
    /// Convert to PDF card state.
    convert: shell::convert_card::ConvertUiState,
    /// Organize Pages card and its thumbnail selection.
    organize: shell::organize_card::OrganizeUiState,
    /// Combine Files card state.
    combine: shell::organize_card::CombineUiState,
    /// Pages-panel page menu state.
    page_menu: shell::organize_card::PageMenuUiState,
    /// Protect PDF card state.
    protect: shell::protect_card::ProtectUiState,
    /// Redact and sanitize card state.
    redact: shell::redact_card::RedactUiState,
    /// Edit PDF tool state and its toolbar window.
    edit: shell::edit_tool::EditToolState,
    /// Export card state.
    export_ui: shell::export_card::ExportUiState,
    /// Pre-print panel, progress and worker state.
    print_ui: shell::print_dialog::PrintUiState,
    /// Cache key of the document bound to the renderer: its tab, its path and
    /// its session revision, so edits, undo and redo reload the canvas. `None`
    /// means no document is bound (a path-less tab, or no tab at all).
    #[cfg(feature = "pdfium")]
    renderer_key: Option<(TabId, Option<PathBuf>, usize)>,
    /// Set when the bound renderer state must be rebuilt on the next refresh.
    ///
    /// A no-op refresh is a legitimate early return, so invalidation needs an
    /// explicit flag instead of a sentinel key: `None` is itself a real state
    /// (a path-less tab, or no tab at all).
    #[cfg(feature = "pdfium")]
    renderer_stale: bool,
    /// Monotonic count of renderer loads; a change means the canvas source is
    /// newer than any raster or texture built from the previous document state.
    render_generation: u64,
    /// Theme last installed on the egui context.
    applied_theme: Option<ThemeMode>,
    scroll_x: f32,
    scroll_y: f32,
    /// Active text selection over real page text; empty until text is wired.
    selection: SelectionModel,
    find: FindState,
    /// Editable query mirrored into `find` on change.
    find_query: String,
    /// Checkbox state for case-sensitive matching.
    find_case: bool,
    /// Checkbox state for whole-word matching.
    find_word: bool,
    /// Whether the find bar is visible.
    find_open: bool,
    /// Set when the query field must take keyboard focus on its next frame.
    find_focus: bool,
    /// Where the find bar was drawn, for the layout test.
    #[cfg(test)]
    find_bar_rect: Option<egui::Rect>,
    /// Set when navigation should scroll to the current match next frame.
    pending_scroll: bool,
    /// Set when a placement should scroll its rectangle into view next frame.
    ///
    /// The Place signature card has no layout, so it records the page-local
    /// rectangle here; the canvas consumes it once it has a layout (BUG-053).
    pending_reveal: Option<(usize, CanvasRect)>,
    /// Set when a thumbnail click should scroll the canvas next frame.
    pending_page_scroll: Option<usize>,
    /// Set when opening a signed document should reveal its signature block.
    pending_signature_scroll: Option<usize>,
    /// Window-free thumbnail navigation pane model.
    thumbs: ThumbnailPaneState,
    /// When true, the next pane frame scrolls its active row into view.
    thumb_follow_active: bool,
    /// GPU textures for generated thumbnails, keyed by page.
    #[cfg(feature = "pdfium")]
    thumb_textures: std::collections::HashMap<usize, egui::TextureHandle>,
    /// Bounded cache of real page rasters from the open document.
    #[cfg(feature = "pdfium")]
    raster_cache: RasterCache,
    /// The native renderer; `None` when the fixture could not be opened.
    #[cfg(feature = "pdfium")]
    pdfium_renderer: Option<PdfiumRenderer>,
    /// Cancellation token for the open document's raster work.
    ///
    /// Held across frames so a long render can be cancelled when the user
    /// switches documents instead of being scoped to one frame.
    #[cfg(feature = "pdfium")]
    raster_cancel: CancellationToken,
    /// One GPU texture per laid-out page, refreshed on zoom/rotation changes.
    #[cfg(feature = "pdfium")]
    textures: std::collections::HashMap<usize, LiveTexture>,
}

impl PdfxiApp {
    /// Create a viewer with no open documents.
    pub fn new() -> Self {
        let defaults = Self::default();
        let identity_name = defaults.settings.display_name.clone();
        let mut app = defaults;
        app.page_box = "1".to_owned();
        app.identity_name = identity_name;
        // Headless tests must never write the user's real notification file.
        app.notifications.path = Some(Self::default_test_notifications_path());
        app
    }

    /// Create an empty viewer window with persisted preferences applied.
    ///
    /// No document is opened automatically: with no PDF there is nothing
    /// honest to show, so the shell starts on its Home state. Tests use
    /// [`Self::new`] and drive tabs explicitly.
    pub fn new_for_window() -> Self {
        let mut app = Self::new();
        app.load_persisted_settings();
        // The shipped shell uses the per-user notification file, not the
        // isolated path that Self::new installs for headless tests.
        app.notifications.path = None;
        // The shipped shell also writes the structured app log, and pairs the
        // start record with a stop record in Drop.
        app.app_log = AppLog::platform();
        app.app_log_started = true;
        app.log_app(Level::Info, Area::App, "App started");
        app
    }

    /// Point the structured app log at `directory` and record a start event.
    ///
    /// Tests and offscreen captures use this to keep the user's real log
    /// untouched. The shipped window uses the platform directory through
    /// [`Self::new_for_window`].
    pub fn set_app_log_directory(&mut self, directory: impl Into<PathBuf>) {
        self.app_log = AppLog::with_directory(directory);
        self.app_log_started = true;
        self.app_log_errors.clear();
        self.failure_budget.clear();
        self.pending_failure = None;
        self.app_log_ui = Default::default();
        self.log_app(Level::Info, Area::App, "App started");
    }

    /// Wait until every app log record written so far is on disk.
    pub fn flush_app_log(&self) {
        self.app_log.flush();
    }

    /// Install a specific app log writer for a test.
    #[cfg(test)]
    pub(crate) fn set_app_log_for_test(&mut self, log: AppLog) {
        self.app_log = log;
        self.app_log_started = true;
    }

    /// Directory that holds `app.jsonl` and its rotated file.
    #[must_use]
    pub fn app_log_directory(&self) -> PathBuf {
        self.app_log.directory().to_path_buf()
    }

    /// Write one structured record. Callers use a fixed event text, never a
    /// command debug dump or a user value.
    pub(crate) fn log_app(&self, level: Level, area: Area, message: &str) {
        self.app_log.log(level, area, message);
    }

    /// Every visible error, as a fixed event and whether it is present.
    ///
    /// The watcher never reads the message text of a status, banner or card.
    /// A slot contributes only its presence and one [`FailureEvent`], so a
    /// field name, bookmark title, document title, comment or form value can
    /// never reach the file through an error.
    fn error_slots(&self) -> Vec<(&'static str, FailureEvent, bool)> {
        let banner_event = self
            .open_error_banner
            .as_ref()
            .and_then(shell::error_banner::ErrorBannerState::error)
            .map_or(FailureEvent::OpenFailed, |error| {
                error.kind().failure_event()
            });
        vec![
            (
                "open-banner",
                banner_event,
                self.open_error_banner.is_some(),
            ),
            (
                "password",
                FailureEvent::OpenFailed,
                self.password_prompt
                    .as_ref()
                    .is_some_and(|prompt| prompt.error.is_some()),
            ),
            (
                "save-conflict",
                FailureEvent::SaveFailed,
                self.save_conflict.is_some(),
            ),
            (
                "comments",
                FailureEvent::CommentActionFailed,
                self.comments.error.is_some(),
            ),
            (
                "forms-error",
                FailureEvent::FormActionFailed,
                self.forms.error.is_some(),
            ),
            (
                "convert",
                FailureEvent::ConvertFailed,
                self.convert.error.is_some(),
            ),
            (
                "export",
                FailureEvent::ExportFailed,
                self.export_ui.error.is_some(),
            ),
            (
                "organize",
                FailureEvent::OrganizeFailed,
                self.organize.error.is_some(),
            ),
            (
                "combine",
                FailureEvent::OrganizeFailed,
                self.combine.error.is_some(),
            ),
            (
                "page-menu",
                FailureEvent::OrganizeFailed,
                self.page_menu.error.is_some(),
            ),
            (
                "protect",
                FailureEvent::ProtectFailed,
                self.protect.error.is_some(),
            ),
            (
                "redact",
                FailureEvent::RedactFailed,
                self.redact.error.is_some(),
            ),
            (
                "signing",
                FailureEvent::SignFailed,
                self.signing.error.is_some(),
            ),
            (
                "signing-identity",
                FailureEvent::SignFailed,
                self.signing.identity_error.is_some(),
            ),
            (
                "signing-verification",
                FailureEvent::SignFailed,
                self.signing.verification_error.is_some(),
            ),
            (
                "signing-request",
                FailureEvent::SignFailed,
                self.signing.tracker_error.is_some(),
            ),
            (
                "signature-place",
                FailureEvent::SignFailed,
                self.signature_place.error.is_some(),
            ),
            (
                "properties",
                FailureEvent::LibraryFailed,
                self.bookmarks.error.is_some(),
            ),
            (
                "notifications",
                FailureEvent::AppFailed,
                self.notifications.error.is_some(),
            ),
            (
                "edit-error",
                FailureEvent::EditFailed,
                self.edit.error.is_some(),
            ),
            ("edit-ocr", FailureEvent::OcrFailed, self.edit.ocr_failed),
            (
                "print",
                FailureEvent::PrintFailed,
                self.print_ui.error().is_some(),
            ),
            (
                "assistant",
                FailureEvent::AssistantFailed,
                self.assistant_chat.error().is_some(),
            ),
            (
                "assistant-pair",
                FailureEvent::AssistantFailed,
                self.assistant.pair_error().is_some(),
            ),
        ]
    }

    /// Note a failure that has no typed card slot of its own.
    ///
    /// Command handlers call this on their failure branch; [`Self::dispatch`]
    /// records the fixed event after the command, so a status string is never
    /// written. The event is consumed by the next dispatch or frame.
    pub(crate) fn note_failure(&mut self, event: FailureEvent) {
        self.pending_failure = Some(event);
    }

    /// Write one fixed failure, applying the identical-event rate limit.
    ///
    /// The first [`MAX_IDENTICAL_FAILURES_PER_MINUTE`] copies in a window are
    /// written as errors. One further fixed warning says repeats were
    /// suppressed, and later copies stay out of the file until the window
    /// passes. A toggling slot therefore cannot rotate the log on its own.
    pub(crate) fn record_failure(&mut self, event: FailureEvent) {
        let now = Instant::now();
        let mut write = None;
        let budget = self.failure_budget.entry(event).or_insert((now, 0, false));
        if now.duration_since(budget.0) >= FAILURE_RATE_WINDOW {
            *budget = (now, 0, false);
        }
        if budget.1 < MAX_IDENTICAL_FAILURES_PER_MINUTE {
            budget.1 += 1;
            write = Some(Level::Error);
        } else if !budget.2 {
            budget.2 = true;
            write = Some(Level::Warn);
        }
        match write {
            Some(Level::Error) => self.log_app(Level::Error, event.area(), event.message()),
            Some(_) => self.log_app(
                Level::Warn,
                event.area(),
                "Repeated failures suppressed for this minute",
            ),
            None => {}
        }
    }

    /// Log every visible error whose typed identity changed.
    ///
    /// A slot is keyed by its surface, and the fixed event is the identity: a
    /// slot that changes event (for example edit to OCR) is logged again while
    /// it stays visible. Returns the fixed events logged this call, so a
    /// command's success result is not also written when its card error was
    /// just logged. Never reads a status, banner or card string.
    pub(crate) fn sync_app_log_errors(&mut self) -> Vec<FailureEvent> {
        let mut logged = Vec::new();
        let mut current = BTreeMap::new();
        for (slot, event, present) in self.error_slots() {
            if present {
                if self.app_log_errors.get(slot).copied() != Some(event) {
                    self.record_failure(event);
                    logged.push(event);
                }
                current.insert(slot, event);
            }
        }
        self.app_log_errors = current;
        logged
    }

    /// Whether an error is currently visible in `area`.
    ///
    /// Used by the dispatcher to suppress a success event when the command
    /// filled a banner or card error instead.
    pub(crate) fn has_visible_error(&self, area: Area) -> bool {
        self.error_slots()
            .into_iter()
            .any(|(_, event, present)| present && event.area() == area)
    }

    /// Fixed result text for the commands whose outcome the log records.
    ///
    /// The text never contains a command argument, a query, a comment, a form
    /// value, a password or a path.
    pub(crate) fn result_event(label: &str) -> Option<(&'static str, Area)> {
        let event = match label {
            "open-path" | "open-dropped" => ("Open finished", Area::Open),
            "save" | "save-as" | "overwrite-document" => ("Save finished", Area::Save),
            "export" | "export-xfdf-dialog" | "export-fdf-dialog" => {
                ("Export finished", Area::Export)
            }
            "print" | "confirm-print" | "cancel-print" => ("Print job updated", Area::Print),
            "sign" | "place-signature" | "request-signature" => {
                ("Signature action finished", Area::Sign)
            }
            "edit-document" => ("Edit tool toggled", Area::Edit),
            "cancel-ocr" => ("OCR cancelled", Area::Ocr),
            "add-note" | "update-annotation" | "reply-to-annotation" | "delete-annotation" => {
                ("Comment action finished", Area::Comments)
            }
            "set-form-text"
            | "toggle-form-checkbox"
            | "set-form-choice"
            | "set-form-radio"
            | "reset-form-fields"
            | "flatten-form" => ("Form action finished", Area::Forms),
            "find-next" | "find-previous" => ("Search updated", Area::Search),
            "assistant-ask" | "assistant-summarize" | "assistant-key-insights" => {
                ("Assistant request started", Area::Assistant)
            }
            "convert-to-pdf" => ("Convert action finished", Area::Convert),
            "organize" | "combine-files" | "add-page" | "page-menu" => {
                ("Organize action finished", Area::Organize)
            }
            "protect" => ("Protect action finished", Area::Protect),
            "redact" => ("Redact action finished", Area::Redact),
            _ => return None,
        };
        Some(event)
    }

    /// Load the per-user settings file, when the platform exposes one.
    ///
    /// A missing, unreadable, or corrupt file leaves the defaults in place, so
    /// startup never blocks or fails on settings.
    fn load_persisted_settings(&mut self) {
        let Some(path) = settings::default_path() else {
            return;
        };
        self.settings = settings::load(&path);
        self.theme_preference = self.settings.theme;
        self.window_controls = self.settings.window_controls;
        self.settings_path = Some(path);
        self.shell_prefs_path = shell_preferences::default_path();
        if let Some(prefs_path) = &self.shell_prefs_path {
            self.shell_prefs = shell_preferences::load(prefs_path);
            self.tools_open = self.shell_prefs.tools_open;
        }
        self.identity_name = self.settings.display_name.clone();
        self.assistant
            .set_saved_model(self.settings.assistant_model.clone());
        self.assistant
            .set_last_endpoint(self.settings.assistant_endpoint.clone());
        self.capabilities = if self.settings.shared_folder.is_some() {
            Capabilities::available().with(Capability::Shared)
        } else {
            Capabilities::available()
        };
        self.library = library::Library::new(library::Library::default_path());
        self.refresh_library();
    }

    /// Apply one run's launch flags on top of the saved settings.
    ///
    /// Only the effective fields change; [`Self::settings`] keeps the on-disk
    /// values so a flag is never written back by an unrelated save.
    fn apply_launch_options(&mut self, options: &LaunchOptions) {
        let effective = self.settings.with_overrides(options);
        self.theme_preference = effective.theme;
        self.window_controls = effective.window_controls;
    }

    /// Apply a `--set-title=` title edit through the active session.
    ///
    /// The same `session.edit` path a document-properties dialog would use;
    /// it exists so captures and headless verification can show a dirty tab.
    fn apply_launch_title(&mut self, title: Option<&str>) {
        let Some(title) = title else {
            return;
        };
        if let Err(error) = self.set_active_document_title(title) {
            self.fail(error.to_string());
        } else {
            self.failed_if(self.active_is_read_only());
        }
    }

    /// Apply a `--rail=`/`--panel=` deep link after startup documents open.
    fn apply_launch_panel(&mut self, panel: Option<LaunchPanel>) {
        let Some(panel) = panel else {
            return;
        };
        self.active_rail = match panel {
            LaunchPanel::Home => RailItem::Home,
            LaunchPanel::Files => RailItem::Files,
            LaunchPanel::Recent => RailItem::Recent,
            LaunchPanel::Starred => RailItem::Starred,
            LaunchPanel::Pages => RailItem::Pages,
            LaunchPanel::Shared => RailItem::Shared,
            LaunchPanel::Comments => RailItem::Comments,
            LaunchPanel::AiAssistant => RailItem::AiAssistant,
        };
        self.pages_drawer_closed = false;
    }

    /// Apply a `--tool=` deep link after startup documents open.
    ///
    /// The tool name maps to the same [`AppCommand`] its panel control emits, so
    /// a deep link can never do more than the real control. When the capability
    /// is off the command does what a click would: it reports the tool is not
    /// available and changes nothing else.
    fn apply_launch_tool(&mut self, tool: Option<settings::LaunchTool>) {
        let Some(tool) = tool else {
            return;
        };
        let command = match tool {
            settings::LaunchTool::Edit => AppCommand::EditDocument,
            settings::LaunchTool::Comment => AppCommand::Comment,
            settings::LaunchTool::Highlight => AppCommand::Highlight,
            settings::LaunchTool::Fill => AppCommand::FillAndSign,
            settings::LaunchTool::Sign => AppCommand::Sign,
            settings::LaunchTool::RequestSignature => AppCommand::RequestSignature,
            settings::LaunchTool::Organize => AppCommand::Organize,
            settings::LaunchTool::Export => AppCommand::Export,
            settings::LaunchTool::Convert => AppCommand::ConvertToPdf,
            settings::LaunchTool::Protect => AppCommand::Protect,
            settings::LaunchTool::AiAssistant => AppCommand::AiAssistant,
        };
        self.dispatch(command, None);
    }

    /// Apply an `--open-help`/`--help-window` deep link.
    ///
    /// Opens the same Help window the Help menu opens, so the flag cannot do
    /// more than the real control. It is a startup action only: no launch flag
    /// changes the saved shell preferences.
    fn apply_launch_help(&mut self, open_help: bool) {
        if open_help {
            self.help_open = true;
        }
    }

    /// Start the full-screen presentation mode requested with `--present`.
    ///
    /// Presentation mode draws only the current page on a black canvas. The
    /// window goes full screen on the first frame, the page is letterboxed into
    /// the window by [`PresentationModel::layout`], and `update` handles the
    /// navigation keys; `Escape` leaves the mode and restores the window
    /// decorations.
    pub fn apply_launch_presentation(&mut self, enabled: bool) {
        if !enabled {
            return;
        }
        self.presentation = true;
        self.presentation_needs_fullscreen = true;
        self.presentation_model = None;
        self.tools_open = false;
        // BUG-098: presentation mode returns before `frame_ui`, so the panel
        // cannot consume a reveal set before or during this frame. Clear it at
        // the start rather than letting it fire on a later panel open.
        self.export_ui.reveal = false;
        self.find_open = false;
        self.close_help();
    }

    /// Whether presentation mode is active.
    #[must_use]
    pub fn is_presenting(&self) -> bool {
        self.presentation
    }

    /// The theme preference currently in effect.
    #[must_use]
    pub fn theme_preference(&self) -> ThemePreference {
        self.theme_preference
    }

    /// The window control style currently in effect.
    #[must_use]
    pub fn window_controls(&self) -> WindowControlStyle {
        self.window_controls
    }

    /// Select a theme preference and persist it when possible.
    pub fn set_theme_preference(&mut self, preference: ThemePreference) {
        self.theme_preference = preference;
        self.settings.theme = preference;
        self.persist_settings(None);
    }

    /// Select a window control style and persist it when possible.
    pub fn set_window_controls(&mut self, style: WindowControlStyle) {
        self.window_controls = style;
        self.settings.window_controls = style;
        self.persist_settings(None);
    }

    /// Save the persisted settings and say in the status line how it went.
    ///
    /// `done` is the sentence for a change the user should read about.
    fn persist_settings(&mut self, done: Option<&str>) {
        let saved = self
            .settings_path
            .as_deref()
            .map_or(Ok(()), |path| settings::save(path, &self.settings))
            .map_err(|error| error.to_string());
        self.report_saved("settings", done, saved);
    }

    /// Never call a change done when it is lost at the next start (BUG-174,
    /// BUG-200): it applies now, but it was not saved.
    fn report_saved(&mut self, what: &str, done: Option<&str>, saved: Result<(), String>) {
        match (saved, done) {
            (Ok(()), Some(done)) => done.clone_into(&mut self.status),
            (Ok(()), None) => {}
            (Err(error), Some(done)) => {
                self.fail(format!(
                    "Could not save {what}. {done} until PDFXI closes: {error}"
                ));
            }
            (Err(error), None) => self.fail(format!("Could not save {what}: {error}")),
        }
    }

    /// Borrow the underlying UI-agnostic application state.
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// The most recent user-facing status message, or an empty string.
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Show `message` as the reason an operation failed.
    pub(crate) fn fail(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.failure = Some(message.clone());
        self.status = message;
    }

    /// Show the result of an operation: its success text, or why it failed.
    pub(crate) fn report(&mut self, result: Result<String, String>) {
        match result {
            Ok(done) => self.status = done,
            Err(error) => self.fail(error),
        }
    }

    /// Mark the message shown now as a failure when the operation was refused.
    pub(crate) fn failed_if(&mut self, refused: bool) {
        if refused {
            self.failure = Some(self.status.clone());
        }
    }

    /// Whether the status line shows a failure. Only the operation decides
    /// that; the words of a message or a file name never do.
    pub(crate) fn status_failed(&self) -> bool {
        self.failure.as_deref() == Some(self.status.as_str()) && !self.status.is_empty()
    }

    /// Whether a platform close request is pending (test accessor).
    ///
    /// eframe 0.33 cannot close the root viewport with
    /// [`egui::ViewportCommand::Close`], so the shell records the intent and
    /// finishes the close at the next frame boundary. See ADR 0010.
    #[must_use]
    pub fn platform_close_requested(&self) -> bool {
        self.request_platform_close
    }

    /// Whether the right tools panel is currently open.
    #[must_use]
    pub fn tools_open(&self) -> bool {
        self.tools_open
    }

    /// Whether the Pages panel draws thumbnails as a grid rather than a list.
    #[must_use]
    pub fn grid_view(&self) -> bool {
        self.grid_view
    }

    /// The rail item whose side-panel content is currently shown.
    #[must_use]
    pub fn active_rail(&self) -> RailItem {
        self.active_rail
    }

    /// The local display name used for comment authors and signers.
    #[must_use]
    pub fn display_name(&self) -> &str {
        &self.settings.display_name
    }

    /// Avatar initials derived from the display name.
    #[must_use]
    pub fn initials(&self) -> String {
        library::initials(&self.settings.display_name)
    }

    /// Borrow the local library, recents and stars.
    #[must_use]
    pub fn library(&self) -> &library::Library {
        &self.library
    }

    /// PDFs found in the library folder on the last refresh.
    #[must_use]
    pub fn library_entries(&self) -> &[library::LibraryEntry] {
        &self.library_entries
    }

    /// Cached storage total for the meter, in bytes.
    #[must_use]
    pub fn storage_bytes(&self) -> u64 {
        self.storage_bytes
    }

    /// Whether the help window is open.
    #[must_use]
    pub fn help_open(&self) -> bool {
        self.help_open
    }

    /// The task topic the help window is highlighting, if any.
    ///
    /// Reports `None` while the window is closed, so dismissing Help can never
    /// leave a stale topic selected for the next time it opens.
    #[must_use]
    pub fn help_topic(&self) -> Option<HelpTopic> {
        if self.help_open {
            self.help_topic
        } else {
            None
        }
    }

    /// Whether `path` is starred.
    #[must_use]
    pub fn is_starred(&self, path: &Path) -> bool {
        self.library.is_starred(path)
    }

    /// Initialize per-tab shell state for a newly opened document.
    ///
    /// The page count is filled in by the renderer once the document is open;
    /// until then it stays zero so the shell never invents content. Find,
    /// selection, and thumbnails start empty and are populated only from real
    /// document data.
    fn finish_new_tab(&mut self, id: TabId) {
        // The new document replaces the previous one in the whole shell: a
        // comment window, an edit selection, a find result or an armed tool
        // from the old file may never re-resolve onto this one (BUG-039).
        self.clear_document_ui_state();
        // This tab is now the document the shell's state describes, so later
        // re-activations of it are not treated as a document change.
        self.shell_document = Some(id);
        if let Some(tab) = self.state.tab_mut(id) {
            tab.set_page_count(0);
        }
        // A newly focused document starts with one pane bound to it. Any prior
        self.find.set_pages(Vec::new());
        self.page_sizes.clear();
        self.text_pages.clear();
        self.pending_text_pages.clear();
        self.selection.clear();
        self.scroll_x = 0.0;
        self.scroll_y = 0.0;
        self.pending_scroll = false;
        self.pending_page_scroll = None;
        self.pending_signature_scroll = None;
        self.thumbs.reset(0);
        self.thumb_follow_active = true;
        self.assistant_chat
            .sync_document(self.state.active_tab_id());
        self.active_rail = RailItem::Pages;
        self.pages_drawer_closed = false;
        self.page_box = "1".to_owned();
        #[cfg(feature = "pdfium")]
        self.thumb_textures.clear();
    }

    /// Close the active tab, if any, using the configured [`UiClosePolicy`].
    ///
    /// A clean tab closes immediately. A dirty tab raises the save / discard /
    /// cancel prompt. A vetoed close leaves the workspace untouched and reports
    /// why through [`Self::status`].
    pub fn close_active_tab(&mut self) {
        if self.state.active_tab_id().is_some() {
            self.request_close_active_tab();
        } else {
            self.fail("No tab to close".to_string());
        }
    }

    /// Close a specific tab, consulting the unsaved-change policy hook.
    ///
    /// Returns `true` when the tab was actually removed. Returns `false` when
    /// the tab was kept by the policy, did not exist, or no tab was active; in
    /// every case [`Self::status`] describes the outcome.
    pub fn close_tab_by_id(&mut self, id: TabId) -> bool {
        let policy = self.close_policy;
        let title = self.state.tab_title(id).unwrap_or_default();
        let was_active = self.state.active_tab_id() == Some(id);
        let place = self.reading_place(id);
        let outcome = match self
            .state
            .close_tab_with_policy(id, |tab| policy.decide(tab))
        {
            Ok(outcome) => outcome,
            Err(error) => {
                self.fail(error.to_string());
                return false;
            }
        };
        match outcome {
            crate::CloseOutcome::Closed { .. } => {
                self.remember_reading_place(place);
                self.forget_tab_state(id);
                self.status = format!("Closed tab {id}");
                self.restore_scroll_from_active();
                if was_active {
                    // The closed tab was the document that was showing, so its
                    // comment window, drafts and find results go with it.
                    self.clear_document_ui_state();
                }
                self.shell_document = self.state.active_tab_id();
                self.refresh_renderer_for_active_tab();
                true
            }
            crate::CloseOutcome::Cancelled { .. } => {
                self.status = format!("Unsaved changes in {title}; save or discard before closing");
                false
            }
        }
    }

    /// Cancel a window close while any tab has unsaved changes and prompt for
    /// each one. Closing a tab already prompted; the window path did not, so
    /// Alt+F4 or the title-bar close silently discarded every unsaved change.
    ///
    /// A **clean** OS close is not cancelled: eframe accepts it in this frame,
    /// and the Windows platform close calls `std::process::exit(0)` before any
    /// later `update` can join the OCR worker. The clean branch therefore kills
    /// the sidecar and removes its work directory synchronously. See
    /// [`Self::finish_clean_window_close`].
    fn handle_close_request(&mut self, ctx: &egui::Context) {
        let requested = ctx.input(|input| input.viewport().close_requested());
        self.handle_close_request_with(ctx, requested);
    }

    /// The platform close decision, split from [`Self::handle_close_request`]
    /// so the clean branch is testable without an `eframe::Frame`.
    ///
    /// `requested` is the `close_requested` value eframe read from the platform;
    /// a bare [`egui::Context`] is enough to observe a `CancelClose` command
    /// when a prompt is needed.
    fn handle_close_request_with(&mut self, ctx: &egui::Context, requested: bool) {
        if !requested || self.request_window_close {
            return;
        }
        if self.begin_window_close_prompt() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else {
            self.finish_clean_window_close();
        }
    }

    /// Finish a **clean** OS window close (Alt+F4, window-menu Close, WM_CLOSE).
    ///
    /// Unlike the app-level close flags folded by [`Self::resolve_window_close`],
    /// a clean platform close is accepted by eframe in the same frame and never
    /// reaches that helper again. This kills the OCR sidecar and removes its
    /// private work directory before eframe exits, bounded at 2 s. A no-op when
    /// no job exists. There is one residual window: `AppCommand::CancelOcr` or a
    /// tab close already took and dropped the job, so its worker needs up to one
    /// 50 ms sidecar tick to die and cannot be joined by a close in that tiny
    /// interval. The Cancel button deliberately stays non-blocking. The clean
    /// marker is written only after that wait, as the last step before exit, so
    /// a crash after it is treated as a clean quit.
    pub(crate) fn finish_clean_window_close(&mut self) {
        // The up-to-2 s OCR wait runs first. The clean marker is the last step
        // before eframe exits: a crash after it is treated as a clean quit, and
        // if both the marker and the `App stopped` record are lost the next
        // start reports a crash.
        self.finish_clean_window_close_after(|app| {
            app.remember_all_reading_places();
            let _joined = app.cancel_ocr_and_wait(Duration::from_secs(2));
            // A clean platform close is accepted in the same frame and exits
            // before `Drop` runs, so erase the typed secrets here too (BUG-097).
            app.erase_typed_secrets_for_exit();
        });
    }

    /// Run the close cleanup, then write the clean signal.
    fn finish_clean_window_close_after(&mut self, cleanup: impl FnOnce(&mut Self)) {
        self.finish_clean_window_close_if(cleanup, true);
    }

    /// Run the close cleanup, then write the clean signal only if `clean`.
    fn finish_clean_window_close_if(&mut self, cleanup: impl FnOnce(&mut Self), clean: bool) {
        cleanup(self);
        if clean {
            self.mark_clean_exit();
        }
    }

    /// Open the unsaved-changes prompt for the first dirty tab.
    ///
    /// Returns `false` when every tab is clean, which lets the caller finish
    /// the close without a prompt.
    pub(crate) fn begin_window_close_prompt(&mut self) -> bool {
        // BUG-082: a second close request (Alt+F4 again, the window menu) must
        // not replace the question already on screen. Keep that prompt and
        // close the window after it is resolved.
        if self.pending_close.is_some() {
            self.close_window_after_resolve = true;
            return true;
        }
        let Some(id) = self.dirty_tab_ids().first().copied() else {
            return false;
        };
        self.close_window_after_resolve = true;
        if self.presentation {
            self.presentation = false;
        }
        let title = self.state.tab_title(id).unwrap_or_default();
        self.pending_close = Some(shell::session::PendingClose { id, title });
        true
    }

    /// Ids of every open session with unsaved changes, in tab order.
    fn dirty_tab_ids(&self) -> Vec<TabId> {
        self.sessions
            .iter()
            .filter(|(_, session)| session.is_dirty())
            .map(|(id, _)| *id)
            .collect()
    }

    /// Close a tab immediately, ignoring unsaved changes.
    ///
    /// Used only after the user chose Discard, or after a successful save in
    /// the prompt. Model policy is not consulted, so a discarded dirty tab
    /// actually closes.
    pub(crate) fn force_close_tab(&mut self, id: TabId) -> bool {
        let was_active = self.state.active_tab_id() == Some(id);
        let place = self.reading_place(id);
        match self.state.close_tab(id) {
            Ok(_) => {
                self.remember_reading_place(place);
                self.forget_tab_state(id);
                self.status = format!("Closed tab {id}");
                self.restore_scroll_from_active();
                if was_active {
                    // The document that was showing is gone, so the comment
                    // window, drafts and find results that name it go too.
                    self.clear_document_ui_state();
                }
                self.shell_document = self.state.active_tab_id();
                self.refresh_renderer_for_active_tab();
                true
            }
            Err(error) => {
                self.fail(error.to_string());
                false
            }
        }
    }

    /// The file of a tab and the page, counted from one, it shows.
    fn reading_place(&self, id: TabId) -> Option<(PathBuf, usize)> {
        let tab = self.state.tab(id)?;
        Some((tab.path()?.to_owned(), tab.current_page().saturating_add(1)))
    }

    /// Keep the page for the recent list on Home (BUG-177).
    ///
    /// Called when a document or the window closes, not while reading, so
    /// scrolling never writes to the disk.
    fn remember_reading_place(&mut self, place: Option<(PathBuf, usize)>) {
        if let Some((path, page)) = place {
            self.library.set_last_page(&path, page);
        }
    }

    /// [`Self::remember_reading_place`] for every open document.
    fn remember_all_reading_places(&mut self) {
        let ids: Vec<TabId> = self.state.tabs().map(|tab| tab.id()).collect();
        for id in ids {
            self.remember_reading_place(self.reading_place(id));
        }
    }

    /// Drop session, permission and dialog state owned by a closed tab.
    pub(super) fn forget_tab_state(&mut self, id: TabId) {
        self.sessions.remove(&id);
        self.read_only_tabs.remove(&id);
        if self
            .pending_close
            .as_ref()
            .is_some_and(|close| close.id == id)
        {
            self.pending_close = None;
        }
        if self
            .save_conflict
            .as_ref()
            .is_some_and(|conflict| conflict.id == id)
        {
            self.save_conflict = None;
        }
        self.refresh_annotations();
        self.refresh_forms();
        // The tab that is active now may have a different outline, so the
        // bookmark panel is rebuilt for it (BUG-039 close path).
        self.refresh_bookmarks();
    }

    /// Make the tab with the given id active, if it exists.
    ///
    /// The outgoing tab's scroll position is saved on its own state before the
    /// switch and the incoming tab's position is restored afterwards.
    pub fn activate_tab(&mut self, id: TabId) {
        self.save_scroll_to_active();
        match self.state.activate_tab(id) {
            Ok(()) => {
                self.on_active_tab_changed();
                self.status = format!("Activated tab {id}");
            }
            Err(error) => {
                self.restore_scroll_from_active();
                self.fail(error.to_string());
            }
        }
    }

    /// Activate the next tab with wraparound (the `Ctrl+Tab` action).
    ///
    /// Returns `false` with a status message when no tab is active.
    pub fn activate_next_tab(&mut self) -> bool {
        self.save_scroll_to_active();
        match self.state.activate_next() {
            Ok(id) => {
                self.on_active_tab_changed();
                self.status = format!("Activated tab {id}");
                true
            }
            Err(error) => {
                self.restore_scroll_from_active();
                self.fail(error.to_string());
                false
            }
        }
    }

    /// Activate the previous tab with wraparound (the `Ctrl+Shift+Tab` action).
    ///
    /// Returns `false` with a status message when no tab is active.
    pub fn activate_previous_tab(&mut self) -> bool {
        self.save_scroll_to_active();
        match self.state.activate_previous() {
            Ok(id) => {
                self.on_active_tab_changed();
                self.status = format!("Activated tab {id}");
                true
            }
            Err(error) => {
                self.restore_scroll_from_active();
                self.fail(error.to_string());
                false
            }
        }
    }

    /// Open a document path, focusing an existing tab when the path is already
    /// open (the model's duplicate-path rule).
    ///
    /// A newly opened document starts with empty find, selection, and thumbnail state;
    /// a reused one simply restores its saved view and becomes active.
    pub fn open_document(&mut self, path: &Path) -> OpenOutcome {
        self.save_scroll_to_active();
        // Untitled tabs and design previews have no readable file behind them;
        // they keep the model-only path so tests and the welcome canvas work.
        if !path.is_file() {
            return self.open_document_without_session(path);
        }
        self.open_document_session(path, None)
    }

    /// Open a path without a document session (the pre-session behaviour).
    ///
    /// Only used for paths that are not readable files, where a session cannot
    /// exist; real documents always go through [`Self::open_document_session`].
    fn open_document_without_session(&mut self, path: &Path) -> OpenOutcome {
        let outcome = self.state.open_document(path);
        match outcome {
            OpenOutcome::Opened { id } => {
                self.finish_new_tab(id);
                self.refresh_renderer_for_active_tab();
                let title = self.state.tab_title(id).unwrap_or_default();
                self.library.record_open(path, &title, 0);
                let name = crate::tabs::display_name_from_path(path);
                self.set_open_success_status(&name);
            }
            OpenOutcome::Focused { id } => {
                self.on_active_tab_changed();
                let title = self.state.tab_title(id).unwrap_or_default();
                self.library.record_open(path, &title, 0);
                self.set_status_unless_banner(format!("Focused existing tab {id}"));
            }
            OpenOutcome::PasswordRequired { .. } | OpenOutcome::Failed { .. } => {}
        }
        outcome
    }

    /// Open a user-supplied path string, from the toolbar dialog or a drop.
    ///
    /// Rejects empty input, surrounding quotes, control characters and
    /// non-PDF extensions before touching state, so a hostile clipboard or drop
    /// payload cannot reach the document loader. Returns `true` when the tab
    /// opened or an existing tab for the same path was focused.
    pub fn open_path_text(&mut self, raw: &str) -> bool {
        let trimmed = raw.trim().trim_matches('"');
        if trimmed.is_empty() {
            self.show_error(ErrorKind::OpenFailed, "Choose a PDF file to open.");
            return false;
        }
        if trimmed.chars().any(char::is_control) {
            self.show_error(
                ErrorKind::OpenFailed,
                "That path contains invalid characters.",
            );
            return false;
        }
        let path = Path::new(trimmed);
        if !Self::is_pdf_path(path) {
            self.show_error(
                ErrorKind::OpenFailed,
                format!("{} is not a PDF file.", path.display()),
            );
            return false;
        }
        if !path.is_file() {
            self.show_error(
                ErrorKind::OpenFailed,
                format!("{} could not be found.", path.display()),
            );
            return false;
        }
        self.open_document(path);
        true
    }

    /// Open the first path passed on the command line, if any.
    ///
    /// The desktop shortcut and "Open with" both launch the viewer with a path
    /// as the first argument. Flags are skipped, and a bad path reports a status
    /// instead of failing startup. Returns `true` when a tab was opened.
    pub fn open_startup_argument(&mut self, args: impl IntoIterator<Item = String>) -> bool {
        let mut opened = false;
        for argument in args {
            if argument.starts_with('-') {
                continue;
            }
            if self.open_path_text(&argument) {
                opened = true;
            }
        }
        opened
    }

    /// Whether a path carries a `.pdf` extension (case-insensitive).
    #[must_use]
    pub fn is_pdf_path(path: &Path) -> bool {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
    }

    /// Open every PDF in a dropped-file batch; returns how many were opened.
    ///
    /// Non-PDF drops are ignored; a batch with no PDFs reports it instead of
    /// silently doing nothing.
    pub fn open_dropped(&mut self, paths: &[PathBuf]) -> usize {
        let mut opened = 0usize;
        let mut pdfs = 0usize;
        for path in paths {
            if !Self::is_pdf_path(path) {
                continue;
            }
            pdfs += 1;
            let text = path.to_string_lossy();
            if self.open_path_text(text.as_ref()) {
                opened += 1;
            }
        }
        if opened > 0 {
            self.status = format!("Opened {opened} dropped file(s)");
        } else if pdfs == 0 && !paths.is_empty() {
            self.status = "Dropped files are not PDFs".to_owned();
            self.note_failure(FailureEvent::OpenFailed);
        }
        opened
    }

    /// Close every tab except the active one, consulting the configured
    /// [`UiClosePolicy`] for each candidate tab.
    ///
    /// This applies the same unsaved-change rule as the tab-strip close button
    /// and `Ctrl+W`: with [`UiClosePolicy::RequireClean`] a dirty tab is kept
    /// open; with [`UiClosePolicy::DiscardDirty`] it is closed. Returns a typed
    /// report of the ids that were closed and the ids the policy kept, so a
    /// caller can see exactly what happened without parsing the status string.
    pub fn close_other_tabs(&mut self) -> crate::CloseOthersOutcome {
        let policy = self.close_policy;
        let outcome = self
            .state
            .close_other_tabs_with_policy(|tab| policy.decide(tab));
        // The active tab keeps showing, but every closed tab's session, dialog,
        // permission and read-only state must be dropped with it.
        for id in &outcome.closed {
            self.forget_tab_state(*id);
        }
        let kept = outcome.kept.len();
        self.status = if kept == 0 {
            format!("Closed {} other tab(s)", outcome.closed.len())
        } else {
            format!(
                "Closed {} other tab(s); kept {} with unsaved changes",
                outcome.closed.len(),
                kept
            )
        };
        outcome
    }

    /// Move a tab to a new position in the strip. Returns `false` on a bad id
    /// or index, with the reason in [`Self::status`].
    pub fn reorder_tab(&mut self, id: TabId, new_index: usize) -> bool {
        match self.state.reorder_tab(id, new_index) {
            Ok(()) => {
                self.status = format!("Moved tab {id} to position {}", new_index + 1);
                true
            }
            Err(error) => {
                self.fail(error.to_string());
                false
            }
        }
    }

    /// A headless snapshot of the tab strip: `(id, label, is_active)` triples in
    /// insertion order.
    ///
    /// The real `egui` tab strip renders from this same data, so the labels,
    /// order, and active highlight can be asserted without opening a window.
    pub fn tab_strip_snapshot(&self) -> Vec<(TabId, String, bool)> {
        self.state
            .tabs()
            .map(|tab| {
                let id = tab.id();
                (id, tab.title(), self.state.active_tab_id() == Some(id))
            })
            .collect()
    }

    /// Select the unsaved-change policy used by tab-close actions.
    pub fn set_close_policy(&mut self, policy: UiClosePolicy) {
        self.close_policy = policy;
    }

    /// The unsaved-change policy currently used by tab-close actions.
    pub fn close_policy(&self) -> UiClosePolicy {
        self.close_policy
    }

    /// The live canvas scroll offset of the active view.
    pub fn scroll_offset(&self) -> CanvasPoint {
        CanvasPoint::new(self.scroll_x, self.scroll_y)
    }

    /// Persist the live scroll offset onto the active tab before a switch.
    fn save_scroll_to_active(&mut self) {
        if let Some(tab) = self.state.active_tab_mut() {
            tab.set_scroll_offset(CanvasPoint::new(self.scroll_x, self.scroll_y));
        }
    }

    /// Load the active tab's saved scroll offset into the live canvas view.
    fn restore_scroll_from_active(&mut self) {
        if let Some(tab) = self.state.active_tab() {
            let offset = tab.scroll_offset();
            self.scroll_x = offset.x;
            self.scroll_y = offset.y;
        } else {
            self.scroll_x = 0.0;
            self.scroll_y = 0.0;
        }
    }

    /// Drop every piece of shell state that belongs to the document that was
    /// showing before the active document changed.
    ///
    /// Object numbers, page indices and text drafts repeat across files, so a
    /// tab switch, an open and a close all have to clear the same set: the
    /// comment thread window and selection, an in-flight comment drag, reply and
    /// edit text, the note draft and armed note tool, the edit-tool selection
    /// and drafts, the Place signature card, the document-scoped authoring cards
    /// (Sign, Redact, Organize, Protect, Export, Print and Document properties),
    /// and the find results. A card that would act on the next file or show the
    /// old file's name is closed or has its per-document fields dropped
    /// (BUG-059).
    ///
    /// Call this only when the active tab id really changes (or a new document
    /// replaces the old one). Re-activating the tab that is already active, or
    /// closing a background tab, must keep its text, selection, Find results,
    /// drafts and open cards.
    fn clear_document_ui_state(&mut self) {
        // Leaving and returning before the next poll must not revive a request.
        self.pending_assistant_question = None;
        self.clear_comment_for_document_change();
        self.reset_place_signature_card();
        self.reset_signing_card_for_document_change();
        self.reset_redact_card_for_document_change();
        self.reset_organize_card_for_document_change();
        self.reset_protect_card_for_document_change();
        self.reset_export_card_for_document_change();
        self.reset_print_panel_for_document_change();
        self.reset_document_properties_for_document_change();
        self.edit.reset_document();
        // "Selected N characters" describes the document that was showing. It
        // must not survive into the next file (BUG-055); a caller that has
        // something to say about the new document overwrites this.
        if self.status.starts_with("Selected ") && self.status.ends_with(" characters") {
            self.status.clear();
        }
        self.text_pages.clear();
        self.pending_text_pages.clear();
        // `set_pages` recomputes and therefore drops every match. The query
        // text itself lives in `find_query` and is re-applied when Find opens,
        // so reopening the bar shows the old query's results for the active
        // file (BUG-043).
        self.find.set_pages(Vec::new());
        if !self.find_open {
            self.find.set_query("");
        }
        // The cleared text must be re-extracted on the next canvas frame. The
        // renderer reloads only when its key changes, and a no-op reload is a
        // legitimate early return, so the bound state is marked stale; the next
        // refresh consumes the flag. `None` cannot be the marker because a tab
        // without a path (or no tab at all) legitimately has no renderer key.
        #[cfg(feature = "pdfium")]
        {
            self.renderer_stale = true;
        }
    }

    /// Restore per-tab view state and drop navigation requests aimed at the
    /// tab that was just left.
    fn on_active_tab_changed(&mut self) {
        self.restore_scroll_from_active();
        self.pending_scroll = false;
        self.pending_page_scroll = None;
        // Only a real document change clears the document-scoped state.
        // Re-activating the tab that is already active (a click on the active
        // tab, opening a file that is already open, Ctrl+Tab with one tab) must
        // keep its text, selection, Find results and drafts.
        let active = self.state.active_tab_id();
        if self.shell_document != active {
            self.clear_document_ui_state();
            self.shell_document = active;
        }
        self.assistant_chat.sync_document(active);
        self.refresh_renderer_for_active_tab();
        self.refresh_annotations();
        self.refresh_forms();
        self.refresh_bookmarks();
    }

    /// Bind the PDFium renderer to the active tab's document.
    ///
    /// Rasters and GPU textures are keyed by page, scale and rotation only, so
    /// they are invalidated whenever the document changes. Documents without text have no
    /// path: they use the built-in design preview and release the renderer.
    #[cfg(feature = "pdfium")]
    fn refresh_renderer_for_active_tab(&mut self) {
        let id = self.state.active_tab_id();
        let path = self
            .state
            .active_tab()
            .and_then(|tab| tab.path())
            .map(Path::to_path_buf);
        // Edits, undo and redo change the session bytes without changing the
        // path, so the revision is part of the cache key. The tab id is part of
        // it too: two tabs without a path at the same revision are different
        // documents. A `None` key means no document is bound (a path-less tab or
        // no tab), which is a real state, so invalidation uses `renderer_stale`
        // instead of that sentinel.
        let key = id.map(|id| {
            (
                id,
                path.clone(),
                self.sessions
                    .get(&id)
                    .map_or(0, DocumentSession::revision_count),
            )
        });
        if !self.renderer_stale && self.renderer_key == key {
            return;
        }
        self.renderer_stale = false;
        self.renderer_key = key;
        self.raster_cancel.cancel();
        self.raster_cancel = CancellationToken::new();
        self.raster_cache.invalidate_all();
        self.textures.clear();
        self.pdfium_renderer = None;
        // Nothing measured or extracted from the previous document may survive
        // a rebind. A path-less tab (or no tab) renders no page at all, so the
        // sizes, text and find pages are dropped here, before the early return
        // in the no-document arm below. The current match is remembered so a
        // plain reload of the same text does not jump to the first result
        // (BUG-054).
        let previous_match = self.find.current_identity();
        self.page_sizes.clear();
        self.text_pages.clear();
        self.pending_text_pages.clear();
        self.find.set_pages(Vec::new());
        // The snapshot above has no current match; hand the identity captured
        // before it to the incremental loader so a match on a page that is
        // extracted later is restored too (BUG-054).
        self.find.remember_for_reload(previous_match);
        self.thumbs.reset(0);
        self.thumb_textures.clear();
        self.selection.clear();
        let loaded = match id.and_then(|id| self.sessions.get(&id)) {
            // Render the session's current bytes so a saved or undone edit is
            // what the canvas shows.
            Some(session) => PdfiumRenderer::from_bytes(session.bytes().to_vec()),
            None => match path {
                Some(path) => PdfiumRenderer::from_file(&path),
                None => return,
            },
        };
        match loaded {
            Ok(renderer) => {
                let count = Renderer::page_count(&renderer).unwrap_or(0);
                self.page_sizes.clear();
                for page in 0..count {
                    match renderer.page_size(PageIndex::new(page)) {
                        Ok(size) => self
                            .page_sizes
                            .push(PageSize::new(size.width_pt, size.height_pt)),
                        Err(error) => {
                            self.show_error(
                                ErrorKind::PdfEngineFailed,
                                format!("Could not read the size of page {}: {error}", page + 1),
                            );
                            break;
                        }
                    }
                }
                self.pdfium_renderer = Some(renderer);
                self.render_generation = self.render_generation.wrapping_add(1);
                if let Some(tab) = self.state.active_tab_mut() {
                    tab.set_page_count(count);
                }
                self.text_pages.clear();
                self.pending_text_pages.clear();
                // Bound the work done while the document opens: a small
                // document is fully searchable immediately, a large one fills
                // its text a couple of pages per frame.
                let eager = count.min(EAGER_TEXT_PAGES);
                let mut unreadable = 0;
                for page in 0..eager {
                    match self.extract_text_page(page) {
                        Some(text) => self.text_pages.push(text),
                        None => unreadable += 1,
                    }
                }
                for page in eager..count {
                    self.pending_text_pages.push_back(page);
                }
                let pages = self.find_pages_from(0);
                self.find.set_pages_keeping_current(pages);
                self.find
                    .set_progress(self.pending_text_pages.len(), unreadable);
                self.thumbs.reset(count);
                self.selection.clear();
                self.thumb_textures.clear();
            }
            Err(error) => {
                // Passwords are resolved by `DocumentSession` before these
                // bytes reach PDFium, so any failure here is a backend error.
                self.show_error(
                    ErrorKind::PdfEngineFailed,
                    format!("Could not open this PDF: {error}"),
                );
            }
        }
    }

    /// Force the canvas to rebuild from the active session's current bytes.
    ///
    /// The explicit stale flag defeats the cache-key early return even when the
    /// tab, path and revision are unchanged, and the reload drops the raster
    /// cache and every GPU texture the canvas holds.
    #[cfg(feature = "pdfium")]
    pub(crate) fn force_canvas_reload(&mut self) {
        self.renderer_stale = true;
        self.refresh_renderer_for_active_tab();
    }

    /// Without PDFium the canvas has no document renderer to reload.
    #[cfg(not(feature = "pdfium"))]
    pub(crate) fn force_canvas_reload(&mut self) {}

    /// No-op without the `pdfium` feature.
    #[cfg(not(feature = "pdfium"))]
    fn refresh_renderer_for_active_tab(&mut self) {}

    /// Drop per-document raster state and cancel outstanding work.
    ///
    /// Rasters are keyed by page index, scale and rotation, not by document, so
    /// the cache must be cleared whenever the active document changes or a tab
    /// closes; otherwise the next document could display another document's
    /// page pixels. The cancellation token is cancelled first so any render in
    /// flight for the old document stops.
    #[cfg(feature = "pdfium")]
    #[allow(dead_code)]
    fn reset_raster_state(&mut self) {
        self.raster_cancel.cancel();
        self.raster_cancel = CancellationToken::new();
        self.raster_cache.invalidate_all();
        self.textures.clear();
    }

    /// No-op without the `pdfium` feature, which has no raster state.
    #[cfg(not(feature = "pdfium"))]
    #[allow(dead_code)]
    fn reset_raster_state(&mut self) {}

    /// Increase the active tab's custom zoom by one `ZOOM_STEP`.
    pub fn zoom_in(&mut self) {
        self.adjust_zoom(ZOOM_STEP, "Zoom in");
    }

    /// Decrease the active tab's custom zoom by one `ZOOM_STEP`.
    pub fn zoom_out(&mut self) {
        self.adjust_zoom(-ZOOM_STEP, "Zoom out");
    }

    /// Rotate the active tab 90 degrees clockwise.
    pub fn rotate_clockwise(&mut self) {
        match self.state.rotate_clockwise() {
            Ok(rotation) => self.status = format!("Rotated to {} degrees", rotation.degrees()),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Rotate the active tab 90 degrees counterclockwise.
    pub fn rotate_counterclockwise(&mut self) {
        match self.state.rotate_counterclockwise() {
            Ok(rotation) => self.status = format!("Rotated to {} degrees", rotation.degrees()),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Reset the active tab's view rotation to zero.
    pub fn reset_rotation(&mut self) {
        match self.state.reset_rotation() {
            Ok(rotation) => {
                self.status = format!("Rotation reset to {} degrees", rotation.degrees())
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Fit the whole (rotated) page in the viewport.
    pub fn fit_page(&mut self) {
        match self.state.fit_page() {
            Ok(()) => self.status = format!("Page display: {}", Zoom::FitPage),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Fit the width of the (rotated) page to the viewport.
    pub fn fit_width(&mut self) {
        match self.state.fit_width() {
            Ok(()) => self.status = format!("Page display: {}", Zoom::FitWidth),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Show the active page at 100% actual size.
    pub fn actual_size(&mut self) {
        match self.state.actual_size() {
            Ok(()) => self.status = format!("Page display: {}", Zoom::custom(DEFAULT_ZOOM)),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Dispatch a typed [`ViewCommand`] to the matching action.
    ///
    /// Both the toolbar and keyboard paths funnel through this method, so every
    /// command has one implementation and status message. Rotation and display
    /// commands are window-free and never block on I/O.
    pub fn apply_view_command(&mut self, command: ViewCommand) {
        match command {
            ViewCommand::RotateClockwise => self.rotate_clockwise(),
            ViewCommand::RotateCounterclockwise => self.rotate_counterclockwise(),
            ViewCommand::ResetRotation => self.reset_rotation(),
            ViewCommand::FitPage => self.fit_page(),
            ViewCommand::FitWidth => self.fit_width(),
            ViewCommand::ActualSize => self.actual_size(),
            ViewCommand::ZoomIn => self.zoom_in(),
            ViewCommand::ZoomOut => self.zoom_out(),
        }
    }

    /// Select the interaction tool used on the canvas.
    ///
    /// A tool change disarms the comment tool and the Place signature card and
    /// drops any comment drag or selection, so a crosshair cannot outlive the
    /// Comment mode.
    pub fn select_tool(&mut self, tool: Toolset) {
        self.state.select_tool(tool);
        self.clear_comment_interaction();
        self.clear_signature_placement();
        self.status = format!("Tool: {}", tool.label());
    }

    /// Clear the current text selection (bound to Escape).
    ///
    /// Escape also disarms the comment tool and the Place signature card and
    /// drops any comment drag or selection, including the thread popup.
    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.clear_comment_interaction();
        self.clear_signature_placement();
        self.status = "Selection cleared".to_string();
    }

    /// Copy text of the current selection.
    ///
    /// Real page text is not wired into the shell yet, so the selection model
    /// is empty and this returns an empty string instead of invented content.
    pub fn selected_text(&self) -> String {
        self.selection.selected_text(&self.text_pages)
    }

    /// Show the find bar (bound to Ctrl+F).
    ///
    /// The stored query is re-run against the active document's pages, so
    /// reopening Find after closing it shows the old query's results again for
    /// the file that is showing now (BUG-043).
    pub fn open_find(&mut self) {
        self.find_open = true;
        self.find_focus = true;
        self.find.set_query(&self.find_query);
        self.status = "Find".to_string();
    }

    /// Hide the find bar (bound to Escape while it is open).
    ///
    /// Closing Find removes the canvas highlights and the result list. The
    /// query text stays in `find_query`, so the next Ctrl+F re-runs it
    /// against the active file.
    pub fn close_find(&mut self) {
        self.find_open = false;
        self.find_focus = false;
        self.find.set_query("");
    }

    /// Whether the find bar is currently visible.
    pub fn is_find_open(&self) -> bool {
        self.find_open
    }

    /// Borrow the find state for introspection.
    pub fn find_state(&self) -> &FindState {
        &self.find
    }

    /// Set the find query from the UI and recompute matches.
    pub fn set_find_query(&mut self, query: &str) {
        self.find_query = query.to_string();
        self.find.set_query(query);
    }

    /// Apply the checkbox options to the find model and recompute.
    pub fn set_find_options(&mut self, case_sensitive: bool, whole_word: bool) {
        self.find_case = case_sensitive;
        self.find_word = whole_word;
        self.find
            .set_options(FindOptions::new(case_sensitive).with_whole_word(whole_word));
    }

    /// Move to the next match and request a scroll on the next canvas frame.
    pub fn find_next(&mut self) {
        if self.state.active_tab().is_none() {
            self.status = "Open a document to search".to_owned();
            self.note_failure(crate::app_log::FailureEvent::SearchFailed);
            return;
        }
        self.find.next_match();
        self.pending_scroll = true;
        self.status = self.find.match_summary();
    }

    /// Move to the previous match and request a scroll on the next canvas frame.
    pub fn find_previous(&mut self) {
        if self.state.active_tab().is_none() {
            self.status = "Open a document to search".to_owned();
            self.note_failure(crate::app_log::FailureEvent::SearchFailed);
            return;
        }
        self.find.previous_match();
        self.pending_scroll = true;
        self.status = self.find.match_summary();
    }

    /// Change the active tab's view mode.
    pub fn set_view_mode(&mut self, mode: ViewMode) {
        match self.state.set_view_mode(mode) {
            Ok(()) => self.status = format!("View mode: {}", mode.label()),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Split the canvas into two panes, or return to one pane.
    pub fn set_split(&mut self, choice: SplitChoice) {
        let scroll = CanvasPoint::new(self.scroll_x, self.scroll_y);
        let direction = match choice {
            SplitChoice::Off => {
                self.split = None;
                self.status = "Single pane".to_owned();
                return;
            }
            SplitChoice::SideBySide => SplitDirection::Vertical,
            SplitChoice::Stacked => SplitDirection::Horizontal,
        };
        match SplitView::new(direction, scroll) {
            Some(view) => {
                self.split = Some(view);
                self.status = format!("Split view: {}", choice.label());
            }
            None => self.status = "The window is too small for two panes".to_owned(),
        }
    }

    /// Whether the canvas is currently split into two panes.
    #[must_use]
    pub fn is_split(&self) -> bool {
        self.split.is_some()
    }

    /// The selected split choice, for the bottom-bar picker.
    #[must_use]
    pub(crate) fn split_choice(&self) -> SplitChoice {
        match self.split.map(|view| view.layout.direction) {
            None => SplitChoice::Off,
            Some(SplitDirection::Vertical) => SplitChoice::SideBySide,
            Some(SplitDirection::Horizontal) => SplitChoice::Stacked,
        }
    }

    /// Borrow the window-free thumbnail pane state for introspection.
    pub fn thumbnail_state(&self) -> &ThumbnailPaneState {
        &self.thumbs
    }

    /// Select a thumbnail: mark its page active and scroll the canvas to it.
    ///
    /// This is the click handler for the thumbnail side panel. It returns `true`
    /// when a valid page was selected and `false` for an out-of-range click.
    pub fn select_thumbnail_page(&mut self, page: usize) -> bool {
        if self.thumbs.select_page(page).is_none() {
            return false;
        }
        if let Some(tab) = self.state.active_tab_mut() {
            tab.set_current_page(page);
        }
        self.pending_page_scroll = Some(page);
        self.thumb_follow_active = true;
        self.page_box = (page + 1).to_string();
        self.status = format!("Page {} of {}", page + 1, self.thumbs.page_count());
        true
    }

    /// Update the active thumbnail page from the current canvas scroll offset.
    ///
    /// The canvas calls this every frame; it is exposed so the follow behavior
    /// is testable without a window. Returns `true` when the active page changed.
    pub fn sync_active_page_from_canvas(&mut self, layout: &CanvasLayout) -> bool {
        let active = active_page_from_canvas_scroll(layout, self.scroll_y);
        if self.thumbs.set_active_page(active) {
            self.thumb_follow_active = true;
            self.page_box = (active + 1).to_string();
            // Page position is per-tab view state, so scrolling a document and
            // then switching away and back returns to the same page.
            if let Some(tab) = self.state.active_tab_mut() {
                tab.set_current_page(active);
            }
            true
        } else {
            false
        }
    }

    /// Apply a relative change to the active tab's custom zoom.
    fn adjust_zoom(&mut self, delta: f32, action: &str) {
        let new_zoom = match self.state.active_tab() {
            Some(tab) => {
                let current = tab.zoom().scale().unwrap_or(DEFAULT_ZOOM);
                Zoom::custom(current + delta)
            }
            None => {
                self.fail("No active tab to zoom".to_string());
                return;
            }
        };
        match self.state.set_zoom(new_zoom) {
            Ok(()) => self.status = format!("{action}: {new_zoom}"),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Apply keyboard shortcuts for the main find, copy, and view commands.
    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        // BUG-082: while a question is open it owns every key first. Its own
        // Escape/Enter run here; no shortcut below may act on the document.
        if self.handle_modal_keys(ctx) {
            return;
        }
        // Plain letter keys select a canvas tool, but only when no text field
        // or dialog has keyboard focus.
        let text_focus = ctx.wants_keyboard_input();
        let (
            open,
            tool,
            next_tab,
            prev_tab,
            close,
            view_command,
            escape,
            open_find,
            next,
            prev,
            copy,
            save,
            save_as,
            undo,
            redo,
            print,
            assistant_panel,
            help,
            app_log,
        ) = ctx.input(|input| {
            // Each key counts with the modifiers of its own press, not with the
            // ones held when the frame is drawn (BUG-226). `command` is the
            // Command key on macOS and Ctrl elsewhere.
            let chord = |key: Key, wanted: fn(bool, bool) -> bool| {
                keyboard::presses(input, key)
                    .any(|held| wanted(held.ctrl || held.command, held.shift))
            };
            // Rotation, fit modes, and zoom are resolved through the shared
            // shortcut map, so the toolbar and keyboard paths cannot drift.
            let view_command = [
                Key::R,
                Key::Num0,
                Key::Num1,
                Key::Num2,
                Key::Equals,
                Key::Minus,
            ]
            .into_iter()
            .find_map(|key| {
                let held = keyboard::presses(input, key).next()?;
                map_shortcut(
                    native_shortcut_key(key)?,
                    ShortcutModifiers {
                        ctrl: held.ctrl || held.command,
                        shift: held.shift,
                        alt: held.alt,
                    },
                )
            });
            // Pane commands use Ctrl+Shift and are resolved through the
            // shared map so the toolbar and keyboard paths cannot drift.
            let tool = if text_focus {
                None
            } else {
                [
                    (Key::V, Toolset::Select),
                    (Key::T, Toolset::TextSelection),
                    (Key::H, Toolset::Hand),
                    (Key::Y, Toolset::Highlight),
                    (Key::F, Toolset::FormFill),
                    (Key::M, Toolset::Measure),
                ]
                .into_iter()
                .find(|(key, _)| keyboard::presses(input, *key).any(|held| held.is_none()))
                .map(|(_, tool)| tool)
            };
            (
                chord(Key::N, |ctrl, _| ctrl) || chord(Key::O, |ctrl, _| ctrl),
                tool,
                chord(Key::Tab, |ctrl, shift| ctrl && !shift),
                chord(Key::Tab, |ctrl, shift| ctrl && shift),
                chord(Key::W, |ctrl, shift| ctrl && !shift),
                view_command,
                input.key_pressed(Key::Escape),
                chord(Key::F, |ctrl, _| ctrl),
                chord(Key::F3, |_, shift| !shift),
                chord(Key::F3, |_, shift| shift),
                copy_requested(&input.events, chord(Key::C, |ctrl, _| ctrl), text_focus),
                chord(Key::S, |ctrl, shift| ctrl && !shift),
                chord(Key::S, |ctrl, shift| ctrl && shift),
                chord(Key::Z, |ctrl, shift| ctrl && !shift),
                chord(Key::Y, |ctrl, _| ctrl) || chord(Key::Z, |ctrl, shift| ctrl && shift),
                chord(Key::P, |ctrl, _| ctrl),
                chord(Key::A, |ctrl, shift| ctrl && shift),
                chord(Key::F1, |ctrl, shift| !ctrl && !shift),
                chord(Key::L, |ctrl, shift| ctrl && shift),
            )
        });

        if open {
            self.dispatch(AppCommand::OpenDialog, Some(ctx));
        }
        if let Some(tool) = tool {
            self.dispatch(AppCommand::SelectTool(tool), Some(ctx));
        }
        if next_tab {
            self.dispatch(AppCommand::ActivateNextTab, Some(ctx));
        }
        if prev_tab {
            self.dispatch(AppCommand::ActivatePreviousTab, Some(ctx));
        }
        if close {
            self.dispatch(AppCommand::CloseActiveTab, Some(ctx));
        }
        if save {
            self.dispatch(AppCommand::Save, Some(ctx));
        }
        if save_as {
            self.dispatch(AppCommand::SaveAs, Some(ctx));
        }
        if undo {
            self.dispatch(AppCommand::Undo, Some(ctx));
        }
        if redo {
            self.dispatch(AppCommand::Redo, Some(ctx));
        }
        if print {
            self.dispatch(AppCommand::Print, Some(ctx));
        }
        if assistant_panel {
            self.dispatch(AppCommand::AiAssistant, Some(ctx));
        }
        // F1 is a global help key: text fields do not consume it, so a dialog
        // with a focused field still opens Help instead of swallowing the key.
        if help {
            self.dispatch(AppCommand::OpenHelp, Some(ctx));
        }
        if app_log {
            self.dispatch(AppCommand::OpenAppLog, Some(ctx));
        }
        if let Some(command) = view_command {
            let command = match command {
                ViewCommand::RotateClockwise => AppCommand::RotateClockwise,
                ViewCommand::RotateCounterclockwise => AppCommand::RotateCounterclockwise,
                ViewCommand::ResetRotation => AppCommand::ResetRotation,
                ViewCommand::FitPage => AppCommand::FitPage,
                ViewCommand::FitWidth => AppCommand::FitWidth,
                ViewCommand::ActualSize => AppCommand::ActualSize,
                ViewCommand::ZoomIn => AppCommand::ZoomIn,
                ViewCommand::ZoomOut => AppCommand::ZoomOut,
            };
            self.dispatch(command, Some(ctx));
        }
        if open_find {
            self.dispatch(AppCommand::OpenFind, Some(ctx));
        }
        if next {
            self.dispatch(AppCommand::FindNext, Some(ctx));
        }
        if prev {
            self.dispatch(AppCommand::FindPrevious, Some(ctx));
        }
        if copy {
            self.dispatch(AppCommand::CopySelection, Some(ctx));
        }
        // BUG-083: record Escape ownership before CloseFind/AssistantStop change
        // the state below, so the Protect card drawn later in this frame cannot
        // also act on the same press. The unsaved-changes prompt is drawn after
        // the card, and the password prompt is handled below.
        // BUG-125: a focused form text editor now consumes Escape itself, like
        // the checkbox/choice/radio widgets, so it is not part of this
        // predicate: by the time the card runs the key is already gone and the
        // card cannot close. The annotation thread popup and any egui popup
        // (the bottom-bar More menu and the title-bar Settings menu are
        // Popups) still read Escape without consuming it, so they are recorded
        // here.
        let escape_claimed = escape
            && (self.find_open
                || self.assistant_chat.is_thinking()
                || self.password_prompt_open()
                || self.pending_close.is_some()
                || self.comments.popup_open
                || egui::Popup::is_any_open(ctx));
        self.protect.note_escape_claimed(escape_claimed);
        // Escape in the password prompt only cancels the prompt (BUG-065).
        if escape && !self.password_prompt_open() {
            if self.assistant_chat.is_thinking() {
                self.dispatch(AppCommand::AssistantStop, Some(ctx));
            } else {
                let command = if self.find_open {
                    AppCommand::CloseFind
                } else if !text_focus
                    && self.open_error_banner.is_some()
                    && !self.protect.open
                    && self.pending_close.is_none()
                {
                    // The banner is the closest surface only when no dialog,
                    // prompt, Find, assistant turn or Protect card owns Escape.
                    AppCommand::DismissOpenError
                } else {
                    AppCommand::ClearSelection
                };
                self.dispatch(command, Some(ctx));
            }
        }
    }
}

/// Whether this frame asks to copy the document selection.
///
/// `egui-winit` translates the platform copy chord into [`egui::Event::Copy`]
/// and deliberately drops the `C` key event, so the viewer must listen for the
/// clipboard event. The key check keeps synthetic input (and platforms that
/// report the chord as a key) working. A focused text field owns copy itself;
/// its selection must win over the canvas selection.
fn copy_requested(events: &[egui::Event], ctrl_c: bool, text_focus: bool) -> bool {
    !text_focus
        && (ctrl_c
            || events
                .iter()
                .any(|event| matches!(event, egui::Event::Copy)))
}

/// Finish the window close after all dirty tabs are resolved.
///
/// eframe 0.33 turns `ViewportCommand::Close` into an app event for the root
/// viewport instead of a platform close, so the window would stay open on the
/// Home screen after the last prompt. At this point every document is saved or
/// explicitly discarded, so terminating the process is the same observable
/// result as a platform close; `WindowEvent::CloseRequested` still takes the
/// normal prompt path. Non-Windows keeps the viewport command as a fallback.
fn request_platform_close(app: &PdfxiApp, ctx: &egui::Context, _frame: &eframe::Frame) {
    #[cfg(windows)]
    {
        // No later frame runs after `process::exit`, so clear egui's undo
        // history now. The Protect card tracks its three field ids; the signing
        // password field id is not tracked by the signing state, so dropping
        // the frame's widget memory removes every `TextEditState` undoer,
        // including that field's (BUG-097). The bound secrets were already
        // erased by `resolve_window_close`.
        app.protect.clear_undo_history_now(ctx);
        ctx.memory_mut(|memory| *memory = egui::Memory::default());
        shell::diagnose::exit_after_clean_marker(app, || std::process::exit(0));
    }
    #[cfg(not(windows))]
    {
        // Do not mark clean here. eframe turns this command into a close
        // request that a dirty-tab prompt can cancel; the accepted close calls
        // `finish_clean_window_close`, and `Drop` covers the rest.
        let _ = app;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl PdfxiApp {
    /// Record a typed document-open error for display in the shell.
    pub fn record_open_error(&mut self, error: OpenError) {
        self.open_errors.push(error);
    }

    /// Borrow the typed open errors recorded so far.
    /// Dismiss the open-error banner.
    pub fn dismiss_open_error(&mut self) {
        self.open_error_banner = None;
    }

    /// The message shown in the dismissible open-error banner, if any.
    #[must_use]
    pub fn open_error_banner(&self) -> Option<&str> {
        self.open_error_banner
            .as_ref()
            .and_then(shell::error_banner::ErrorBannerState::summary)
    }

    /// Recent document-open failures, with typed errors and paths.
    pub fn open_errors(&self) -> &[OpenError] {
        &self.open_errors
    }

    /// Forget all recorded open errors.
    pub fn clear_open_errors(&mut self) {
        self.open_errors.clear();
    }
}
/// Translate an `egui` key press into a presentation command.
///
/// Pure so the host keymap is testable without a window. `PageDown`, `Enter`,
/// and the down arrow behave like `Space`; `PageUp` and the up arrow behave like
/// `Left`. Unmapped keys and modifier combinations return `None` so focused
/// widgets keep them.
#[must_use]
pub fn presentation_command_for(
    key: egui::Key,
    modifiers: egui::Modifiers,
) -> Option<PresentationCommand> {
    let navigation = match key {
        egui::Key::Space
        | egui::Key::Enter
        | egui::Key::PageDown
        | egui::Key::ArrowRight
        | egui::Key::ArrowDown => PresentationKey::Space,
        egui::Key::ArrowLeft | egui::Key::ArrowUp | egui::Key::PageUp => PresentationKey::ArrowLeft,
        egui::Key::Home => PresentationKey::Home,
        egui::Key::End => PresentationKey::End,
        egui::Key::Escape => PresentationKey::Escape,
        egui::Key::A => PresentationKey::A,
        _ => return None,
    };
    map_presentation_key(
        navigation,
        crate::presentation::PresentationModifiers {
            ctrl: modifiers.ctrl || modifiers.command,
            shift: modifiers.shift,
            alt: modifiers.alt,
        },
    )
}

impl PdfxiApp {
    /// Draw and drive the full-screen presentation mode.
    ///
    /// Only the slide is drawn, letterboxed on black by
    /// [`PresentationModel::layout`]. `Right`/`Down`/`Space`/`PageDown`/`Enter`
    /// advance, `Left`/`Up`/`PageUp` go back, `Home`/`End` jump to the ends, `A`
    /// toggles auto-advance, and `Escape` leaves the mode and restores the
    /// window decoration.
    fn presentation_update(&mut self, ctx: &egui::Context) {
        if self.presentation_needs_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            self.presentation_needs_fullscreen = false;
            // The window is not at its full-screen size yet; draw next frame.
            ctx.request_repaint();
            return;
        }

        let page_count = self.state.active_tab().map_or(0, |tab| tab.page_count());
        if page_count == 0 {
            self.exit_presentation(ctx);
            return;
        }
        if self.presentation_model.as_ref().map(PresentationModel::len) != Some(page_count) {
            let start = self.state.active_tab().map_or(0, |tab| tab.current_page());
            match Self::presentation_model_at(page_count, start) {
                Some(model) => self.presentation_model = Some(model),
                None => {
                    self.exit_presentation(ctx);
                    return;
                }
            }
        }

        for command in self.presentation_commands(ctx) {
            if self.apply_presentation_command(command, ctx) {
                return;
            }
        }

        let playing = self
            .presentation_model
            .as_ref()
            .is_some_and(|model| model.state() == AdvanceState::Playing);
        if playing {
            let elapsed = ctx.input(|input| input.stable_dt);
            let outcome = self
                .presentation_model
                .as_mut()
                .map(|model| model.tick(elapsed));
            match outcome {
                Some(PresentationOutcome::PageChanged(page)) => self.show_presentation_page(page),
                Some(PresentationOutcome::Finished | PresentationOutcome::Exited) => {
                    self.exit_presentation(ctx);
                    return;
                }
                _ => {}
            }
        }

        self.draw_presentation_slide(ctx);
        ctx.request_repaint();
    }

    /// A presentation over `page_count` slides with `page` selected.
    ///
    /// Returns `None` only for an empty document; callers treat that as "leave
    /// presentation mode".
    fn presentation_model_at(page_count: usize, page: usize) -> Option<PresentationModel> {
        let mut model = PresentationModel::new(page_count).ok()?;
        for _ in 0..page.min(page_count.saturating_sub(1)) {
            let _ = model.command(PresentationCommand::Next);
        }
        Some(model)
    }

    /// Presentation commands triggered by this frame's key presses.
    fn presentation_commands(&self, ctx: &egui::Context) -> Vec<PresentationCommand> {
        // Navigation keys are listed once each; a key that is not pressed is
        // skipped, so several keys in one frame queue several commands.
        const KEYS: [egui::Key; 12] = [
            egui::Key::Space,
            egui::Key::Enter,
            egui::Key::PageDown,
            egui::Key::ArrowRight,
            egui::Key::ArrowDown,
            egui::Key::PageUp,
            egui::Key::ArrowLeft,
            egui::Key::ArrowUp,
            egui::Key::Home,
            egui::Key::End,
            egui::Key::Escape,
            egui::Key::A,
        ];
        ctx.input(|input| {
            KEYS.iter()
                .filter_map(|key| {
                    let held = keyboard::presses(input, *key).next()?;
                    presentation_command_for(*key, held)
                })
                .collect()
        })
    }

    /// Apply one presentation command; returns `true` when the mode exited.
    fn apply_presentation_command(
        &mut self,
        command: PresentationCommand,
        ctx: &egui::Context,
    ) -> bool {
        let Some(model) = self.presentation_model.as_mut() else {
            if command == PresentationCommand::Exit {
                self.exit_presentation(ctx);
                return true;
            }
            return false;
        };
        match model.command(command) {
            PresentationOutcome::Exited => {
                self.exit_presentation(ctx);
                true
            }
            PresentationOutcome::PageChanged(page) => {
                self.show_presentation_page(page);
                false
            }
            _ => false,
        }
    }

    /// Mark `page` as the current page so the shell agrees with the slide being
    /// shown when presentation mode ends.
    fn show_presentation_page(&mut self, page: usize) {
        self.select_thumbnail_page(page);
    }

    /// Leave presentation mode and restore the window decoration.
    fn exit_presentation(&mut self, ctx: &egui::Context) {
        if let Some(page) = self
            .presentation_model
            .as_ref()
            .map(PresentationModel::current_page)
        {
            self.select_thumbnail_page(page);
        }
        self.presentation_model = None;
        self.presentation = false;
        // Presentation mode hides Help; leaving it must not resurrect the
        // topic or its pending scroll on the next plain open.
        self.close_help();
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        self.fit_page();
    }

    /// Paint the current slide on black, scaled and centred by the presentation
    /// layout, from the page raster cache.
    fn draw_presentation_slide(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("pdfxi-presentation"),
        ));
        painter.rect_filled(screen, 0.0, egui::Color32::BLACK);

        let placed = self.presentation_model.as_ref().and_then(|model| {
            let page = model.current_page();
            let size = self.page_sizes.get(page).copied()?;
            let viewport = CanvasSize::new(screen.width(), screen.height());
            model
                .layout(viewport, size, FitMode::Fit)
                .map(|layout| (page, layout))
        });
        let Some((page, layout)) = placed else {
            return;
        };

        let dest = egui::Rect::from_min_size(
            egui::pos2(screen.min.x + layout.x, screen.min.y + layout.y),
            egui::vec2(layout.width, layout.height),
        );
        // The render key is device pixels per PDF point; the cached raster is
        // capped so a huge window cannot allocate an unbounded bitmap.
        let scale = layout.scale.clamp(0.1, 4.0);
        self.ensure_presentation_raster(page, scale);
        #[cfg(feature = "pdfium")]
        {
            if let Some(texture) = self.raster_texture(ctx, page, scale, Rotation::Deg0) {
                painter.image(
                    texture.id(),
                    dest,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
        }
        #[cfg(not(feature = "pdfium"))]
        {
            let _ = (painter, dest);
        }
    }

    /// Resolve a pending window close into one platform close request.
    ///
    /// `ViewportCommand::Close` only posts an app event for the root viewport
    /// in eframe 0.33, so the app-level flag is folded into the platform flag
    /// here. OCR is cancelled and waited on first: on Windows
    /// `request_platform_close` exits the process, which would otherwise leave
    /// the sidecar running and its temporary files behind. The wait is bounded
    /// at 2 s; if a wedged worker has not joined by then the process still
    /// exits, and that sidecar may outlive it. Both flags converge on this
    /// helper, so tests can drive the same path without an `eframe::Frame`.
    pub(crate) fn resolve_window_close(&mut self) -> bool {
        if self.request_window_close || self.request_platform_close {
            let _joined = self.cancel_ocr_and_wait(Duration::from_secs(2));
        }
        if self.request_window_close {
            self.request_window_close = false;
            self.request_platform_close = true;
        }
        if self.request_platform_close {
            self.request_platform_close = false;
            self.remember_all_reading_places();
            // Both the caption Close and the post-prompt close converge here;
            // `request_platform_close` then calls `process::exit`, which runs no
            // destructor. Erase the typed Protect and Sign secrets first
            // (BUG-097).
            self.erase_typed_secrets_for_exit();
            return true;
        }
        false
    }

    /// Erase typed secrets that the process-exit path would otherwise leak.
    ///
    /// `std::process::exit` runs no destructor, so the `Drop` implementations
    /// that erase the Protect card's passwords and scrub the signing password
    /// never run on that path. The close funnels call this immediately before
    /// the exit (BUG-097). Erasure is best effort for the reasons documented on
    /// [`ProtectUiState::erase_secrets`].
    fn erase_typed_secrets_for_exit(&mut self) {
        self.protect.erase_secrets();
        shell::protect_card::scrub_secret(&mut self.signing.password);
    }
}

impl Drop for PdfxiApp {
    fn drop(&mut self) {
        // During unwinding the process is not exiting cleanly: still stop and
        // join the OCR worker, but leave the running marker so the next start
        // reports the panic as a crash.
        self.finish_clean_window_close_if(
            |app| {
                let _joined = app.cancel_ocr_and_wait(Duration::from_secs(2));
            },
            !std::thread::panicking(),
        );
    }
}

impl eframe::App for PdfxiApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.resolve_window_close() {
            request_platform_close(self, ctx, frame);
        }
        self.handle_close_request(ctx);
        if self.presentation {
            self.presentation_update(ctx);
            return;
        }
        self.frame_ui(ctx);
    }
}

impl PdfxiApp {
    /// Force a theme for an offscreen review picture.
    #[cfg(test)]
    pub(crate) fn set_theme_for_picture(&mut self, theme: ThemePreference) {
        self.theme_preference = theme;
        // Each picture is drawn in a fresh `egui::Context`; the cached applied
        // theme belongs to the previous context, so force `design::apply` on
        // the next frame. Without this, the second and later pictures in one
        // run kept egui's default dark widget visuals.
        self.applied_theme = None;
    }

    /// Show an open error for an offscreen review picture.
    #[cfg(test)]
    pub(crate) fn show_open_error(&mut self, message: &str) {
        self.show_error(ErrorKind::OpenFailed, message);
    }

    /// Draw one complete frame of the viewer: the shell and every open card.
    pub(crate) fn frame_ui(&mut self, ctx: &egui::Context) {
        // DESIGN.md 9.4: publish the in-app Reduce motion preference before any
        // widget reads a duration, and keep egui's own animations (window and
        // popup fade) on the same token.
        design::motion::set_reduced(ctx, self.shell_prefs.reduce_motion);
        // Read the duration before the style lock: `style_mut` holds the
        // context write lock, so a nested `ctx.data` read inside it deadlocks.
        let base_animation = design::motion::duration(ctx, design::motion::Token::Base);
        ctx.style_mut(|style| {
            style.animation_time = base_animation;
        });
        self.sync_diagnose_from_temp(ctx);
        self.window_resize_handles(ctx);
        self.handle_keyboard(ctx);
        // BUG-115: the library storage walk runs on its own worker; this frame
        // only applies a finished result or starts the requested scan.
        self.poll_storage_scan(ctx);
        self.poll_shared_review();
        // T-0509 wiring: the preview is one per-frame question. Flush an Escape
        // handled by `handle_modal_keys`; the window is drawn after `shell_ui`
        // so its page-relative bounds are known (BUG-071).
        self.sync_diagnose_to_temp(ctx);
        self.pump_text_extraction();
        if !self.pending_text_pages.is_empty() {
            // Keep reading while the user is idle, or the search stops with
            // pages left (BUG-208).
            ctx.request_repaint();
        }
        self.poll_assistant_connection(ctx);
        self.poll_assistant_chat(ctx);

        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if !dropped.is_empty() && self.modal_open().is_none() {
            // BUG-082: a drop must not open a file behind an open question.
            self.dispatch(AppCommand::OpenDropped(dropped), Some(ctx));
        }
        self.open_dialog_ui(ctx);
        // Poll once before painting either the footer or the Edit PDF card.
        // A modal question still suspends edits until it is answered.
        if self.modal_open().is_none() {
            self.poll_ocr();
        }
        self.shell_ui(ctx);
        // BUG-113: a canvas click can also open a question; catch it before the
        // frame ends so no popup survives the transition.
        self.close_popups_on_modal_transition(ctx);
        // BUG-071: draw the preview after the panels, so `page_area` is the
        // central rect rather than the whole window.
        self.sync_diagnose_from_temp(ctx);
        let question = self.modal_open();
        if question.is_none() || question == Some(keyboard::ModalKind::DiagnosePreview) {
            self.diagnose_tick(ctx);
        }
        // Pull the post-draw state back: a cancel handled by the preview (or
        // its window X) must be visible to `modal_open` and the next frame.
        self.sync_diagnose_from_temp(ctx);
        self.sync_diagnose_to_temp(ctx);
        if question.is_none()
            || matches!(
                question,
                Some(keyboard::ModalKind::PrintPanel | keyboard::ModalKind::PrintProgress)
            )
        {
            self.print_ui_ui(ctx);
        }
        // BUG-071: a question owns the frame. Any other floating card is not
        // drawn, so it cannot be seen or reached through AccessKit until the
        // question is answered; its state is kept for the next frame.
        if question.is_none() {
            self.note_draft_ui(ctx);
            self.signing_dialog_ui(ctx);
            self.place_signature_dialog_ui(ctx);
            self.document_properties_ui(ctx);
            self.notifications_ui(ctx);
            self.convert_card_ui(ctx);
            self.organize_card_ui(ctx);
            self.page_menu_ui(ctx);
            self.combine_card_ui(ctx);
            self.protect_card_ui(ctx);
            self.redact_card_ui(ctx);
            self.edit_tool_ui(ctx);
            self.identity_window_ui(ctx);
            self.help_window_ui(ctx);
            if !self.open_errors.is_empty() {
                let mut open = true;
                let page = shell::widgets::page_card_area(ctx);
                let narrow = page.width() < 240.0;
                let window = egui::Window::new(if narrow { "Errors" } else { "Open errors" })
                    .id(egui::Id::new("Open errors"))
                    .open(&mut open)
                    .default_pos(page.min)
                    .max_width(page.width())
                    .max_height(page.height())
                    .constrain_to(page)
                    .show(ctx, |ui| {
                        ui.set_max_width(ui.available_width());
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        shell::widgets::card_scroll(
                            "open-errors-body",
                            shell::widgets::card_body_height(page, 50.0),
                        )
                        .show(ui, |ui| self.open_errors_ui(ui));
                        ui.separator();
                        if ui.button("Clear").clicked() {
                            self.dispatch(AppCommand::ClearOpenErrors, Some(ui.ctx()));
                        }
                    });
                if narrow && let Some(window) = &window {
                    shell::widgets::accessible_window_name(&window.response, "Open errors");
                }
                if !open {
                    self.clear_open_errors();
                }
            }
        }
        if question.is_none() || question == Some(keyboard::ModalKind::FlattenConfirm) {
            self.forms_panel_ui(ctx);
        }
        if question.is_none() || question == Some(keyboard::ModalKind::PasswordPrompt) {
            self.password_dialog_ui(ctx);
        }
        if question.is_none() || question == Some(keyboard::ModalKind::UnsavedChanges) {
            self.close_prompt_ui(ctx);
        }
        if question.is_none() || question == Some(keyboard::ModalKind::SaveConflict) {
            self.save_conflict_ui(ctx);
        }
        if question.is_none() || question == Some(keyboard::ModalKind::AppLogClear) {
            self.app_log_window_ui(ctx);
        }
        // BUG-071: dim everything behind the open question and eat pointer
        // input there. This is drawn last in the Middle order, so it sits above
        // every normal card and below the Foreground question windows.
        // DESIGN.md 9.2: the scrim fades over m-overlay; the value is fed every
        // frame so opening starts from zero, and the fading-out scrim no longer
        // eats pointer input.
        let question_open = self.modal_open().is_some();
        let scrim_reveal = design::motion::animate(
            ctx,
            egui::Id::new("pdfxi.question.scrim"),
            question_open,
            design::motion::Token::Overlay,
        );
        if question_open || scrim_reveal > 0.0 {
            shell::widgets::question_scrim(
                ctx,
                matches!(self.theme, ThemeMode::Dark),
                scrim_reveal,
                question_open,
            );
        }
        // One central error watcher: a background job that filled a card
        // message between frames is logged here even though no command ran.
        self.sync_app_log_errors();
    }
}

/// The direction in which text turned by `degrees` is read on the shown page.
///
/// PDFium measures the angle clockwise, PDF pages count it the other way.
#[cfg(feature = "pdfium")]
fn reading_direction(frame: &shell::session::PageDisplayFrame, degrees: f32) -> (f32, f32) {
    let (sine, cosine) = (-degrees).to_radians().sin_cos();
    let start = frame.pdf_to_local(pdfxi_edit::Point::new(0.0, 0.0));
    let end = frame.pdf_to_local(pdfxi_edit::Point::new(cosine, sine));
    match (start, end) {
        (Some(start), Some(end)) => (end.0 - start.0, end.1 - start.1),
        _ => (1.0, 0.0),
    }
}

impl PdfxiApp {
    /// Measure real page sizes in points from the renderer.
    ///
    /// Each page is rasterized at a tiny scale and its pixel size converted
    /// back to points. Measuring is capped so an enormous document cannot stall
    /// the open path; pages beyond the cap keep the US-Letter layout fallback.
    #[cfg(feature = "pdfium")]
    /// Extract one page's real text, or `None` when the renderer cannot.
    #[cfg(feature = "pdfium")]
    fn extract_text_page(&self, page: usize) -> Option<OwnedTextPage> {
        let renderer = self.pdfium_renderer.as_ref()?;
        let cancellation = pdfxi_text::CancellationToken::new();
        let extracted = renderer
            .extract_page(page, &cancellation, &mut |_| {})
            .ok()?;
        // `pdfxi_text` reports every box in PDF user space (origin bottom-left,
        // y up). The shell's `OwnedSpan` is page-local with a top-left origin,
        // so map through the same CropBox-∩-MediaBox plus intrinsic `/Rotate`
        // frame comments, signatures and redaction use. Treating the raw PDF
        // rectangle as page-local is BUG-034's class of error and puts every
        // selection box off by the CropBox origin on a cropped page.
        let frame = self.page_display_frame(page)?;
        let spans = extracted
            .spans()
            .iter()
            .filter_map(|span| {
                let pdf = pdfxi_edit::Rect::new(
                    span.x,
                    span.y,
                    span.x + span.width,
                    span.y + span.height,
                )
                .ok()?;
                let local = frame.pdf_rect_to_local(pdf)?;
                let chars = span
                    .char_boxes
                    .iter()
                    .map(|[left, bottom, right, top]| {
                        // An empty box is a character without a place.
                        if right <= left || top <= bottom {
                            return Some(CanvasRect::new(0.0, 0.0, 0.0, 0.0));
                        }
                        let found = pdfxi_edit::Rect::new(*left, *bottom, *right, *top).ok()?;
                        frame.pdf_rect_to_local(found)
                    })
                    .collect::<Option<Vec<_>>>()
                    .unwrap_or_default();
                Some(
                    OwnedSpan::new(
                        span.text.clone(),
                        local.x,
                        local.y,
                        local.width,
                        local.height,
                    )
                    .with_chars(chars, reading_direction(&frame, span.direction_degrees))
                    .with_origins(span.char_origins.clone()),
                )
            })
            .collect();
        Some(OwnedTextPage::new(page, spans))
    }

    /// The extracted pages from position `first` on, as Find reads them.
    ///
    /// Only the PDFium text extractor produces pages, so the non-pdfium build
    /// has nothing to search and does not compile this helper.
    #[cfg(feature = "pdfium")]
    fn find_pages_from(&self, first: usize) -> Vec<(usize, String)> {
        self.text_pages
            .iter()
            .skip(first)
            .map(|page| {
                let text: String = page.spans().iter().map(|span| span.text.as_str()).collect();
                (page.page_number(), text)
            })
            .collect()
    }

    /// Extract at most two pending pages for this frame.
    #[cfg(feature = "pdfium")]
    fn pump_text_extraction(&mut self) {
        if self.pending_text_pages.is_empty() {
            return;
        }
        let known = self.text_pages.len();
        let mut unreadable = self.find.unreadable();
        for _ in 0..2 {
            let Some(page) = self.pending_text_pages.pop_front() else {
                break;
            };
            match self.extract_text_page(page) {
                Some(text) => self.text_pages.push(text),
                None => unreadable += 1,
            }
        }
        // Next and Previous copy the summary to the status line; keep that
        // copy current so it does not say "searching" for ever (BUG-208).
        let shown = self.status == self.find.match_summary();
        let pages = self.find_pages_from(known);
        self.find.append_pages(pages);
        self.find
            .set_progress(self.pending_text_pages.len(), unreadable);
        if shown {
            self.status = self.find.match_summary();
        }
    }

    /// Text extraction is a no-op without a native renderer.
    #[cfg(not(feature = "pdfium"))]
    fn pump_text_extraction(&mut self) {}

    /// Width of the left content panel; the assistant needs room for answers.
    fn panel_width(&self) -> f32 {
        if self.active_rail == RailItem::AiAssistant {
            300.0
        } else {
            metrics::PAGES
        }
    }

    /// Resolve the theme preference to the palette to draw now.
    ///
    /// `Follow system` reads the OS preference from the `egui` context; when
    /// the platform reports nothing (or after the first frame has not arrived
    /// yet) it falls back to the light theme instead of guessing dark.
    fn resolve_theme(&self, ctx: &egui::Context) -> ThemeMode {
        match self.theme_preference {
            ThemePreference::Light => ThemeMode::Light,
            ThemePreference::Dark => ThemeMode::Dark,
            ThemePreference::System => match ctx.system_theme() {
                Some(egui::Theme::Dark) => ThemeMode::Dark,
                _ => ThemeMode::Light,
            },
        }
    }

    /// Draw the complete product shell.
    ///
    /// The panel presentation follows DESIGN.md 8.1: below 1280 points the
    /// side panels stop taking layout width from the canvas and become overlay
    /// drawers, so the document is never clipped by chrome.
    fn shell_ui(&mut self, ctx: &egui::Context) {
        self.theme = self.resolve_theme(ctx);
        // One extra reapply after the first pass: egui binds an installed font
        // set at the start of the next pass, so the role families become
        // usable only then (design::apply records this in `is_settled`).
        if self.applied_theme != Some(self.theme) || !design::typography::is_settled(ctx) {
            design::apply(ctx, self.theme);
            self.applied_theme = Some(self.theme);
        }
        let palette = Palette::for_mode(self.theme);
        let title_palette = TitlePalette::for_mode(self.theme);
        // BUG-071: every shell surface below the question is disabled, so a
        // screen reader cannot invoke a rail row or toolbar button that the
        // scrim already hides from the pointer.
        // BUG-113: check before the shell draws for a keyboard-opened question,
        // then again after each surface that can open one by a click. A
        // title-bar or bottom-bar menu is an `Order::Foreground` popup above the
        // Middle scrim, so it must close in the same frame the question arrives,
        // not one frame later when the next shell pass starts.
        self.close_popups_on_modal_transition(ctx);
        // A question can also open while this shell pass draws; refresh the flag
        // after each transition check so later surfaces stay disabled in the
        // same frame (BUG-113).
        let mut question_open = self.modal_open().is_some();

        egui::TopBottomPanel::top("shell_title")
            .exact_height(metrics::TITLE_BAR)
            // No side padding: the Windows caption buttons must reach the
            // window edge. The title bar applies its own insets.
            .frame(egui::Frame::new().fill(title_palette.background))
            .show(ctx, |ui| {
                shell::widgets::block_behind_question(ui, question_open);
                self.title_bar_ui(ui, title_palette);
            });
        self.close_popups_on_modal_transition(ctx);
        question_open = self.modal_open().is_some();

        self.error_banner_ui(ctx, palette, question_open);

        let command = egui::TopBottomPanel::top("shell_command")
            .exact_height(metrics::TOOL_BAR)
            .frame(shell_panel_frame(palette, space::PANEL_PADDING as i8))
            .show(ctx, |ui| {
                shell::widgets::block_behind_question(ui, question_open);
                self.document_bar_ui(ui, palette);
            });
        let mut body_top = command.response.rect.bottom();
        // The toolbar Print button opens the print question here; close the
        // bottom-bar menu before it is drawn later in this same frame.
        self.close_popups_on_modal_transition(ctx);
        question_open = self.modal_open().is_some();

        if self.find_open {
            let find = egui::TopBottomPanel::top("shell_find")
                .exact_height(metrics::FIND_BAR)
                .frame(shell_panel_frame(palette, space::PANEL_PADDING as i8))
                .show(ctx, |ui| {
                    shell::widgets::block_behind_question(ui, question_open);
                    self.find_ui(ui);
                });
            body_top = find.response.rect.bottom();
        }

        let rail = egui::SidePanel::left("shell_rail")
            .exact_width(metrics::RAIL)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(palette.panel)
                    .inner_margin(egui::Margin {
                        left: space::S8 as i8,
                        right: space::S8 as i8,
                        top: space::S12 as i8,
                        bottom: space::S12 as i8,
                    }),
            )
            .show(ctx, |ui| {
                shell::widgets::block_behind_question(ui, question_open);
                self.rail_ui(ui, palette);
            });

        // The viewport class decides where a panel docks and where it floats.
        // Pages is requested by the rail selection; tools by its toggle.
        let viewport_width = ctx.content_rect().width();
        #[cfg(test)]
        let class = viewport::ViewportClass::from_width(viewport_width);
        let pages_visible = self.active_rail != RailItem::Home;
        let presentation =
            viewport::panel_presentation(viewport_width, pages_visible, self.tools_open);

        // BUG-075: on Home the side panel held only a heading and a recent
        // count, which duplicated the central Recent list and left an empty
        // column. Hide it so the Home content uses the full width; every other
        // rail entry keeps its panel and storage meter.
        if presentation.pages == viewport::PanelPlacement::Docked {
            egui::SidePanel::left("shell_pages")
                .exact_width(self.panel_width())
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(palette.panel)
                        .inner_margin(egui::Margin::same(space::PANEL_PADDING as i8)),
                )
                .show(ctx, |ui| {
                    shell::widgets::block_behind_question(ui, question_open);
                    self.side_panel_ui(ui, palette);
                });
        }

        if presentation.tools == viewport::PanelPlacement::Docked {
            egui::SidePanel::right("shell_tools")
                .exact_width(metrics::TOOLS)
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(palette.panel)
                        .inner_margin(egui::Margin::same(space::PANEL_PADDING as i8)),
                )
                .show(ctx, |ui| {
                    shell::widgets::block_behind_question(ui, question_open);
                    self.tools_panel_ui(ui, palette);
                });
        }
        // A rail, page-panel or tools-panel click can open a question too; close
        // every popup before the status and bottom bars are drawn.
        self.close_popups_on_modal_transition(ctx);
        question_open = self.modal_open().is_some();

        let mut status_top = None;
        if !self.status.is_empty() {
            // A real status line: every command writes its result here, so
            // errors, Highlight arming and mode changes are visible even when
            // no dialog is open.
            let status = egui::TopBottomPanel::bottom("shell_status")
                .exact_height(metrics::STATUS_LINE)
                .frame(shell_panel_frame(palette, space::PANEL_PADDING as i8))
                .show(ctx, |ui| {
                    shell::widgets::block_behind_question(ui, question_open);
                    self.status_line_ui(ui, palette);
                });
            status_top = Some(status.response.rect.top());
        }

        let mut bottom_top = None;
        if self.state.active_tab().is_some() {
            let bottom = egui::TopBottomPanel::bottom("shell_bottom")
                .exact_height(metrics::STATUS_BAR)
                .frame(shell_panel_frame(palette, space::PANEL_PADDING as i8))
                .show(ctx, |ui| {
                    shell::widgets::block_behind_question(ui, question_open);
                    self.bottom_bar_ui(ui, palette);
                });
            bottom_top = Some(bottom.response.rect.top());
        }
        // A drawer may cover the transient status line but never the bottom
        // control bar, so the bar's controls stay reachable while it is open.
        let body_bottom = bottom_top
            .or(status_top)
            .unwrap_or_else(|| ctx.content_rect().bottom());

        // BUG-082: the armed flatten step is inline and deliberately keeps the
        // page form editor typable, so the canvas stays enabled for text while
        // the flatten confirmation is open. Pointer presses are gated in
        // `document_view::canvas_ui`, and every other question disables it.
        let flatten_question =
            matches!(self.modal_open(), Some(keyboard::ModalKind::FlattenConfirm));
        let central = egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.canvas))
            .show(ctx, |ui| {
                shell::widgets::block_behind_question(ui, question_open && !flatten_question);
                self.canvas_ui(ui);
            });
        #[cfg(test)]
        let canvas = central.response.rect;
        #[cfg(not(test))]
        let _ = central;

        // Drawers are drawn after the canvas so they float above it without
        // taking layout width. A drawer occupies the body beside the rail,
        // below the command bar and above the status/bottom bars, so it never
        // covers the window controls.
        let body = egui::Rect::from_min_max(
            egui::pos2(rail.response.rect.right(), body_top),
            egui::pos2(ctx.content_rect().right(), body_bottom.max(body_top)),
        );
        let drawer_width = viewport::drawer_width_for(body.width(), self.panel_width());
        // DESIGN.md 9.2/9.4: drawers slide 12 pt + fade over m-slow. The
        // animation is fed every frame (even while closed) so opening starts
        // from 0 and reduced motion returns the end state immediately.
        let pages_open =
            presentation.pages == viewport::PanelPlacement::Drawer && !self.pages_drawer_closed;
        let pages_reveal = drawer_reveal(ctx, "pdfxi.drawer.pages", presentation.pages, pages_open);
        // Keep drawing while the reveal decays, so closing slides and fades
        // out over the same m-slow token; the closing frames are not
        // interactive.
        let pages_drawer = (pages_open || pages_reveal > 0.0)
            .then(|| egui::Rect::from_min_size(body.min, egui::vec2(drawer_width, body.height())));
        if let Some(rect) = pages_drawer {
            self.drawer_ui(
                ctx,
                rect,
                palette,
                "shell_pages_drawer",
                "Pages",
                pages_reveal,
                pages_open,
                -1.0,
                PAGES_DRAWER_NEEDS,
                Self::side_panel_drawer_ui,
            );
        }
        self.keep_cards_above_new_drawers(ctx, &presentation);
        let tools_open = presentation.tools == viewport::PanelPlacement::Drawer;
        let tools_reveal = drawer_reveal(ctx, "pdfxi.drawer.tools", presentation.tools, tools_open);
        let tools_drawer = (tools_open || tools_reveal > 0.0).then(|| {
            egui::Rect::from_min_max(
                egui::pos2(
                    body.right() - viewport::drawer_width_for(body.width(), metrics::TOOLS),
                    body.top(),
                ),
                body.max,
            )
        });
        if let Some(rect) = tools_drawer {
            self.drawer_ui(
                ctx,
                rect,
                palette,
                "shell_tools_drawer",
                "Tools",
                tools_reveal,
                tools_open,
                1.0,
                TOOLS_DRAWER_NEEDS,
                Self::tools_panel_ui,
            );
        }

        #[cfg(test)]
        {
            let snapshot = ShellLayoutMetrics {
                viewport: ctx.content_rect(),
                class,
                pages: presentation.pages,
                tools: presentation.tools,
                rail: rail.response.rect,
                canvas,
                body,
                pages_drawer,
                tools_drawer,
                pages_reveal,
                tools_reveal,
            };
            ctx.data_mut(|data| data.insert_temp(egui::Id::new(SHELL_METRICS_ID), snapshot));
        }
    }

    /// Keep an open card in front when shrinking the window turns a docked
    /// panel into a drawer (BUG-239).
    ///
    /// A drawer comes to the front when it appears, which is right when the
    /// user opens it and wrong when only the window became smaller. egui sorts
    /// its layers at the end of a frame, so the cards follow one frame later.
    fn keep_cards_above_new_drawers(
        &mut self,
        ctx: &egui::Context,
        presentation: &viewport::PanelPresentation,
    ) {
        let covered = std::mem::take(&mut self.covered_cards);
        ctx.memory_mut(|memory| {
            for layer in covered {
                if memory.areas().visible_last_frame(&layer) {
                    memory.areas_mut().move_to_top(layer);
                }
            }
        });
        let docked = |placement| placement == viewport::PanelPlacement::Docked;
        let now = (docked(presentation.pages), docked(presentation.tools));
        let before = std::mem::replace(&mut self.docked_before, now);
        if (before.0 && !now.0) || (before.1 && !now.1) {
            let drawers = ["shell_pages_drawer", "shell_tools_drawer"].map(egui::Id::new);
            self.covered_cards = ctx.memory(|memory| {
                memory
                    .layer_ids()
                    .filter(|layer| {
                        layer.order == egui::Order::Middle
                            && !drawers.contains(&layer.id)
                            && memory.areas().visible_last_frame(layer)
                    })
                    .collect()
            });
            ctx.request_repaint();
        }
    }

    /// Draw one overlay drawer: a floating side panel beside the rail.
    ///
    /// Minimum and Narrow viewports use drawers instead of docking a second
    /// panel, so the canvas keeps at least [`metrics::MIN_CANVAS`] points and a
    /// document is never clipped (DESIGN.md 8.1). The drawer paints an e3
    /// floating surface over the canvas and swallows pointer presses that miss
    /// its controls so they cannot reach the document beneath. It carries no
    /// extra chrome of its own: the rail entry (or the Tools toolbar button)
    /// that opened it toggles it closed again, and `content` is the same panel
    /// body used by the docked layout.
    ///
    /// `reveal` is the m-slow animation value (0..1, always 1 under reduced
    /// motion): the drawer slides in from its own edge by up to 12 points and
    /// fades with it. `slide` is -1 for the left drawer and 1 for the right;
    /// while `open` is false the drawer is only finishing its exit and its
    /// content is covered by a pointer-blocking layer.
    #[allow(clippy::too_many_arguments)]
    fn drawer_ui(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
        palette: Palette,
        id: &'static str,
        title: &'static str,
        reveal: f32,
        open: bool,
        slide: f32,
        needs: f32,
        content: fn(&mut Self, &mut egui::Ui, Palette),
    ) {
        if rect.width() < 80.0 || rect.height() <= 0.0 {
            return;
        }
        let reveal = reveal.clamp(0.0, 1.0);
        // Asked here, not passed in: the canvas or the other drawer can open a
        // question earlier in this same frame.
        let question_open = self.modal_open().is_some();
        // Offset within the fixed overlay band: paint-only, the panel keeps its
        // width and its content never reflows.
        let rect = rect.translate(egui::vec2(slide * (1.0 - reveal) * 12.0, 0.0));
        egui::Area::new(egui::Id::new(id))
            .order(egui::Order::Middle)
            .fixed_pos(rect.min)
            // egui would move an area that is too tall up over the toolbars.
            .constrain(false)
            .interactable(true)
            // The named background below takes the clicks. The area's own
            // response has no name and must not be a control (BUG-228).
            .sense(egui::Sense::hover())
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                ui.multiply_opacity(reveal);
                ui.painter().add(
                    elevation::shadow(elevation::Level::E3, &palette)
                        .as_shape(rect, radii::corner(radii::R3)),
                );
                ui.painter()
                    .rect_filled(rect, radii::corner(radii::R3), palette.panel);
                // Child widgets are added after this interaction and win the
                // pointer; anything else lands on the drawer, not the canvas.
                ui.interact(
                    rect,
                    egui::Id::new((id, "background")),
                    egui::Sense::click_and_drag(),
                )
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, title));
                let inner = rect.shrink(space::PANEL_PADDING);
                // A child that is not measured: its content can never make the
                // drawer, and the area that takes clicks, larger (BUG-223).
                let mut inside =
                    ui.new_child(egui::UiBuilder::new().id_salt("inside").max_rect(inner));
                {
                    let ui = &mut inside;
                    // Nothing inside a drawer may paint past its edge onto
                    // the canvas or the bars below (the ClipRect is what the
                    // painter, including scroll areas, honours).
                    ui.set_clip_rect(inner.intersect(ui.clip_rect()));
                    // A pointer-blocking layer cannot stop accessibility
                    // actions, so the controls themselves are disabled.
                    if !open {
                        // The exit already fades; do not also grey it out.
                        ui.visuals_mut().disabled_alpha = 1.0;
                        ui.disable();
                    }
                    shell::widgets::block_behind_question(ui, question_open);
                    if inner.height() < needs {
                        egui::ScrollArea::vertical()
                            .id_salt("short-drawer")
                            .max_height(inner.height())
                            .min_scrolled_height(inner.height())
                            .show(ui, |ui| {
                                ui.set_max_height(needs);
                                content(self, ui, palette);
                            });
                    } else {
                        content(self, ui, palette);
                    }
                }
                if !open {
                    // The drawer is finishing its exit animation: cover the
                    // content with one pointer-blocking layer so a click during
                    // the 200 ms fade cannot run a half-visible control.
                    ui.interact(
                        rect,
                        egui::Id::new((id, "closing")),
                        egui::Sense::click_and_drag(),
                    )
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Closing panel")
                    });
                }
                ui.painter().rect_stroke(
                    rect,
                    radii::corner(radii::R3),
                    egui::Stroke::new(1.0_f32, palette.border),
                    egui::StrokeKind::Inside,
                );
            });
    }

    /// Close every open shell popup the moment a question starts owning the
    /// frame.
    ///
    /// `shell_ui` calls this before the shell draws (a question opened by the
    /// keyboard or a prior frame) and again after each surface that can open
    /// one from a click. The repeated calls matter: a click is processed while
    /// the shell is drawing, so a single check at the top would leave a
    /// foreground popup alive for one more frame (BUG-113). Only a modal change
    /// closes popups, so a popup the question itself opens survives while the
    /// same question stays open.
    fn close_popups_on_modal_transition(&mut self, ctx: &egui::Context) {
        let modal = self.modal_open();
        if modal != self.previous_modal {
            if modal.is_some() {
                egui::Popup::close_all(ctx);
            }
            self.previous_modal = modal;
        }
    }

    fn step_page(&mut self, delta: isize) {
        let Some(tab) = self.state.active_tab() else {
            self.status = "No document open".to_owned();
            return;
        };
        let count = tab.page_count();
        if count == 0 {
            return;
        }
        let current = tab.current_page() as isize;
        let target = (current + delta).clamp(0, count as isize - 1) as usize;
        self.select_thumbnail_page(target);
    }

    /// Show or hide the right tools panel and persist the choice.
    fn toggle_tools(&mut self) {
        self.tools_open = !self.tools_open;
        // BUG-098: the closed panel cannot consume a reveal, so drop it here
        // instead of letting it fire on the next open.
        if !self.tools_open {
            self.export_ui.reveal = false;
        }
        self.persist_shell_preferences(None);
    }

    /// Write the shell preferences file when present. See
    /// [`Self::persist_settings`].
    fn persist_shell_preferences(&mut self, done: Option<&str>) {
        self.shell_prefs.tools_open = self.tools_open;
        let saved = self
            .shell_prefs_path
            .as_deref()
            .map_or(Ok(()), |path| {
                shell_preferences::save(path, &self.shell_prefs)
            })
            .map_err(|error| error.to_string());
        self.report_saved("preferences", done, saved);
    }

    /// Turn the in-app Reduce motion preference on or off and persist it.
    ///
    /// DESIGN.md 9.4: the OS animation preference is not exposed by egui or
    /// eframe on this stack, so this preference is the honoured path. It is
    /// applied on the next frame by [`Self::frame_ui`].
    fn set_reduce_motion(&mut self, reduced: bool) {
        self.shell_prefs.reduce_motion = reduced;
        self.persist_shell_preferences(Some(if reduced {
            "Reduced motion on"
        } else {
            "Reduced motion off"
        }));
    }

    /// Apply a custom zoom percentage from the bottom bar.
    fn set_zoom_percent(&mut self, percent: u32) {
        let zoom = Zoom::custom(percent as f32 / 100.0);
        match self.state.set_zoom(zoom) {
            Ok(()) => self.status = format!("Zoom: {zoom}"),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Read the library folder and request a background storage total.
    ///
    /// The shallow PDF listing is cheap and stays synchronous. The recursive
    /// storage walk used to run here on the UI thread (and at window start), so
    /// a large library blocked the frame; [`Self::poll_storage_scan`] now starts
    /// it on a worker and applies the result. Only the library folder is
    /// measured; the shared folder is a different location (BUG-076 review).
    fn refresh_library(&mut self) {
        self.library_entries.clear();
        let Some(root) = self.settings.library_root_or_default() else {
            self.library_loaded = true;
            self.storage_bytes = 0;
            self.storage_scan_pending = false;
            self.storage_scan = None;
            return;
        };
        let _ = std::fs::create_dir_all(&root);
        if let Ok(entries) = library::list_pdfs(&root) {
            self.library_entries = entries;
        }
        self.library_loaded = true;
        self.storage_scan_pending = true;
    }

    /// Apply a finished storage scan, or start the requested one.
    ///
    /// At most one job is kept: while it runs, a later refresh leaves
    /// [`Self::storage_scan_pending`] set and starts the next scan only after the
    /// current worker reports or exits. The worker calls `request_repaint`, so
    /// this never polls the filesystem.
    fn poll_storage_scan(&mut self, ctx: &egui::Context) {
        let current_root = self.settings.library_root_or_default();
        if let Some(job) = self.storage_scan.take() {
            let job_root = job.root().to_path_buf();
            let finished = job.is_finished();
            match drain_finished_scan(|| job.try_recv(), finished) {
                Some(total) => {
                    if current_root.as_deref() == Some(job_root.as_path()) {
                        self.storage_bytes = total;
                    }
                }
                None if !finished => self.storage_scan = Some(job),
                None => {}
            }
        }
        if self.storage_scan.is_some() || !self.storage_scan_pending {
            return;
        }
        self.storage_scan_pending = false;
        let Some(root) = current_root else {
            self.storage_bytes = 0;
            return;
        };
        let notify_ctx = ctx.clone();
        #[cfg(test)]
        let scanner = storage_test_scanner(ctx);
        #[cfg(not(test))]
        let scanner = library::default_storage_scanner();
        self.storage_scan = library::spawn_storage_scan(
            root,
            Box::new(move || notify_ctx.request_repaint()),
            scanner,
        );
    }

    /// Persist a new local display name.
    fn set_display_name(&mut self, name: String) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            self.fail("Enter a display name".to_owned());
            return;
        }
        self.settings.display_name = trimmed.to_owned();
        self.identity_name = trimmed.to_owned();
        self.persist_settings(Some("Display name updated"));
    }

    /// Set, replace or clear the shared folder and persist it.
    ///
    /// Passing `None` clears the choice. The Shared capability follows the
    /// choice immediately, so the rail updates without a restart. Tests call
    /// this instead of the native folder picker.
    pub(crate) fn set_shared_folder(&mut self, folder: Option<PathBuf>) {
        self.settings.shared_folder = folder;
        self.capabilities = if self.settings.shared_folder.is_some() {
            Capabilities::available().with(Capability::Shared)
        } else {
            Capabilities::available()
        };
        self.persist_settings(Some(if self.settings.shared_folder.is_some() {
            "Shared folder updated"
        } else {
            "Shared folder cleared"
        }));
    }

    /// Show the native folder picker and persist the chosen shared folder.
    pub(crate) fn choose_shared_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose the shared folder")
            .pick_folder()
        {
            self.set_shared_folder(Some(folder));
        }
    }

    /// Open the library folder in the platform file manager.
    fn open_storage_folder(&mut self) {
        if let Some(root) = self.settings.library_root_or_default() {
            let _ = self.open_with_system(&root);
        }
    }

    /// Reveal a path in the platform file manager; reports the real outcome.
    fn reveal_path(&mut self, path: &Path) -> bool {
        let target = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| path.to_path_buf())
        };
        self.open_with_system(&target)
    }

    /// Open the bundled, rendered user guide in the default browser.
    fn open_user_guide(&mut self) {
        match bundled_user_guide() {
            Some(guide) => {
                let _ = self.open_with_system(&guide);
            }
            None => self.status = "The user guide is not installed with this build".to_owned(),
        }
    }

    /// Spawn the platform opener (Explorer, Finder, `xdg-open`) for `path`.
    ///
    /// Returns whether the process started; a failure is reported in the
    /// status line. Callers that need to report their own outcome use the
    /// returned value instead of overwriting a failure with a success message.
    fn open_with_system(&mut self, path: &Path) -> bool {
        #[cfg(windows)]
        let command = "explorer";
        #[cfg(target_os = "macos")]
        let command = "open";
        #[cfg(all(not(windows), not(target_os = "macos")))]
        let command = "xdg-open";
        match std::process::Command::new(command).arg(path).spawn() {
            Ok(_) => true,
            Err(error) => {
                self.fail(format!("Could not open {}: {error}", path.display()));
                false
            }
        }
    }

    /// Validate and apply the bottom-bar page number.
    ///
    /// Accepts a one-based page inside the active document; rejects `0`,
    /// non-numbers, and pages past the end without changing the current page.
    /// Returns `true` when the page changed.
    pub fn submit_page_number(&mut self, text: &str) -> bool {
        let Some(tab) = self.state.active_tab() else {
            self.page_box = "1".to_owned();
            return false;
        };
        let count = tab.page_count();
        let current = tab.current_page();
        match text.trim().parse::<usize>() {
            Ok(page) if page >= 1 && page <= count => {
                self.dispatch(AppCommand::GoToPage(page - 1), None);
                self.page_box = page.to_string();
                true
            }
            _ => {
                self.page_box = (current + 1).to_string();
                if count > 0 {
                    self.fail(format!("Enter a page between 1 and {count}"));
                }
                false
            }
        }
    }
}

/// Height the Pages drawer's content needs; a shorter one scrolls as a whole.
const PAGES_DRAWER_NEEDS: f32 = 150.0;
/// The same for the Tools drawer, whose list scrolls by itself.
const TOOLS_DRAWER_NEEDS: f32 = 60.0;

/// The 0..1 reveal of a panel's drawer, advanced every frame.
///
/// A docked panel and its drawer draw the same body, so a drawer that was open
/// or fading when its panel docked must vanish in that frame: drawing both
/// repeats every widget id, and egui panics on that in debug builds.
fn drawer_reveal(
    ctx: &egui::Context,
    id: &'static str,
    placement: viewport::PanelPlacement,
    open: bool,
) -> f32 {
    let id = egui::Id::new(id);
    if placement == viewport::PanelPlacement::Docked {
        // Settle at closed, so undocking later starts a clean entrance.
        ctx.animate_bool_with_time(id, false, 0.0);
        return 0.0;
    }
    design::motion::animate(ctx, id, open, design::motion::Token::Slow)
}

#[cfg(all(test, feature = "ui", feature = "pdfium"))]
mod widget_tests;

/// The total a storage scan may still hold once its worker has exited.
///
/// `try_recv` is called once, and once more only when the worker has already
/// finished and the first probe saw no message. A worker that sends its total
/// and then exits can land the send between the two observations; without the
/// second drain the job would be dropped with the total still queued.
fn drain_finished_scan(
    mut try_recv: impl FnMut() -> Result<u64, std::sync::mpsc::TryRecvError>,
    finished: bool,
) -> Option<u64> {
    match try_recv() {
        Ok(total) => Some(total),
        Err(std::sync::mpsc::TryRecvError::Empty) if finished => try_recv().ok(),
        Err(_) => None,
    }
}

/// Test-only key of the injected storage scanner.
#[cfg(test)]
const STORAGE_TEST_HOOK_ID: &str = "pdfxi.library.storage-test-scanner";

/// The storage scanner for this frame, honouring a test hook when present.
#[cfg(test)]
fn storage_test_scanner(ctx: &egui::Context) -> library::StorageScanner {
    ctx.data(|data| data.get_temp::<library::StorageScanner>(egui::Id::new(STORAGE_TEST_HOOK_ID)))
        .unwrap_or_else(library::default_storage_scanner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_counts_only_library_pdfs_and_not_the_shared_folder() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/storage-meter")
            .join(format!(
                "{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
        let library = root.join("library");
        let shared = root.join("shared");
        std::fs::create_dir_all(library.join("nested")).expect("create the library");
        std::fs::create_dir_all(&shared).expect("create the shared folder");
        std::fs::write(library.join("a.pdf"), vec![0u8; 100]).expect("write a.pdf");
        std::fs::write(library.join("notes.txt"), vec![0u8; 50]).expect("write notes.txt");
        std::fs::write(library.join("nested").join("b.pdf"), vec![0u8; 200]).expect("write b.pdf");
        std::fs::write(shared.join("s.pdf"), vec![0u8; 500]).expect("write s.pdf");

        let mut app = PdfxiApp::new();
        app.settings.library_root = Some(library);
        app.settings.shared_folder = Some(shared);
        app.refresh_library();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        pump_storage_to(&mut harness, 300);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Step frames until the background storage scan reports `expected`.
    fn pump_storage_to(harness: &mut egui_kittest::Harness<'_, PdfxiApp>, expected: u64) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while harness.state().storage_bytes != expected && std::time::Instant::now() < deadline {
            harness.step();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(
            harness.state().storage_bytes,
            expected,
            "the background storage scan did not report {expected} within 10 s"
        );
    }

    /// A scratch library folder for the storage worker tests.
    fn storage_scratch(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/storage-worker")
            .join(format!(
                "{}-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed),
                tag
            ));
        std::fs::create_dir_all(&root).expect("create the storage scratch folder");
        std::fs::write(root.join("a.pdf"), vec![0u8; 100]).expect("write a.pdf");
        root
    }

    /// BUG-115: the recursive storage walk runs on a worker, not in the frame,
    /// and a refresh requested while one scan is in flight starts at most one
    /// more after it reports.
    #[test]
    fn storage_scan_runs_off_the_ui_thread_in_one_job() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};

        let root = storage_scratch("slow");
        let mut app = PdfxiApp::new();
        app.settings.library_root = Some(root.clone());
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        // Warm the font atlas and shell so the timed frame measures the scan
        // path, not first-frame setup.
        harness.step();

        let calls = Arc::new(AtomicUsize::new(0));
        let active = Arc::new(AtomicUsize::new(0));
        let max_active = Arc::new(AtomicUsize::new(0));
        let worker_calls = Arc::clone(&calls);
        let worker_active = Arc::clone(&active);
        let worker_max = Arc::clone(&max_active);
        let scanner: library::StorageScanner = Arc::new(move |_root, cancel| {
            let running = worker_active.fetch_add(1, Ordering::SeqCst) + 1;
            worker_max.fetch_max(running, Ordering::SeqCst);
            worker_calls.fetch_add(1, Ordering::SeqCst);
            for _ in 0..30 {
                if cancel.load(Ordering::Relaxed) {
                    worker_active.fetch_sub(1, Ordering::SeqCst);
                    return None;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            worker_active.fetch_sub(1, Ordering::SeqCst);
            Some(4096)
        });
        harness.ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new(STORAGE_TEST_HOOK_ID), scanner);
        });

        harness.state_mut().refresh_library();
        let started = Instant::now();
        harness.step();
        let first_frame = started.elapsed();
        assert!(
            first_frame < Duration::from_millis(100),
            "the storage scan blocked the UI frame for {first_frame:?}"
        );
        assert_eq!(harness.state().storage_bytes, 0, "no result yet");
        assert!(
            harness.state().storage_scan.is_some(),
            "the slow scan must be in flight, not synchronous"
        );
        let worker_started = Instant::now() + Duration::from_millis(500);
        while calls.load(Ordering::SeqCst) == 0 && Instant::now() < worker_started {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // A refresh while the first scan runs must not start a second worker.
        harness.state_mut().refresh_library();
        harness.step();
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "only one storage worker may run at a time"
        );

        pump_storage_to(&mut harness, 4096);
        pump_storage_to(&mut harness, 4096);
        let deadline = Instant::now() + Duration::from_secs(3);
        while harness.state().storage_scan.is_some() && Instant::now() < deadline {
            harness.step();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "the queued refresh starts after the first result, with no worker lost"
        );
        assert_eq!(
            max_active.load(Ordering::SeqCst),
            1,
            "two storage scans ran at the same time"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// BUG-115 review: a worker that sends its total and exits can do so
    /// between the first `try_recv` and the finished check. The deterministic
    /// probe makes the second drain observable: the message is invisible to
    /// the first probe and visible to the second.
    #[test]
    fn a_finished_storage_scan_is_drained_once_more() {
        use std::cell::Cell;

        let probes = Cell::new(0);
        let total = drain_finished_scan(
            || {
                probes.set(probes.get() + 1);
                if probes.get() == 1 {
                    Err(std::sync::mpsc::TryRecvError::Empty)
                } else {
                    Ok(4096)
                }
            },
            true,
        );
        assert_eq!(total, Some(4096), "the send-then-exit total was lost");
        assert_eq!(probes.get(), 2, "a finished scan must be probed twice");

        // A running worker with no message yet is kept, not drained.
        let probes = Cell::new(0);
        let total = drain_finished_scan(
            || {
                probes.set(probes.get() + 1);
                Err(std::sync::mpsc::TryRecvError::Empty)
            },
            false,
        );
        assert_eq!(total, None);
        assert_eq!(probes.get(), 1, "a running scan is probed once");

        // A first probe that already has the total needs no second call.
        let probes = Cell::new(0);
        let total = drain_finished_scan(
            || {
                probes.set(probes.get() + 1);
                Ok(7)
            },
            true,
        );
        assert_eq!(total, Some(7));
        assert_eq!(probes.get(), 1);
    }

    /// BUG-115: dropping the app (or replacing the job) cancels a running scan,
    /// so a closed document window does not leave a recursive walk behind.
    #[test]
    fn storage_scan_cancels_when_the_app_is_dropped() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};

        let root = storage_scratch("cancel");
        let mut app = PdfxiApp::new();
        app.settings.library_root = Some(root.clone());
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        harness.step();

        let observed = Arc::new(AtomicBool::new(false));
        let worker_observed = Arc::clone(&observed);
        let scanner: library::StorageScanner = Arc::new(move |_root, cancel| {
            for _ in 0..600 {
                if cancel.load(Ordering::Relaxed) {
                    worker_observed.store(true, Ordering::SeqCst);
                    return None;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Some(7)
        });
        harness.ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new(STORAGE_TEST_HOOK_ID), scanner);
        });
        harness.state_mut().refresh_library();
        harness.step();
        assert!(harness.state().storage_scan.is_some(), "scan is in flight");

        drop(harness);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !observed.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            observed.load(Ordering::SeqCst),
            "dropping the app must cancel the storage worker"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    fn app_with_pages(pages: usize) -> PdfxiApp {
        let mut app = PdfxiApp::new();
        let id = app.state.open_tab("test.pdf");
        app.finish_new_tab(id);
        if let Some(tab) = app.state.tab_mut(id) {
            tab.set_page_count(pages);
        }
        app.thumbs.reset(pages);
        app
    }

    #[test]
    fn startup_state_has_no_tabs() {
        let app = PdfxiApp::new();
        assert_eq!(app.state().tab_count(), 0);
        assert!(app.state().active_tab().is_none());
        assert!(app.selected_text().is_empty());
    }

    #[test]
    fn opening_a_non_file_shows_only_the_file_name_and_keeps_a_banner_summary() {
        let mut app = PdfxiApp::new();
        app.open_document(Path::new("C:\\Users\\John Smith\\My Docs\\a.pdf"));
        let status = app.status();
        for forbidden in ["C:\\", "John Smith", "My Docs"] {
            assert!(
                !status.contains(forbidden),
                "{forbidden:?} leaked into the status line: {status}"
            );
        }

        let mut failed = PdfxiApp::new();
        failed.show_error(
            ErrorKind::PdfEngineFailed,
            "Could not open this PDF: render backend error: failed",
        );
        failed.open_document(Path::new("C:\\Users\\John Smith\\My Docs\\b.pdf"));
        assert_eq!(
            failed.status(),
            "PDFXI could not display this document.",
            "the banner summary stays in the status line"
        );

        let mut focused = PdfxiApp::new();
        let path = Path::new("C:\\Users\\John Smith\\My Docs\\c.pdf");
        focused.open_document(path);
        focused.show_error(
            ErrorKind::PdfEngineFailed,
            "Could not open this PDF: render backend error: failed",
        );
        focused.open_document(path);
        assert_eq!(
            focused.status(),
            "PDFXI could not display this document.",
            "the Focused branch must not overwrite the banner summary"
        );
    }

    #[test]
    fn opening_a_document_starts_without_invented_content() {
        let app = app_with_pages(3);
        let tab = app.state().active_tab().expect("active tab");
        assert_eq!(tab.page_count(), 3);
        assert!(app.find_state().matches().is_empty());
        assert!(app.selected_text().is_empty());
    }

    #[test]
    fn canvas_placeholder_reports_the_real_page_and_count() {
        let empty = PdfxiApp::new();
        assert_eq!(
            canvas_placeholder(empty.state()),
            "Open a document to begin"
        );

        let mut app = app_with_pages(3);
        let id = app.state.active_tab_id().expect("active tab");
        app.state
            .tab_mut(id)
            .expect("active tab")
            .set_current_page(1);
        assert_eq!(canvas_placeholder(app.state()), "Page 2 of 3");
    }

    #[test]
    fn view_commands_work_with_and_without_a_document() {
        let mut empty = PdfxiApp::new();
        empty.zoom_in();
        empty.rotate_clockwise();
        empty.fit_page();
        empty.actual_size();
        assert!(empty.state().active_tab().is_none());

        let mut app = app_with_pages(2);
        app.zoom_in();
        app.rotate_clockwise();
        app.fit_page();
        app.actual_size();
        assert!(app.state().active_tab().is_some());
    }

    #[test]
    fn tabs_open_close_and_reorder() {
        let mut app = PdfxiApp::new();
        let first = app.state.open_tab("one.pdf");
        app.finish_new_tab(first);
        let second = app.state.open_tab("two.pdf");
        app.finish_new_tab(second);
        assert_eq!(app.state().tab_count(), 2);
        assert!(app.activate_next_tab());
        assert!(app.reorder_tab(second, 0));
        app.close_active_tab();
        assert_eq!(app.state().tab_count(), 1);
    }

    #[test]
    fn open_path_text_rejects_invalid_input() {
        let mut app = PdfxiApp::new();
        assert!(!app.open_path_text(""));
        assert!(!app.open_path_text("notes.txt"));
        assert_eq!(app.state().tab_count(), 0);
    }

    #[test]
    fn caption_layout_matches_the_window_control_style() {
        assert_eq!(
            caption_layout(WindowControlStyle::Windows),
            (
                CaptionSide::Right,
                [
                    CaptionAction::Minimize,
                    CaptionAction::ToggleMaximize,
                    CaptionAction::Close,
                ],
            )
        );
        assert_eq!(
            caption_layout(WindowControlStyle::MacOs),
            (
                CaptionSide::Left,
                [
                    CaptionAction::Close,
                    CaptionAction::Minimize,
                    CaptionAction::ToggleMaximize,
                ],
            )
        );
    }

    #[test]
    fn caption_commands_follow_the_maximized_state() {
        assert_eq!(
            caption_command(CaptionAction::Minimize, false),
            egui::ViewportCommand::Minimized(true)
        );
        assert_eq!(
            caption_command(CaptionAction::ToggleMaximize, false),
            egui::ViewportCommand::Maximized(true)
        );
        assert_eq!(
            caption_command(CaptionAction::ToggleMaximize, true),
            egui::ViewportCommand::Maximized(false)
        );
        assert_eq!(
            caption_command(CaptionAction::Close, false),
            egui::ViewportCommand::Close
        );
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn real_document_uses_real_page_geometry_and_text() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let mut app = PdfxiApp::new();
        assert!(
            app.open_path_text(path.to_str().expect("utf-8 fixture path")),
            "the real fixture must open"
        );
        let tab = app.state().active_tab().expect("an open tab");
        assert_eq!(tab.page_count(), 2);
        assert!(
            app.page_sizes.len() >= 2,
            "page sizes are measured from the document"
        );

        let renderer = PdfiumRenderer::from_file(&path).expect("fixture opens in PDFium");
        for (page, size) in app.page_sizes.iter().take(2).enumerate() {
            let expected_width = renderer
                .page_size(PageIndex::new(page))
                .expect("page size")
                .width_pt;
            assert!(
                (size.width_pt - expected_width).abs() < 1.0,
                "page {page} width {} vs renderer {expected_width}",
                size.width_pt
            );
        }

        app.set_find_query("lighthouse");
        assert!(
            app.find_state().matches().iter().any(|hit| hit.page() == 0),
            "lighthouse is found on page 1 from real text"
        );
        app.set_find_query("meadow");
        assert!(
            app.find_state().matches().iter().any(|hit| hit.page() == 1),
            "meadow is found on page 2 from real text"
        );
    }

    #[test]
    fn opening_a_non_pdf_shows_an_error_and_no_tab() {
        let mut app = PdfxiApp::new();
        assert!(!app.open_path_text("notes.txt"));
        assert_eq!(app.state().tab_count(), 0);
        assert!(app.open_error_banner().is_some());
        app.dismiss_open_error();
        assert!(app.open_error_banner().is_none());
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn two_real_documents_switch_and_close_independently() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let first = root.join("minimal.pdf");
        let second = root.join("text.pdf");
        let mut app = PdfxiApp::new();
        assert!(app.open_path_text(first.to_str().expect("utf-8 path")));
        assert!(app.open_path_text(second.to_str().expect("utf-8 path")));
        assert_eq!(app.state().tab_count(), 2);

        let second_id = app.state().active_tab_id().expect("second tab active");
        let ids = app.tab_strip_snapshot();
        assert_eq!(ids.len(), 2);
        let first_id = ids
            .iter()
            .map(|entry| entry.0)
            .find(|id| *id != second_id)
            .expect("first tab");
        app.activate_tab(first_id);
        assert_eq!(app.state().active_tab_id(), Some(first_id));
        assert!(app.close_tab_by_id(first_id));
        assert_eq!(app.state().tab_count(), 1);
        assert_eq!(app.state().active_tab_id(), Some(second_id));
    }

    #[test]
    fn zoom_clamps_and_fit_width_uses_the_page_width() {
        let mut app = app_with_pages(1);
        app.fit_width();
        assert_eq!(
            app.state().active_tab().map(|tab| tab.zoom()),
            Some(Zoom::FitWidth)
        );
        let wide = layout_for_state(
            app.state(),
            CanvasSize::new(800.0, 600.0),
            &[PageSize::new(612.0, 792.0)],
        )
        .expect("fit-width layout")
        .pages()[0]
            .scale;
        let narrow = layout_for_state(
            app.state(),
            CanvasSize::new(800.0, 600.0),
            &[PageSize::new(306.0, 792.0)],
        )
        .expect("fit-width layout")
        .pages()[0]
            .scale;
        assert!(
            (narrow / wide - 2.0).abs() < 0.01,
            "half the page width doubles the fit scale ({narrow} vs {wide})"
        );

        for _ in 0..200 {
            app.zoom_in();
        }
        let maximum = app
            .state()
            .active_tab()
            .expect("tab")
            .zoom()
            .scale()
            .expect("custom zoom");
        assert!(maximum <= crate::MAX_ZOOM + 1e-4, "zoom {maximum}");
        for _ in 0..400 {
            app.zoom_out();
        }
        let minimum = app
            .state()
            .active_tab()
            .expect("tab")
            .zoom()
            .scale()
            .expect("custom zoom");
        assert!(minimum >= crate::MIN_ZOOM - 1e-4, "zoom {minimum}");
    }

    #[test]
    fn page_navigation_clamps_at_the_first_and_last_page() {
        let mut app = app_with_pages(3);
        app.step_page(-1);
        assert_eq!(app.state().active_tab().expect("tab").current_page(), 0);
        app.step_page(1);
        assert_eq!(app.state().active_tab().expect("tab").current_page(), 1);
        app.step_page(1);
        assert_eq!(app.state().active_tab().expect("tab").current_page(), 2);
        app.step_page(1);
        assert_eq!(
            app.state().active_tab().expect("tab").current_page(),
            2,
            "the last page is a hard stop"
        );
        app.step_page(-1);
        assert_eq!(app.state().active_tab().expect("tab").current_page(), 1);
        app.step_page(-1);
        app.step_page(-1);
        assert_eq!(
            app.state().active_tab().expect("tab").current_page(),
            0,
            "the first page is a hard stop"
        );
    }

    #[test]
    fn every_parameterless_command_is_safe_without_a_document() {
        let mut app = PdfxiApp::new();
        let commands = [
            AppCommand::OpenDialog,
            AppCommand::CloseActiveTab,
            AppCommand::CloseOtherTabs,
            AppCommand::ActivateNextTab,
            AppCommand::ActivatePreviousTab,
            AppCommand::NextPage,
            AppCommand::PreviousPage,
            AppCommand::ZoomIn,
            AppCommand::ZoomOut,
            AppCommand::FitPage,
            AppCommand::FitWidth,
            AppCommand::ActualSize,
            AppCommand::RotateClockwise,
            AppCommand::RotateCounterclockwise,
            AppCommand::ResetRotation,
            AppCommand::ToggleFind,
            AppCommand::OpenFind,
            AppCommand::CloseFind,
            AppCommand::FindNext,
            AppCommand::FindPrevious,
            AppCommand::CopySelection,
            AppCommand::ClearSelection,
            AppCommand::ToggleTheme,
            AppCommand::StartWindowDrag,
            AppCommand::DismissOpenError,
            AppCommand::ClearOpenErrors,
        ];
        for command in commands {
            let label = command.label();
            assert!(!label.is_empty(), "every command needs a stable label");
            app.dispatch(command, None);
        }
        assert_eq!(app.state().tab_count(), 0);
        assert!(app.state().active_tab().is_none());
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn dispatched_commands_match_the_direct_view_calls() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let path_text = path.to_str().expect("utf-8 fixture path");
        let mut dispatched = PdfxiApp::new();
        let mut direct = PdfxiApp::new();
        assert!(dispatched.open_path_text(path_text));
        assert!(direct.open_path_text(path_text));

        let page = |app: &PdfxiApp| app.state().active_tab().map(|tab| tab.current_page());
        dispatched.dispatch(AppCommand::NextPage, None);
        direct.step_page(1);
        assert_eq!(page(&dispatched), page(&direct));
        dispatched.dispatch(AppCommand::PreviousPage, None);
        direct.step_page(-1);
        assert_eq!(page(&dispatched), page(&direct));

        dispatched.dispatch(AppCommand::ZoomIn, None);
        direct.zoom_in();
        assert_eq!(
            dispatched.state().active_tab().map(|tab| tab.zoom()),
            direct.state().active_tab().map(|tab| tab.zoom())
        );

        dispatched.dispatch(AppCommand::RotateClockwise, None);
        direct.rotate_clockwise();
        assert_eq!(
            dispatched.state().active_tab().map(|tab| tab.rotation()),
            direct.state().active_tab().map(|tab| tab.rotation())
        );
    }

    #[test]
    fn capability_registry_gates_command_bar_commands() {
        let labels = |caps: Capabilities| -> Vec<&'static str> {
            shell::capabilities::command_bar_features(caps)
                .into_iter()
                .map(|button| button.command.label())
                .collect()
        };
        let hidden = labels(Capabilities::none());
        for command in [
            "edit-document",
            "comment",
            "highlight",
            "request-signature",
            "organize",
            "export",
            "ai-assistant",
        ] {
            assert!(!hidden.contains(&command), "{command} must be hidden");
        }
        let comments = labels(Capabilities::none().with(Capability::Comments));
        assert!(!comments.contains(&"edit-document"));
        assert!(comments.contains(&"comment"));
        assert!(comments.contains(&"highlight"));
        let edit = labels(Capabilities::none().with(Capability::Edit));
        assert!(edit.contains(&"edit-document"));
        let signing = labels(Capabilities::none().with(Capability::Signing));
        // BUG-017: the top-bar tile is a navigation entry point for the
        // signature-request form, not the card's certificate-signing action.
        assert!(signing.contains(&"request-signature"));
        assert!(!signing.contains(&"sign"));
        let export = labels(Capabilities::none().with(Capability::Export));
        assert!(export.contains(&"organize"));
        assert!(export.contains(&"export"));
        let ai = labels(Capabilities::none().with(Capability::AssistantConnect));
        assert!(
            ai.contains(&"ai-assistant"),
            "the assistant pill is reachable before a service exists"
        );
        let conversation = labels(Capabilities::none().with(Capability::AiAssistant));
        assert!(
            !conversation.contains(&"ai-assistant"),
            "the conversation capability does not own the placement; the connect entry does"
        );
    }

    #[test]
    fn tools_search_filters_enabled_rows_by_substring() {
        let all = Capabilities::none()
            .with(Capability::Comments)
            .with(Capability::Forms)
            .with(Capability::Export)
            .with(Capability::Protect);
        let rows = shell::capabilities::tool_rows_for(all, "sign");
        assert!(!rows.is_empty());
        assert!(
            rows.iter()
                .all(|row| row.label.to_lowercase().contains("sign"))
        );
        assert!(rows.iter().any(|row| row.label == "Fill & Sign"));
        assert!(shell::capabilities::tool_rows_for(all, "zzz").is_empty());
        let available = shell::capabilities::tool_rows_for(Capabilities::available(), "");
        assert!(available.iter().any(|row| row.label == "Comment"));
        assert!(
            available.iter().any(|row| row.label == "Edit PDF"),
            "Edit PDF ships, so its row must be reachable from the installed tools panel"
        );
    }

    #[test]
    fn available_capabilities_list_every_shipped_tool() {
        let labels: Vec<&str> = shell::capabilities::tool_rows_for(Capabilities::available(), "")
            .into_iter()
            .map(|row| row.label)
            .collect();
        assert_eq!(
            labels,
            vec![
                "Edit PDF",
                "Comment",
                "Fill & Sign",
                "Place signature",
                "Request signature",
                "Organize Pages",
                "Export PDF",
                "Convert to PDF",
                "Combine Files",
                "Protect PDF",
                "Redact",
                "AI Assistant",
                "Document properties",
            ],
            "an open document must reach every shipped tool through the enabled set"
        );
    }

    #[test]
    fn page_number_box_validates_without_changing_the_page() {
        let mut app = app_with_pages(12);
        assert!(app.submit_page_number("3"));
        assert_eq!(app.state().active_tab().expect("tab").current_page(), 2);
        assert!(!app.submit_page_number("0"));
        assert_eq!(app.state().active_tab().expect("tab").current_page(), 2);
        assert!(!app.submit_page_number("abc"));
        assert_eq!(app.state().active_tab().expect("tab").current_page(), 2);
        assert!(!app.submit_page_number("13"));
        assert_eq!(app.state().active_tab().expect("tab").current_page(), 2);
    }

    #[test]
    fn bottom_bar_zoom_choices_apply_through_dispatch() {
        let mut app = app_with_pages(3);
        app.dispatch(AppCommand::FitWidth, None);
        assert_eq!(
            app.state().active_tab().map(|tab| tab.zoom()),
            Some(Zoom::FitWidth)
        );
        app.dispatch(AppCommand::ActualSize, None);
        assert_eq!(
            app.state().active_tab().map(|tab| tab.zoom()),
            Some(Zoom::custom(DEFAULT_ZOOM))
        );
    }

    #[test]
    fn tools_panel_state_round_trips_through_shell_settings() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("pdfxi-shell-prefs-{}-{unique}", std::process::id()));
        let path = dir.join("shell.toml");
        let mut app = PdfxiApp::new();
        app.shell_prefs_path = Some(path.clone());
        let before = app.tools_open;
        app.dispatch(AppCommand::ToggleTools, None);
        assert_eq!(app.tools_open, !before);
        let saved = shell::preferences::load(&path);
        assert_eq!(saved.tools_open, app.tools_open);
        app.dispatch(AppCommand::ToggleTools, None);
        assert_eq!(app.tools_open, before);
        let saved = shell::preferences::load(&path);
        assert_eq!(saved.tools_open, app.tools_open);
        assert!(shell::preferences::ShellPreferences::default().tools_open);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rail_entries_follow_their_capabilities() {
        let available = shell::capabilities::rail_items(Capabilities::available());
        assert!(available.contains(&RailItem::Files));
        assert!(available.contains(&RailItem::Starred));
        assert!(!available.contains(&RailItem::Shared));
        let with_shared =
            shell::capabilities::rail_items(Capabilities::available().with(Capability::Shared));
        assert!(with_shared.contains(&RailItem::Shared));
    }

    #[test]
    fn avatar_initials_use_up_to_two_words() {
        assert_eq!(library::initials("Ada Lovelace"), "AL");
        assert_eq!(library::initials("prince"), "P");
        assert_eq!(library::initials("   "), "P");
        // A fresh install uses the neutral author, not the OS account name.
        assert_eq!(settings::default_display_name(), "Reader");
        let app = PdfxiApp::new();
        assert_eq!(app.display_name(), "Reader");
        assert_eq!(app.initials(), "R");
    }

    #[test]
    fn help_window_opens_through_a_command() {
        let mut app = PdfxiApp::new();
        assert!(!app.help_open());
        app.dispatch(AppCommand::OpenHelp, None);
        assert!(app.help_open());
        app.dispatch(AppCommand::CloseHelp, None);
        assert!(!app.help_open());
    }

    #[test]
    fn help_window_opens_through_the_launch_flag() {
        for flag in ["--open-help", "--help-window"] {
            let launch = settings::parse_launch_arguments(&[flag.to_owned()]);
            let mut app = PdfxiApp::new();
            assert!(!app.help_open(), "a fresh shell starts closed");
            app.apply_launch_help(launch.open_help);
            assert!(app.help_open(), "{flag} opens the help window at startup");
        }

        // Without the flag startup leaves the window closed.
        let plain = PdfxiApp::new();
        assert!(!plain.help_open());
    }

    /// Run one keyboard frame containing `key` with `modifiers` held.
    fn keyboard_frame(app: &mut PdfxiApp, key: Key, modifiers: egui::Modifiers) {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput {
            modifiers,
            ..Default::default()
        };
        input.events.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        });
        let _ = ctx.run(input, |ctx| app.handle_keyboard(ctx));
    }

    #[test]
    fn f1_opens_the_help_window() {
        let mut app = PdfxiApp::new();
        assert!(!app.help_open());
        keyboard_frame(&mut app, Key::F1, egui::Modifiers::NONE);
        assert!(app.help_open(), "F1 opens the existing Help window");
        assert_eq!(app.help_topic(), None, "F1 opens Help at the top");

        // The shortcuts that carry Ctrl or Shift are not the help path.
        for modifiers in [egui::Modifiers::CTRL, egui::Modifiers::SHIFT] {
            let mut app = PdfxiApp::new();
            keyboard_frame(&mut app, Key::F1, modifiers);
            assert!(
                !app.help_open(),
                "{modifiers:?}+F1 must not open the help window"
            );
        }
    }

    #[test]
    fn closing_help_forgets_the_topic_and_a_plain_reopen_starts_at_the_top() {
        let mut app = PdfxiApp::new();
        assert_eq!(app.help_topic, None);
        app.open_help_topic(HelpTopic::RequestSignature);
        assert!(app.help_open(), "a topic opens the window");
        assert_eq!(app.help_topic, Some(HelpTopic::RequestSignature));
        assert!(app.help_scroll_pending);

        app.dispatch(AppCommand::CloseHelp, None);
        assert!(!app.help_open());
        assert_eq!(
            app.help_topic, None,
            "CloseHelp must clear the selected topic, not just hide the window"
        );
        assert!(!app.help_scroll_pending, "the pending scroll is dropped");

        // A later plain open must not re-highlight the forgotten topic.
        app.dispatch(AppCommand::OpenHelp, None);
        assert!(app.help_open());
        assert_eq!(app.help_topic, None, "a plain reopen starts at the top");
        assert!(!app.help_scroll_pending);
    }

    #[test]
    fn leaving_presentation_forgets_the_help_topic() {
        let mut app = PdfxiApp::new();
        let ctx = egui::Context::default();
        app.open_help_topic(HelpTopic::Comments);
        app.presentation = true;
        app.exit_presentation(&ctx);
        assert!(!app.presentation);
        assert!(!app.help_open());
        assert_eq!(app.help_topic, None);
        assert!(!app.help_scroll_pending);
    }

    /// BUG-014/F1: a focused text field must not swallow the global help key.
    #[test]
    fn f1_opens_help_while_a_text_field_has_focus() {
        use egui_kittest::Harness;
        let mut app = PdfxiApp::new();
        app.signature_place.typed.clear();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(500.0, 220.0))
            .build_state(
                |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut app.signature_place.typed)
                                .hint_text("Focused field"),
                        );
                        response.request_focus();
                    });
                    app.handle_keyboard(ctx);
                },
                app,
            );
        harness.run();
        assert!(
            harness.ctx.wants_keyboard_input(),
            "the text field owns the keyboard before F1"
        );
        harness.event(egui::Event::Key {
            key: Key::F1,
            physical_key: Some(Key::F1),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
        assert!(
            harness.state().help_open(),
            "F1 still opens Help with a focused text field"
        );
        assert_eq!(
            harness.state().help_topic,
            None,
            "F1 opens Help at the top, not at a stale topic"
        );
    }

    #[test]
    fn presentation_keys_map_to_navigation_with_escape_winning() {
        let none = egui::Modifiers::NONE;
        assert_eq!(
            presentation_command_for(egui::Key::ArrowRight, none),
            Some(PresentationCommand::Next)
        );
        assert_eq!(
            presentation_command_for(egui::Key::Space, none),
            Some(PresentationCommand::Next),
            "space advances"
        );
        assert_eq!(
            presentation_command_for(egui::Key::PageDown, none),
            Some(PresentationCommand::Next)
        );
        assert_eq!(
            presentation_command_for(egui::Key::ArrowUp, none),
            Some(PresentationCommand::Previous),
            "the up arrow behaves like left"
        );
        assert_eq!(
            presentation_command_for(egui::Key::Home, none),
            Some(PresentationCommand::First)
        );
        assert_eq!(
            presentation_command_for(egui::Key::End, none),
            Some(PresentationCommand::Last)
        );
        assert_eq!(
            presentation_command_for(egui::Key::Escape, none),
            Some(PresentationCommand::Exit)
        );
        assert_eq!(
            presentation_command_for(egui::Key::A, none),
            Some(PresentationCommand::ToggleAutoAdvance)
        );
        assert_eq!(
            presentation_command_for(egui::Key::A, egui::Modifiers::CTRL),
            None,
            "Ctrl+A stays with focused widgets"
        );
        assert_eq!(
            presentation_command_for(egui::Key::ArrowRight, egui::Modifiers::ALT),
            None,
            "Alt+Right is not a presentation command"
        );
        assert_eq!(
            presentation_command_for(egui::Key::B, none),
            None,
            "an unrelated key is left alone"
        );
    }

    #[test]
    fn presentation_mode_starts_on_the_active_page_and_exits_from_the_model() {
        let mut app = app_with_pages(4);
        app.apply_launch_presentation(true);
        assert!(app.is_presenting());
        // The model is built on the first frame; the helper is the same one.
        let model = PdfxiApp::presentation_model_at(4, 2).expect("four pages is not empty");
        assert_eq!(model.current_page(), 2);
        assert_eq!(model.len(), 4);

        app.presentation_model = Some(model);
        assert!(
            !app.apply_presentation_command(PresentationCommand::Next, &egui::Context::default())
        );
        assert_eq!(
            app.presentation_model
                .as_ref()
                .map(PresentationModel::current_page),
            Some(3)
        );
        assert_eq!(
            app.state()
                .active_tab()
                .map(crate::DocumentTab::current_page),
            Some(3),
            "the shell follows the presented slide"
        );
        assert!(
            app.apply_presentation_command(PresentationCommand::Exit, &egui::Context::default())
        );
        assert!(!app.is_presenting());
        assert!(app.presentation_model.is_none());
    }

    #[test]
    fn copy_event_is_recognized_from_the_platform_chord() {
        // egui-winit delivers Ctrl+C as `Event::Copy` and drops `Key::C`.
        assert!(copy_requested(&[egui::Event::Copy], false, false));
    }

    #[test]
    fn a_focused_text_field_keeps_its_own_copy() {
        assert!(!copy_requested(&[egui::Event::Copy], true, true));
    }

    #[test]
    fn unrelated_events_do_not_copy() {
        assert!(!copy_requested(&[], false, false));
        assert!(!copy_requested(&[egui::Event::Copy], false, true));
        assert!(copy_requested(&[], true, false));
    }

    #[test]
    fn wheel_down_scrolls_toward_later_content() {
        let start = CanvasPoint::new(10.0, 100.0);
        // Windows/egui report wheel-down as a negative delta; the viewport must
        // move toward later content, not back to the previous page.
        let down = canvas_scroll_from_wheel(start, egui::vec2(0.0, -40.0));
        assert!((down.x - 10.0).abs() < 1e-6);
        assert!((down.y - 140.0).abs() < 1e-6);
        let up = canvas_scroll_from_wheel(down, egui::vec2(0.0, 40.0));
        assert!((up.y - start.y).abs() < 1e-6);
        let right = canvas_scroll_from_wheel(start, egui::vec2(-25.0, 0.0));
        assert!((right.x - 35.0).abs() < 1e-6);
    }

    #[test]
    fn zoom_keeps_the_canvas_point_under_the_pointer() {
        let scroll = CanvasPoint::new(100.0, 200.0);
        let pointer = egui::vec2(150.0, 80.0);
        let next = zoom_anchored_scroll(scroll, pointer, 0.0, 0.0, 2.0);
        // The canvas point under the pointer was (250, 280); the scroll
        // compensates so it stays under the same screen position.
        assert!((next.x - 350.0).abs() < 1e-3, "x was {}", next.x);
        assert!((next.y - 480.0).abs() < 1e-3, "y was {}", next.y);
        assert!(((next.x + pointer.x) - 2.0 * (scroll.x + pointer.x)).abs() < 1e-3);
        assert!(((next.y + pointer.y) - 2.0 * (scroll.y + pointer.y)).abs() < 1e-3);
    }

    #[test]
    fn zoom_out_uses_the_new_centring_padding() {
        let scroll = CanvasPoint::new(40.0, 60.0);
        let pointer = egui::vec2(120.0, 90.0);
        let next = zoom_anchored_scroll(scroll, pointer, 0.0, 30.0, 0.5);
        assert!((next.x - (0.5 * 160.0 - 120.0 + 30.0)).abs() < 1e-3);
        assert!((next.y - (0.5 * 150.0 - 90.0)).abs() < 1e-3);
    }

    #[test]
    fn canvas_pad_only_centres_content_that_fits() {
        let wide = CanvasSize::new(1200.0, 900.0);
        let narrow = CanvasSize::new(400.0, 900.0);
        let sizes = [PageSize::new(612.0, 792.0)];
        let fitting = CanvasLayout::standard_rotated(
            ViewMode::SinglePage,
            Zoom::custom(0.5),
            wide,
            &sizes,
            Rotation::Deg0,
        );
        let filling = CanvasLayout::standard_rotated(
            ViewMode::SinglePage,
            Zoom::custom(1.0),
            narrow,
            &sizes,
            Rotation::Deg0,
        );
        assert!(canvas_pad_x(&fitting, wide) > 0.0);
        assert_eq!(canvas_pad_x(&filling, narrow), 0.0);
    }

    #[test]
    fn central_error_slots_include_pair_and_signing_typed_errors() {
        let mut app = PdfxiApp::new();
        app.assistant.set_pair_inputs(String::new(), String::new());
        app.assistant.begin_explicit();
        app.signing.identity_error = Some("choose a container".to_owned());
        app.signing.verification_error = Some("verification failed".to_owned());
        app.signing.tracker_error = Some("mail client failed".to_owned());

        let slots = app.error_slots();
        for (name, event) in [
            ("assistant-pair", FailureEvent::AssistantFailed),
            ("signing-identity", FailureEvent::SignFailed),
            ("signing-verification", FailureEvent::SignFailed),
            ("signing-request", FailureEvent::SignFailed),
        ] {
            assert!(
                slots.iter().any(|(slot, slot_event, present)| *slot == name
                    && *slot_event == event
                    && *present),
                "missing error slot {name}"
            );
        }
    }

    #[test]
    fn the_central_watcher_logs_a_pair_error_once() {
        let dir = crate::test_scratch::folder("error-slots");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        app.assistant.set_pair_inputs(String::new(), String::new());
        app.assistant.begin_explicit();
        assert!(
            app.sync_app_log_errors()
                .contains(&FailureEvent::AssistantFailed),
            "the pair error is logged by the central watcher"
        );
        assert!(
            app.sync_app_log_errors().is_empty(),
            "a visible slot is not logged twice"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clean_window_close_records_a_stop_before_exit() {
        let dir = crate::test_scratch::folder("clean-close");
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        app.finish_clean_window_close();
        app.flush_app_log();
        let text = std::fs::read_to_string(dir.join(crate::app_log::LOG_FILE_NAME))
            .expect("the app log is written");
        assert!(
            text.lines()
                .any(|line| line.contains("\"message\":\"App stopped\"")),
            "the clean close writes App stopped before the process exits"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-097: the caption Close command sets the platform-close flag. The
    /// headless-reachable funnel just before `process::exit` must erase the
    /// typed Protect and Sign secrets; unlike `Drop`, the exit runs none.
    #[test]
    fn the_platform_close_funnel_erases_typed_protect_and_sign_secrets() {
        let mut app = PdfxiApp::new();
        app.protect.user_password = "B097-user-sentinel".to_owned();
        app.protect.owner_password = "B097-owner-sentinel".to_owned();
        app.protect.remove_password = "B097-remove-sentinel".to_owned();
        app.signing.password = "B097-pfx-sentinel".to_owned();

        app.dispatch(AppCommand::Caption(CaptionAction::Close), None);
        assert!(
            app.request_platform_close,
            "the caption Close requests a platform close"
        );
        assert!(app.resolve_window_close(), "the close is accepted");
        assert!(app.protect.user_password.is_empty());
        assert!(app.protect.owner_password.is_empty());
        assert!(app.protect.remove_password.is_empty());
        assert!(
            app.signing.password.is_empty(),
            "the signing container password is scrubbed before exit"
        );
        let rendered = format!("{:?}", app.protect);
        assert!(!rendered.contains("B097"));
    }

    /// BUG-097: a clean platform close accepted in the same frame calls the
    /// same erasure before eframe exits, so a drop is not required.
    #[test]
    fn a_clean_platform_close_erases_typed_secrets_before_exit() {
        let mut app = PdfxiApp::new();
        app.protect.user_password = "B097-user-sentinel".to_owned();
        app.signing.password = "B097-pfx-sentinel".to_owned();
        app.finish_clean_window_close();
        assert!(app.protect.user_password.is_empty());
        assert!(app.signing.password.is_empty());
    }

    /// BUG-097: the post-prompt close path sets `request_window_close`, which
    /// folds into the platform funnel and erases the same secrets.
    #[test]
    fn the_post_prompt_close_funnel_erases_typed_protect_secrets() {
        let mut app = PdfxiApp::new();
        app.protect.user_password = "B097-user-sentinel".to_owned();
        app.signing.password = "B097-pfx-sentinel".to_owned();
        app.request_window_close = true;
        assert!(app.resolve_window_close());
        assert!(app.protect.user_password.is_empty());
        assert!(app.signing.password.is_empty());
    }

    #[test]
    fn drop_waits_for_ocr_before_writing_the_clean_marker() {
        let dir = std::env::temp_dir().join(format!(
            "pdfxi-t0509-drop-order-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        let pid = std::process::id();
        let marker = dir.join(format!("diagnose-running-{pid}.json"));

        let (started_tx, started_rx) = std::sync::mpsc::channel();
        app.install_blocking_ocr_for_test(Duration::from_millis(400), started_tx);

        let monitor_marker = marker.clone();
        let monitor = std::thread::spawn(move || {
            started_rx
                .recv()
                .expect("the OCR worker observed cancellation");
            std::fs::read_to_string(&monitor_marker)
                .map(|text| text.contains("clean=true"))
                .unwrap_or(false)
        });

        drop(app);
        let during_cleanup = monitor.join().expect("join the marker monitor");
        assert!(
            !during_cleanup,
            "Drop must not write the clean marker before the OCR wait completes"
        );
        let text = std::fs::read_to_string(&marker).expect("the clean marker after Drop");
        assert!(text.contains("clean=true"), "the marker is cleanly stopped");
        assert!(text.contains("session="), "the marker is complete");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-110: a clean close already waits for the OCR worker and takes the
    /// job. The `Drop` that follows must not wait for that same worker a second
    /// time. The worker is held past the close's 2 s bound, so it is still live
    /// when `finish_clean_window_close` returns; only taking the job makes the
    /// following `Drop` immediate.
    #[test]
    fn drop_after_a_clean_close_does_not_wait_for_ocr_twice() {
        let dir = std::env::temp_dir().join(format!(
            "pdfxi-bug110-drop-once-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        app.install_blocking_ocr_for_test(Duration::from_millis(2500), started_tx);

        app.finish_clean_window_close();
        // A second explicit wait would now find no owned job; the timing below
        // proves `Drop` takes that same fast path instead of joining again.
        let started = std::time::Instant::now();
        drop(app);
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(200),
            "Drop waited for OCR a second time: {elapsed:?}"
        );
        started_rx
            .try_recv()
            .expect("the worker observed cancellation during the close");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clean_os_close_writes_the_marker_only_after_the_ocr_wait() {
        let dir = std::env::temp_dir().join(format!(
            "pdfxi-t0509-close-order-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = PdfxiApp::new();
        app.set_app_log_directory(dir.clone());
        let pid = std::process::id();
        let marker = dir.join(format!("diagnose-running-{pid}.json"));

        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (checked_tx, checked_rx) = std::sync::mpsc::channel();
        let monitor_marker = marker.clone();
        let monitor = std::thread::spawn(move || {
            entered_rx.recv().expect("the cleanup stage was entered");
            let during_cleanup = std::fs::read_to_string(&monitor_marker)
                .map(|text| text.contains("clean=true"))
                .unwrap_or(false);
            checked_tx.send(during_cleanup).expect("report the check");
        });

        app.finish_clean_window_close_after(|app| {
            // This is the up-to-2 s OCR wait. The monitor checks the marker
            // while this stage is still running.
            let _ = app.cancel_ocr_and_wait(Duration::from_secs(2));
            entered_tx.send(()).expect("signal the cleanup stage");
            let during_cleanup = checked_rx.recv().expect("wait for the check");
            assert!(
                !during_cleanup,
                "the clean marker must not exist before cleanup completes"
            );
        });
        monitor.join().expect("join the marker monitor");

        let text = std::fs::read_to_string(&marker).expect("the clean marker after cleanup");
        assert!(text.contains("clean=true"), "the marker is cleanly stopped");
        assert!(text.contains("session="), "the marker is complete");
        app.flush_app_log();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-113: a question opened by a title/bar click must close an already
    /// showing foreground popup in the same frame. The keyboard path is caught
    /// before the shell draws; a click happens while the shell is drawing, so the
    /// transition check must also run when the click has opened the question.
    #[test]
    fn a_bar_click_question_closes_the_open_popup_in_the_same_frame() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;

        let mut app = PdfxiApp::new();
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        app.open_document(&path);
        app.active_rail = crate::ui::shell::capabilities::RailItem::AiAssistant;
        app.tools_open = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 400.0))
            .with_pixels_per_point(1.0)
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.state_mut().dispatch(AppCommand::ActualSize, None);
        harness.run_steps(6);
        assert!(
            harness.state().modal_open().is_none(),
            "precondition: no question is open"
        );
        let closed_count = harness.query_all_by_label("Single Page").count();
        harness.get_by_label("More view options").click();
        harness.run_steps(3);
        assert!(
            harness.query_all_by_label("Single Page").count() > closed_count,
            "precondition: the More menu is showing"
        );

        harness.get_by_label("Print").click();
        harness.run_steps(1);
        assert_eq!(
            harness.state().modal_open(),
            Some(keyboard::ModalKind::PrintPanel),
            "the toolbar Print click opened the print question"
        );
        assert_eq!(
            harness.query_all_by_label("Single Page").count(),
            closed_count,
            "the More menu stayed above the scrim in the frame the question opened"
        );
    }

    /// D-03: the shell keeps the DESIGN.md 8.1 contract at every display
    /// scale: the class follows the window width, no panel docks where the
    /// class forbids it, the canvas never falls below 320 points, and every
    /// recorded region - rail, canvas, drawer body and each present drawer -
    /// is non-negative and inside the drawn viewport, with the canvas clear of
    /// the rail.
    #[test]
    fn shell_layout_is_resilient_across_widths_and_dpis() {
        use egui_kittest::Harness;

        let metrics_of = |harness: &Harness<'_, PdfxiApp>| -> ShellLayoutMetrics {
            harness
                .ctx
                .data(|data| data.get_temp::<ShellLayoutMetrics>(egui::Id::new(SHELL_METRICS_ID)))
                .expect("the shell records its layout")
        };
        for pixels_per_point in [1.0_f32, 1.5, 2.0] {
            for (width, height) in [
                (533.0_f32, 267.0_f32),
                (800.0, 512.0),
                (1024.0, 768.0),
                (1280.0, 800.0),
                (1600.0, 900.0),
            ] {
                let mut app = PdfxiApp::new();
                app.state.open_tab("layout-test.pdf");
                app.active_rail = RailItem::Pages;
                app.tools_open = true;
                let mut harness = Harness::builder()
                    .with_size(egui::vec2(width, height))
                    .with_pixels_per_point(pixels_per_point)
                    .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
                harness.run_steps(3);

                let drawn = metrics_of(&harness);
                let context = format!("{width}x{height} at {pixels_per_point}x");
                assert_eq!(
                    drawn.class,
                    viewport::ViewportClass::from_width(width),
                    "{context}"
                );
                assert_eq!(drawn.viewport.width(), width, "{context}");
                assert_eq!(drawn.rail.width(), metrics::RAIL, "{context}");
                let mut regions: Vec<(&str, egui::Rect)> = vec![
                    ("rail", drawn.rail),
                    ("canvas", drawn.canvas),
                    ("body", drawn.body),
                ];
                if let Some(drawer) = drawn.pages_drawer {
                    regions.push(("pages drawer", drawer));
                }
                if let Some(drawer) = drawn.tools_drawer {
                    regions.push(("tools drawer", drawer));
                }
                for (name, rect) in regions {
                    assert!(
                        rect.width() >= 0.0 && rect.height() >= 0.0,
                        "{context}: {name} is negative {rect:?}"
                    );
                    assert!(
                        drawn.viewport.contains_rect(rect),
                        "{context}: {name} {rect:?} escapes {:?}",
                        drawn.viewport
                    );
                }
                // A drawer is a floating side panel: it never leaves the body
                // beside the rail that it belongs to.
                for drawer in [drawn.pages_drawer, drawn.tools_drawer]
                    .into_iter()
                    .flatten()
                {
                    assert!(
                        drawn.body.contains_rect(drawer),
                        "{context}: drawer {drawer:?} escapes the body {:?}",
                        drawn.body
                    );
                }
                assert_eq!(
                    drawn.pages_drawer.is_some(),
                    drawn.pages == viewport::PanelPlacement::Drawer,
                    "{context}: a Drawer placement must record its drawer rect"
                );
                assert_eq!(
                    drawn.tools_drawer.is_some(),
                    drawn.tools == viewport::PanelPlacement::Drawer,
                    "{context}: a Drawer placement must record its drawer rect"
                );
                assert!(
                    drawn.canvas.left() >= drawn.rail.right() - 0.5,
                    "{context}: the canvas overlaps the rail"
                );
                assert!(
                    drawn.canvas.width() >= metrics::MIN_CANVAS,
                    "{context}: canvas {} is below the 320 pt minimum",
                    drawn.canvas.width()
                );
                let docked = |placement: viewport::PanelPlacement| {
                    usize::from(placement == viewport::PanelPlacement::Docked)
                };
                match drawn.class {
                    viewport::ViewportClass::Compact | viewport::ViewportClass::Minimum => {
                        assert_eq!(
                            drawn.pages,
                            viewport::PanelPlacement::Drawer,
                            "{context}: pages must be a drawer"
                        );
                        assert_eq!(
                            drawn.tools,
                            viewport::PanelPlacement::Drawer,
                            "{context}: tools must be a drawer"
                        );
                    }
                    viewport::ViewportClass::Narrow => assert_eq!(
                        docked(drawn.pages) + docked(drawn.tools),
                        1,
                        "{context}: Narrow docks exactly one panel"
                    ),
                    viewport::ViewportClass::Standard | viewport::ViewportClass::Wide => {
                        assert_eq!(drawn.pages, viewport::PanelPlacement::Docked, "{context}");
                        assert_eq!(drawn.tools, viewport::PanelPlacement::Docked, "{context}");
                    }
                }
            }
        }
    }

    /// D-03 review: at the Compact size a drawer never paints past its own
    /// rect, and its panel scroll viewport stays inside it, above the bottom
    /// bar. Drawers fill the body beside the rail.
    #[test]
    fn drawers_stay_inside_the_body_and_clip_their_content() {
        use egui_kittest::Harness;

        let mut app = PdfxiApp::new();
        app.state.open_tab("drawer-clip.pdf");
        app.active_rail = RailItem::Pages;
        app.tools_open = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(533.0, 267.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(3);

        let drawn = harness
            .ctx
            .data(|data| data.get_temp::<ShellLayoutMetrics>(egui::Id::new(SHELL_METRICS_ID)))
            .expect("the shell records its layout");
        for drawer in [drawn.pages_drawer, drawn.tools_drawer]
            .into_iter()
            .flatten()
        {
            assert!(
                drawn.body.contains_rect(drawer),
                "drawer {drawer:?} must stay inside the body {:?}",
                drawn.body
            );
            assert!(drawer.width() >= 80.0, "drawer {drawer:?} is a sliver");
        }
        let rows = crate::ui::shell::tools_panel::rows_metrics(&harness.ctx)
            .expect("the tools panel records its rows metrics");
        let tools = drawn.tools_drawer.expect("the tools drawer is drawn");
        assert!(
            tools.contains_rect(rows.panel),
            "the tools content box {:?} must stay inside the drawer {tools:?}",
            rows.panel
        );
        assert!(
            tools.contains_rect(rows.viewport),
            "the tools scroll viewport {:?} (content box {:?}) must stay inside the drawer {tools:?}",
            rows.viewport,
            rows.panel
        );
        assert!(
            rows.viewport.height() > 0.0,
            "the tools drawer must still offer a scroll viewport at 533x267"
        );
    }

    /// BUG-223: the Pages drawer grew over the toolbars and took their clicks.
    #[cfg(feature = "pdfium")]
    #[test]
    fn a_short_drawer_stays_off_the_bars_and_scrolls() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;

        for (find, drawer) in [
            (false, "shell_pages_drawer"),
            (true, "shell_pages_drawer"),
            (false, "shell_tools_drawer"),
            (true, "shell_tools_drawer"),
        ] {
            let pages = drawer == "shell_pages_drawer";
            let mut app = PdfxiApp::new();
            app.open_document(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/multipage-10.pdf"),
            );
            app.active_rail = RailItem::Pages;
            app.pages_drawer_closed = !pages;
            app.tools_open = !pages;
            app.find_open = find;
            app.shell_prefs.reduce_motion = true;
            let mut harness = Harness::builder()
                .with_size(egui::vec2(533.0, 267.0))
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(4);
            let drawn = harness
                .ctx
                .data(|data| data.get_temp::<ShellLayoutMetrics>(egui::Id::new(SHELL_METRICS_ID)))
                .expect("the shell records its layout");
            let area = harness
                .ctx
                .memory(|memory| memory.area_rect(egui::Id::new(drawer)))
                .expect("the drawer is drawn");
            let at = format!("{drawer} {area:?}, find {find}, body {:?}", drawn.body);
            assert!(drawn.body.expand(0.5).contains_rect(area), "{at}");
            assert!(area.height() >= 30.0, "{at}");
            // No bar is under the drawer's layer.
            for y in 0..267_u16 {
                let pos = egui::pos2(area.center().x, f32::from(y) + 0.5);
                let layer = harness.ctx.layer_id_at(pos).map(|layer| layer.id);
                assert!(
                    area.contains(pos) || layer != Some(egui::Id::new(drawer)),
                    "the drawer takes clicks at {pos:?}: {at}"
                );
            }
            // Nothing of the drawer is painted over a bar either.
            let titles: Vec<egui::Rect> = harness
                .output()
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text().contains("ookmarks") => {
                        Some(text.visual_bounding_rect().intersect(clipped.clip_rect))
                    }
                    _ => None,
                })
                .filter(|shown| shown.is_positive())
                .collect();
            assert!(
                titles.iter().all(|shown| area.contains_rect(*shown)),
                "painted outside at {titles:?}: {at}"
            );
            if pages {
                // The wheel reaches the last page and the last bookmark button.
                // With Find open the panel shows only the bookmarks (T-0515).
                let in_view = |harness: &Harness<'_, PdfxiApp>, label: &str| {
                    harness.query_all_by_label(label).any(|node| {
                        let shown = node.rect().intersect(area);
                        shown.width() > 10.0 && shown.height() > 10.0
                    })
                };
                let mut wanted = vec!["Move down"];
                if !find {
                    wanted.push("Page 10");
                }
                for label in &wanted {
                    assert!(!in_view(&harness, label), "{label} does not fit: {at}");
                }
                for _ in 0..80 {
                    harness.hover_at(area.center());
                    harness.event(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -30.0),
                        modifiers: egui::Modifiers::NONE,
                    });
                    harness.run_steps(2);
                    wanted.retain(|label| !in_view(&harness, label));
                }
                assert!(wanted.is_empty(), "{wanted:?} cannot be reached: {at}");
            }
        }
    }

    /// BUG-190: the page faded in only the first time a tab was shown.
    #[test]
    fn every_tab_switch_fades_in_again() {
        use egui_kittest::Harness;

        for reduced in [false, true] {
            let mut app = PdfxiApp::new();
            app.shell_prefs.reduce_motion = reduced;
            let a = app.state.open_tab("a.pdf");
            let b = app.state.open_tab("b.pdf");
            let mut harness = Harness::builder()
                .with_size(egui::vec2(1200.0, 800.0))
                .with_step_dt(1.0 / 60.0)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(30);
            for tab in [a, b, a, b] {
                harness.state_mut().activate_tab(tab);
                let mut fades = Vec::new();
                for _ in 0..20 {
                    harness.step();
                    fades.push(
                        harness
                            .ctx
                            .data(|data| data.get_temp::<f32>(egui::Id::new("pdfxi.tab-fade")))
                            .expect("the page is drawn"),
                    );
                }
                if reduced {
                    assert!(fades.iter().all(|fade| *fade == 1.0), "{fades:?}");
                } else {
                    assert!(fades[0] < 0.5, "{tab}: {fades:?}");
                    assert!(fades.windows(2).all(|pair| pair[0] <= pair[1]), "{fades:?}");
                    assert_eq!(fades[19], 1.0, "it ends and is not repeated");
                }
            }
        }
    }

    /// BUG-187: crossing a width class moves a panel between its dock and its
    /// drawer. Both use the same body, so only one may be drawn per frame.
    #[test]
    fn a_panel_is_never_docked_and_a_drawer_in_the_same_frame() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;

        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/text-hello.pdf");
        for reduced in [false, true] {
            let mut app = PdfxiApp::new();
            app.open_document(&fixture);
            app.active_rail = RailItem::Pages;
            app.tools_open = true;
            app.shell_prefs.reduce_motion = reduced;
            let mut harness = Harness::builder()
                .with_size(egui::vec2(900.0, 700.0))
                .with_step_dt(1.0 / 60.0)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(30);

            // Pages docks at 1100, tools at 1300; then back, then Home at 1100,
            // which hides Pages and docks Tools without a resize.
            for (width, rail) in [
                (1100.0, RailItem::Pages),
                (1300.0, RailItem::Pages),
                (1100.0, RailItem::Pages),
                (900.0, RailItem::Pages),
                (1100.0, RailItem::Pages),
                (1100.0, RailItem::Home),
                (1100.0, RailItem::Pages),
            ] {
                harness.set_size(egui::vec2(width, 700.0));
                harness.state_mut().active_rail = rail;
                for frame in 0..30 {
                    harness.step();
                    let drawn = harness
                        .ctx
                        .data(|data| {
                            data.get_temp::<ShellLayoutMetrics>(egui::Id::new(SHELL_METRICS_ID))
                        })
                        .expect("the shell records its layout");
                    let docked = viewport::PanelPlacement::Docked;
                    let at = format!("reduced {reduced}, {width}, frame {frame}");
                    assert!(
                        drawn.pages != docked || drawn.pages_drawer.is_none(),
                        "{at}: Pages is drawn twice"
                    );
                    assert!(
                        drawn.tools != docked || drawn.tools_drawer.is_none(),
                        "{at}: Tools is drawn twice"
                    );
                    if rail == RailItem::Pages {
                        assert_eq!(
                            harness.query_all_by_label("Pages (1)").count(),
                            1,
                            "{at}: one Pages heading"
                        );
                    }
                }
            }

            // A click aimed at a drawer that docks in the same frame is
            // dropped. It must not run later or reach the docked panel.
            harness.set_size(egui::vec2(900.0, 700.0));
            harness.run_steps(30);
            let grid = harness.state().grid_view;
            harness.get_by_label("Toggle page layout").click_accesskit();
            harness.set_size(egui::vec2(1100.0, 700.0));
            harness.run_steps(30);
            assert_eq!(harness.state().grid_view, grid, "no stale click");
            harness.get_by_label("Toggle page layout").click_accesskit();
            harness.run_steps(30);
            assert_ne!(harness.state().grid_view, grid, "one click, one toggle");
        }
    }

    /// DESIGN.md 9.2/9.4: a drawer's entrance is the m-slow reveal (0 -> 1)
    /// and reduced motion returns the settled state immediately. The reveal
    /// drives the 12 pt slide and the opacity in `drawer_ui`.
    #[test]
    fn drawer_entrance_animates_and_reduced_motion_is_instant() {
        use egui_kittest::Harness;

        let metrics_of = |harness: &Harness<'_, PdfxiApp>| -> ShellLayoutMetrics {
            harness
                .ctx
                .data(|data| data.get_temp::<ShellLayoutMetrics>(egui::Id::new(SHELL_METRICS_ID)))
                .expect("the shell records its layout")
        };

        for (reduced, expected) in [(false, None), (true, Some(1.0))] {
            let mut app = PdfxiApp::new();
            app.state.open_tab("drawer-motion.pdf");
            app.active_rail = RailItem::Home;
            app.shell_prefs.reduce_motion = reduced;
            let mut harness = Harness::builder()
                .with_size(egui::vec2(800.0, 512.0))
                .with_step_dt(1.0 / 60.0)
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            // Seed the animation while the drawer is closed.
            harness.run_steps(2);
            harness.state_mut().active_rail = RailItem::Pages;
            harness.step();
            let opening = metrics_of(&harness).pages_reveal;
            match expected {
                Some(settled) => assert_eq!(
                    opening, settled,
                    "reduced motion must show the drawer at its end state at once"
                ),
                None => assert!(
                    opening > 0.0 && opening < 1.0,
                    "the drawer entrance must be mid-animation, got {opening}"
                ),
            }
            harness.run_steps(30);
            assert_eq!(
                metrics_of(&harness).pages_reveal,
                1.0,
                "the m-slow entrance settles under 240 ms"
            );

            harness.state_mut().tools_open = true;
            harness.step();
            let tools_opening = metrics_of(&harness).tools_reveal;
            match expected {
                Some(settled) => assert_eq!(tools_opening, settled),
                None => assert!(
                    tools_opening > 0.0 && tools_opening < 1.0,
                    "the tools drawer entrance must be mid-animation, got {tools_opening}"
                ),
            }
            harness.run_steps(30);
            assert_eq!(metrics_of(&harness).tools_reveal, 1.0);

            // Closing animates the same way, and the drawer keeps drawing
            // until the reveal reaches zero.
            harness.state_mut().pages_drawer_closed = true;
            harness.step();
            let closing = metrics_of(&harness).pages_reveal;
            match expected {
                Some(_) => assert_eq!(closing, 0.0, "reduced motion closes instantly"),
                None => assert!(
                    closing > 0.0 && closing < 1.0,
                    "the drawer exit must be mid-animation, got {closing}"
                ),
            }
            harness.run_steps(30);
            assert_eq!(metrics_of(&harness).pages_reveal, 0.0);
            assert!(
                metrics_of(&harness).pages_drawer.is_none(),
                "a settled closed drawer stops drawing"
            );
        }
    }

    /// BUG-189: a dismissed drawer stayed hidden for the commands that ask for
    /// the assistant.
    #[test]
    fn the_assistant_commands_reopen_a_dismissed_drawer() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        // The drawer and the toolbar can hold the same words as the rail.
        let click_rail = |harness: &mut Harness<'_, PdfxiApp>, label: &str| {
            // Focus first: the rail scrolls its last entry into view.
            for click in [false, true] {
                let node = harness
                    .query_all_by_label(label)
                    .find(|node| node.rect().center().x <= metrics::RAIL)
                    .expect("the rail entry");
                if click {
                    node.click();
                } else {
                    node.focus();
                }
                harness.run_steps(8);
            }
        };
        for command in [
            AppCommand::AiAssistant,
            AppCommand::ShowRail(RailItem::AiAssistant),
        ] {
            let mut app = PdfxiApp::new();
            let _ = app.state.open_tab("a.pdf");
            app.active_rail = RailItem::Pages;
            let mut harness = Harness::builder()
                .with_size(egui::vec2(800.0, 512.0))
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(8);
            // The second click on the active rail entry dismisses its drawer.
            click_rail(&mut harness, "Pages");
            assert!(harness.state().pages_drawer_closed);
            harness.state_mut().dispatch(command.clone(), None);
            harness.run_steps(8);
            assert!(
                harness.query_by_label("Connect to OpenCode").is_some(),
                "{command:?} shows the panel"
            );
            click_rail(&mut harness, "AI Assistant");
            assert!(
                harness.query_by_label("Connect to OpenCode").is_none(),
                "the rail entry still closes it"
            );
        }
    }

    /// D-03 review: at Minimum the rail entry is a drawer toggle - a second
    /// click closes the drawer and a third opens it. At Narrow/Standard the
    /// pages panel docks, so the same click leaves it drawn.
    #[test]
    fn the_pages_rail_entry_toggles_its_drawer_at_minimum() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;

        let metrics_of = |harness: &Harness<'_, PdfxiApp>| -> ShellLayoutMetrics {
            harness
                .ctx
                .data(|data| data.get_temp::<ShellLayoutMetrics>(egui::Id::new(SHELL_METRICS_ID)))
                .expect("the shell records its layout")
        };
        let click_pages = |harness: &mut Harness<'_, PdfxiApp>| {
            let node = harness
                .query_all_by_label("Pages")
                .find(|node| node.rect().center().x <= metrics::RAIL)
                .expect("the rail has a Pages entry");
            node.click();
            harness.run_steps(3);
        };

        for (width, height, drawer_class) in [
            (800.0_f32, 512.0_f32, true),
            (1024.0, 768.0, false),
            (1280.0, 800.0, false),
        ] {
            let mut app = PdfxiApp::new();
            app.state.open_tab("drawer-toggle.pdf");
            app.active_rail = RailItem::Pages;
            let mut harness = Harness::builder()
                .with_size(egui::vec2(width, height))
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
            harness.run_steps(3);

            if drawer_class {
                assert!(
                    metrics_of(&harness).pages_drawer.is_some(),
                    "{width}: the pages drawer starts open"
                );
                click_pages(&mut harness);
                assert!(
                    metrics_of(&harness).pages_drawer.is_none(),
                    "{width}: a second click on the active rail entry closes the drawer"
                );
                click_pages(&mut harness);
                assert!(
                    metrics_of(&harness).pages_drawer.is_some(),
                    "{width}: a third click reopens the drawer"
                );
            } else {
                assert_eq!(
                    metrics_of(&harness).pages,
                    viewport::PanelPlacement::Docked,
                    "{width}: pages docks"
                );
                click_pages(&mut harness);
                let after = metrics_of(&harness);
                assert_eq!(
                    after.pages,
                    viewport::PanelPlacement::Docked,
                    "{width}: a docked panel is not toggled into a drawer"
                );
                assert!(
                    after.pages_drawer.is_none(),
                    "{width}: no drawer exists while docked"
                );
                assert!(
                    harness.query_by_label_contains("Library storage").is_some(),
                    "{width}: the docked pages panel is still drawn"
                );
            }
        }
    }

    /// BUG-113: `accessible_window_name` reports the window area as enabled on
    /// purpose. The area carries the full name only; it is not a control, so a
    /// disabled child (the thing that actually carries state) must not make the
    /// window itself read as disabled. The card is drawn only when it is
    /// interactive, and the shell is disabled separately.
    #[test]
    fn a_named_window_area_stays_enabled_while_a_child_control_is_disabled() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::{NodeT, Queryable};

        let mut harness = Harness::new_ui(|ui| {
            let response = egui::Window::new("Short")
                .show(ui.ctx(), |ui| {
                    let _ = ui.add_enabled(false, egui::Button::new("Disabled action"));
                })
                .map(|inner| inner.response);
            if let Some(response) = response {
                shell::widgets::accessible_window_name(&response, "Full window name");
            }
        });
        harness.run_steps(2);
        let window =
            harness.get_by_role_and_label(egui::accesskit::Role::Window, "Full window name");
        assert!(
            !window.accesskit_node().is_disabled(),
            "the window area is a name carrier, not a control"
        );
        let button =
            harness.get_by_role_and_label(egui::accesskit::Role::Button, "Disabled action");
        assert!(
            button.accesskit_node().is_disabled(),
            "the disabled child still reports its own state"
        );
    }
}
