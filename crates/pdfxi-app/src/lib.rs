//! Desktop application shell, document tabs, toolsets, panels, and canvas.
//!
//! This crate provides a pure-Rust model of the viewer shell: open document
//! tabs, per-tab layout/zoom/rotation state, and the active selection tool. The
//! core model has no `egui`, renderer, or platform dependency so the state
//! machine can be tested deterministically. The [`canvas`] module arranges
//! pages and answers hit-testing/coordinate questions, and [`selection`] maps
//! drag points to ordered text ranges — both without any renderer dependency.
//! The [`raster`] module adds a dependency-light, LRU-bounded cache that feeds
//! [`pdfxi_render::Renderer`] rasters to the canvas; it has no `egui` types. The
//! [`find`] module holds deterministic, bounded in-document search state over
//! caller-supplied page text, also without any GUI dependency.
//! The [`layers`] module models optional content groups (OCGs) from a caller-
//! supplied `/OCProperties` summary: deterministic layer ordering, per-tab
//! visibility state with radio-group exclusivity and locked layers, and a
//! backend-agnostic visibility plan the canvas can consume. It has no GUI or
//! renderer dependency. It also emits deterministic OC group plans and applies
//! validated name/visibility/lock property edits, and keeps each layer's display
//! [`position`] distinct from its declaration index so a reordered `/Order`
//! array can never alias viewing-state slots.
//!
//! The [`open`] module records the document-open lifecycle as explicit
//! loading/ready/failed phases with typed errors, bounded recent-file tracking,
//! and deterministic reports, without a GUI or blocking I/O. The [`mod@print`]
//! module additionally hands an opened document to a deterministic print
//! dispatch plan and report through [`print::print_handoff`].
//!
//! [`position`]: layers::LayerModel::position
//! The [`thumbs`] module adds the window-free state and math for a page-thumbnail
//! navigation pane: visible-row ranges, page/row mapping, active-page tracking,
//! and a bounded prefetch request queue backed by `pdfxi-render`'s cache.
//! The [`commands`] module defines typed view commands (rotation, fit modes,
//! zoom) and a pure keyboard-shortcut map shared by the toolbar and key paths.
//! The [`split`] module adds a window-free split/tile pane model: deterministic
//! pane geometry (rects, dividers, minimum sizes), per-pane scroll/zoom/page
//! state with sharing rules, focus, and close-pane/tab-close cleanup. Panes are
//! logical rectangles inside the single viewer window, never native OS windows.
//! The [`bookmarks`] module models the outline destination tree (titles,
//! page/fit destinations, nesting, expand/collapse, selection, deterministic
//! pre-order) plus an article-thread summary, all without a GUI or PDF backend.
//! The [`attachments`] module models the embedded-file list (name, description,
//! size, page association, selection, deterministic ordering) and exposes an
//! explicit host open-request boundary; it never reads file bytes. The [`links`]
//! module indexes link annotations per page, resolves internal/URI/named
//! destinations, and provides a pure page-space hit-test helper. All three keep
//! mutable state in per-tab registries so documents stay isolated.
//! The [`presentation`] module adds a window-free full-screen presentation state
//! machine: document-ordered slides, transitions, caller-timed auto-advance,
//! keyboard/gesture commands, and deterministic fit/actual layout. The [`loupe`]
//! module adds a window-free magnifier model: circular/rectangular lenses,
//! bounded zoom, page/screen source-destination mapping, deterministic
//! hit-testing, and clamped drag/scroll/pinch gesture accumulation. Neither
//! module touches a GUI or OS gesture recognizer.
//! The [`mod@print`] module also produces deterministic, window-free imposition
//! and print-production plans (booklet, poster/tile, N-up, fit scaling, duplex
//! and paper source, marks/bleed/separations/output intents). Every planner
//! validates hostile inputs and returns typed errors; executing a plan on a
//! platform printer remains an explicit host-backend boundary.
//! The [`home`] module holds the home-screen model: bounded, deduplicated
//! recent/favorite/collection state over opaque document keys with deterministic
//! ordering and a bounded, I/O-free text serialization format.
//! The [`page_text`], [`cross_file`], and [`compare`] modules add I/O-free,
//! deterministic workflows over caller-supplied page text: cross-file search
//! with ranking/grouping/result caps and version compare with added/removed/
//! changed hunks and a summary. They depend on no PDF or GUI backend.
//! The [`nav`] module supplies the accessibility navigation model: a
//! deterministic focus ring, toolkit-free navigation shortcuts, WCAG-audited
//! high-contrast color tokens, bounded reflow layout metrics, and a touch/assistive
//! gesture model that reuses the same focus ring with typed gesture errors and a
//! deterministic navigation report. The
//! [`read_aloud`] module builds ordered speech chunks with word/sentence
//! boundaries and drives them with a window-free play/pause/step state machine
//! behind an explicit host speech-sink boundary. It also offers a deterministic
//! [`read_aloud::UtteranceQueue`]: reading-order utterances with fixed-point
//! millisecond cadence, remainder-carrying ticks, pause/resume/seek, and typed
//! range errors. The [`reflow`] module builds a deterministic, width-bound
//! column layout from caller-supplied text blocks, with page navigation, scroll
//! clamping, blank-line [`reflow::ReflowParagraph`] segmentation, and a read-
//! aloud cursor that maps character offsets back to blocks. The
//! [`compare_view`] module aligns two panes of caller-supplied extracted lines
//! into a deterministic row plan with match/insert/delete markers, a scroll-
//! sync mapping between panes, and a page-level [`compare_view::PagePairing`]
//! with aligned/inserted/deleted classification and typed page errors. The [`a11y`] module derives a
//! deterministic accessibility node tree, focus announcements, and a screen-
//! reader host adapter from a caller-supplied state snapshot; with the `ui`
//! feature it registers that tree through `egui`'s AccessKit re-export.
//! The [`portfolio`] module models PDF Portfolio browsing over a caller-supplied
//! embedded-file collection summary: traversal-free internal paths, a
//! deterministic sorted folder/file tree, and a typed report of unsupported or
//! duplicate entries. [`portfolio_manage`] adds deterministic add/remove/rename/
//! move/describe operations with an ordered plan that round-trips through
//! [`portfolio_manage::ManagePlan::parse`]. [`shared_folder`] supplies the ADR
//! 0008 local, file-based equivalent of a network/SharePoint library: a
//! validated shared-folder root, a deterministic enumeration plan, and a
//! workspace/sync descriptor model with revision-aware conflict detection and
//! a stable host-applicable sync plan. None of these three modules reads file
//! bytes or touches the network.
//! [`AppState`] is the tabbed document workspace: it owns an insertion-ordered
//! set of stable-id tabs, each with its own path, dirty flag, and per-tab view
//! state (page, zoom, layout, rotation, and scroll offset). Open, close,
//! reorder, next/previous, and close-others are deterministic operations with
//! typed errors, including an unsaved-close policy hook.
//! An optional native viewer shell built on `egui`/`eframe` is available behind
//! the `ui` feature; it wires [`find`], [`selection`], and [`thumbs`] into a find
//! bar, copy command, and thumbnail side panel, and renders a tab strip with
//! close buttons, an active highlight, and tab keyboard shortcuts.
//!
//! The [`settings`] module persists the shell's theme preference and
//! window-control style as TOML in the per-user configuration directory. It has
//! no GUI dependency, tolerates missing or corrupt files, writes atomically, and
//! exposes a pure launch-flag parser used by the native shell.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod a11y;
pub mod app_log;
pub mod attachments;
pub mod bookmarks;
pub mod canvas;
pub mod commands;
pub mod compare;
pub mod compare_view;
pub mod cross_file;
#[cfg(feature = "ui")]
pub mod design;
pub mod find;
#[cfg(feature = "ui")]
mod hidden_process;
pub mod home;
pub mod layers;
pub mod links;
pub mod loupe;
pub mod nav;
pub mod open;
pub mod page_text;
pub mod portfolio;
pub mod portfolio_manage;
pub mod presentation;
pub mod print;
pub mod raster;
pub mod read_aloud;
pub mod reflow;
pub mod selection;
pub mod settings;
pub mod shared_folder;
pub mod split;
mod state;
mod tabs;
#[cfg(test)]
mod test_scratch;
pub mod thumbs;
mod toolset;
mod view;

/// Native egui/eframe viewer shell, available behind the `ui` feature.
#[cfg(feature = "ui")]
pub mod ui;

pub use a11y::{
    A11yNode, A11yRole, A11yTree, AccessibilityHost, AccessibilitySnapshot, AnnouncementLog,
    FocusAnnouncement, NullAccessibilityHost,
};
pub use app_log::{
    AppLog, AppLogRead, AppLogReader, AppLogRecord, Area, DEFAULT_MAX_BYTES, DEFAULT_READ_LIMIT,
    FailureEvent, FileName, LOG_FILE_NAME, Level, MAX_MESSAGE_CHARS, MAX_READ_LIMIT,
    ROTATED_FILE_NAME, ReadOptions, log_panic, sanitize_message,
};
pub use attachments::{
    Attachment, AttachmentError, AttachmentInfo, AttachmentModel, AttachmentOpenRequest,
    AttachmentRegistry, AttachmentState, AttachmentSummary, MAX_ATTACHMENT_DESCRIPTION_LEN,
    MAX_ATTACHMENT_NAME_LEN, MAX_ATTACHMENTS,
};
pub use bookmarks::{
    ArticleThread, Bookmark, BookmarkError, BookmarkId, BookmarkInfo, BookmarkModel,
    BookmarkRegistry, BookmarkState, BookmarkSummary, Destination, Fit, MAX_ARTICLE_THREADS,
    MAX_BOOKMARK_TITLE_LEN, MAX_BOOKMARKS, VisibleBookmark,
};
pub use canvas::{
    CanvasHit, CanvasLayout, CanvasPoint, CanvasRect, CanvasSize, PageGeometry, PageSize,
    effective_page_size, rotate_point, unrotate_point, uv_quad_for_rotation,
};
pub use commands::{ShortcutKey, ShortcutModifiers, ViewCommand, map_shortcut};
pub use compare::{
    CompareError, CompareHunk, CompareReport, CompareSummary, HunkKind, MAX_SNAPSHOT_PAGES,
    TextSnapshot, compare_snapshots,
};
pub use compare_view::{
    AlignedRow, ComparePage, ComparePaneInput, CompareViewError, CompareViewModel,
    CompareViewSummary, MAX_ALIGN_CELLS, MAX_COMPARE_LINES, PagePair, PagePairKind,
    PagePairSummary, PagePairing, RowCell, RowKind, ScrollSync,
};
pub use cross_file::{
    CrossFileError, CrossFileHit, CrossFileQuery, CrossFileReport, CrossFileSearch, CrossMatch,
    CrossPageGroup, DEFAULT_MAX_PER_FILE, DEFAULT_MAX_RESULTS, FileId, MAX_FILES,
    MAX_PAGES_PER_FILE, SearchFile,
};
pub use find::{DEFAULT_MATCH_CAP, FindMatch, FindOptions, FindState};
pub use home::{
    Collection, DocumentKey, FavoriteEntry, HomeError, HomeModel, HomeSummary,
    MAX_COLLECTION_MEMBERS, MAX_COLLECTIONS, MAX_FAVORITES, MAX_KEY_LEN, MAX_NAME_LEN, MAX_RECENTS,
    MAX_SERIALIZED_LINES, MAX_TITLE_LEN, RecentEntry, escape_field,
};
pub use layers::{
    LayerError, LayerInfo, LayerModel, LayerPropertyEdit, LayerRegistry, LayerState,
    MAX_LAYER_NAME_LEN, OcGroupEntry, OcGroupPlan, OcPropertiesSummary, OcgId, OcgInfo, RadioGroup,
    VisibilityPlan, apply_layer_property_edits,
};
pub use links::{
    Link, LinkError, LinkId, LinkInfo, LinkModel, LinkPoint, LinkRect, LinkRegistry, LinkSummary,
    LinkTarget, MAX_LINK_TEXT_LEN, MAX_LINKS, MAX_NAMES, ResolvedLink,
};
pub use loupe::{
    GestureDelta, GestureEffect, LensShape, LoupeError, LoupeModel, LoupePoint, LoupeRect,
    LoupeSize, MAX_GESTURE_ACCUM, MAX_GESTURE_STEP, MAX_LOUPE_ZOOM, MIN_LOUPE_ZOOM,
};
pub use nav::{
    FocusOrder, FocusTarget, Focusable, GestureError, HIGH_CONTRAST_TARGET, MAX_REFLOW_SCALE,
    MIN_CONTRAST_RATIO, MIN_REFLOW_SCALE, NavCommand, NavKey, NavModifiers, ReflowMetrics,
    ReflowRequest, Rgb, SwipeDirection, Theme, ThemeTokens, TouchAction, TouchGesture,
    TouchNavigation, TouchNavigationReport, TouchStep, audited_contrast_pairs, contrast_ratio,
    map_nav_shortcut, map_touch_gesture, reflow_metrics, tokens,
};
pub use open::{
    DocumentOpenPipeline, DocumentOpener, EncryptionState, MockDocumentOpener, MockResponse,
    OpenBackendKind, OpenError, OpenPhase, OpenPhaseState, OpenPhases, OpenReport, OpenReportEntry,
    OpenResult, OpenTabStates, OpenedDocument, RecentFiles, TabOpenState,
};
pub use page_text::PageText;
pub use portfolio::{
    DuplicateEntry, MAX_PORTFOLIO_DESCRIPTION_LEN, MAX_PORTFOLIO_ENTRIES, MAX_PORTFOLIO_MIME_LEN,
    MAX_PORTFOLIO_NAME_LEN, MAX_PORTFOLIO_PATH_DEPTH, MAX_PORTFOLIO_PATH_LEN, PortfolioEntry,
    PortfolioError, PortfolioFile, PortfolioFolder, PortfolioModel, PortfolioNode, PortfolioPath,
    PortfolioPathError, PortfolioReport, PortfolioRow, PortfolioRowKind, PortfolioSummary,
    PortfolioTree, UnsupportedEntry, UnsupportedReason,
};
pub use portfolio_manage::{ManageError, ManageOp, ManagePlan, PortfolioManager};
pub use presentation::{
    AdvanceState, FitMode, FullscreenLayout, PresentationCommand, PresentationError,
    PresentationGesture, PresentationKey, PresentationModel, PresentationModifiers,
    PresentationOutcome, Slide, Transition, map_presentation_gesture, map_presentation_key,
};
pub use print::{
    Bleed, BleedBounds, DEFAULT_PRINT_DPI, DestinationCell, DuplexPlan, FitMode as PrintFitMode,
    FitTransform, ImposeError, ImposeOptions, ImposedPage, ImpositionPlan, MAX_BLEED_PT,
    MAX_GRID_EXTENT, MAX_IMPOSE_CELLS, MAX_IMPOSE_PAGES, MAX_PRINT_NAME_LEN, MAX_SEPARATIONS, Mark,
    MarkKind, MarkRect, MarksPlan, NUpLayout, NUpOrder, OutputIntent, OutputIntentReport,
    OutputIntentSubtype, PageTransform, PaperSize, PaperSource, PosterPlan, PosterTile,
    PrintContext, PrintDialogState, PrintDispatchError, PrintDispatchPlan, PrintDispatchReport,
    PrintDispatchSource, PrintModel, PrintModelError, PrintPageRange, PrintPlan, PrinterMarks,
    ProductionOptions, ProductionPlan, Separation, SeparationInput, SeparationsPlan, SheetEntry,
    SheetSide, SizePt, booklet_imposition, n_up_imposition, poster_tiles, print_handoff,
    print_handoff_from_option, resolve_fit,
};
pub use raster::{DEFAULT_RASTER_LIMIT, RasterCache, RasterError, RasterKey};
pub use read_aloud::{
    Cadence, ChunkBoundary, ChunkMode, NullSpeechSink, PlaybackState, ReadAloudError,
    ReadAloudPlan, SpeechChunk, SpeechRequest, SpeechSink, TickOutcome, Utterance, UtteranceQueue,
    VoiceSettings, build_chunks,
};
pub use reflow::{
    FontMetric, MAX_REFLOW_BLOCKS, MAX_REFLOW_LINES, MAX_REFLOW_TEXT_LEN, ReadAloudCursor,
    ReflowBlock, ReflowError, ReflowLayout, ReflowLine, ReflowParagraph, TextBlock,
    segment_paragraphs,
};
pub use selection::{
    OwnedSpan, OwnedTextPage, SelectableTextPage, Selection, SelectionModel, SpanView, TextAnchor,
};
pub use settings::{LaunchOptions, Settings, SettingsError, ThemePreference, WindowControlStyle};
pub use shared_folder::{
    ConflictKind, ConflictReport, DEFAULT_SHARED_FOLDER_MAX_ENTRIES, MAX_REVISION_LEN,
    MAX_SHARED_FOLDER_EXTENSIONS, MAX_SHARED_FOLDER_ROOT_LEN, MAX_SYNC_ITEMS, SharedFolderError,
    SharedFolderListingPlan, SharedFolderPath, SharedFolderSource, SyncAction, SyncConflict,
    SyncItem, SyncPlan, SyncStep, WorkspaceDescriptor, detect_conflicts,
};
pub use split::{
    DEFAULT_DIVIDER_THICKNESS, DEFAULT_MINIMUM_PANE, DEFAULT_SPLIT_RATIO, Divider, DividerAxis,
    PaneCommand, PaneKey, PaneLayout, PaneManager, PanePoint, PaneRect, PaneViewState,
    SplitDirection, SplitError, SplitGeometry, SplitLayout, TileGrid, TileLayout, ViewSharing,
    map_pane_shortcut,
};
pub use state::{AppError, AppState, CloseDecision, CloseOthersOutcome, CloseOutcome, OpenOutcome};
pub use tabs::{DocumentTab, TabId, display_name_from_path, normalize_path_key};
pub use thumbs::*;
pub use toolset::Toolset;
pub use view::{DEFAULT_ZOOM, MAX_ZOOM, MIN_ZOOM, Rotation, ViewMode, Zoom};

/// Return the implementation name for diagnostics.
pub fn app_name() -> &'static str {
    "PDFXI"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_name_is_stable() {
        assert_eq!(app_name(), "PDFXI");
    }
}
