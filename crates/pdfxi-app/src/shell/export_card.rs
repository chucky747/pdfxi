//! Export card (A-27): export the active document to text, Office, HTML, RTF
//! or page images.
//!
//! The card is opened by [`AppCommand::Export`] and is drawn as a section of the
//! right Tools panel. Because the user may have closed the panel, the command
//! also opens it: an Export command that only wrote a status line left the
//! format options invisible (BUG-081). The other modal cards (Protect, Sign)
//! float on their own, but keeping Export a panel section preserves the panel's
//! scroll reservation and layout, so the command reveals that panel instead.
//!
//! Exporting is synchronous on the UI thread; the converter's single dispatch
//! validates the format, selection and raster options before writing anything.
//!
//! [`PdfxiApp::export_to_path`] is the testable path: it never opens a file
//! dialog and it writes every part the converter returns. The file picker is
//! confined to [`PdfxiApp::choose_export_path`].
//!
//! The last-export line shows a file name and its immediate folder, never a
//! whole path. The profile-root comparison folds ASCII case only (see
//! `normalized_path`): a relocated home whose account name differs from the
//! profile root only in a non-ASCII letter is not recognised as the same
//! folder, so its final component may still show. That limit is deliberate and
//! matches `shell::empty_state`; Windows does not treat every Unicode pair as
//! the same name, and a wide fold here could hide a genuinely different folder.

pub(super) mod parts;

use std::path::{Path, PathBuf};

use pdfxi_convert::pdf_export::{ExportFormat, ExportOptions, ExportedFile, export_pdf};
use pdfxi_convert::{DEFAULT_EXPORT_DPI, DEFAULT_JPEG_QUALITY, TextPageSelection};

use crate::design::Palette;
use crate::design::typography::TypeRole;
use crate::ui::PdfxiApp;

/// The nine A-27 export targets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ExportChoice {
    /// Plain UTF-8 text.
    #[default]
    Text,
    /// WordprocessingML.
    Docx,
    /// SpreadsheetML.
    Xlsx,
    /// PresentationML.
    Pptx,
    /// Page images as PNG.
    Png,
    /// Page images as JPEG.
    Jpeg,
    /// A single multi-page TIFF of the selected pages.
    Tiff,
    /// A single HTML document.
    Html,
    /// Rich Text Format.
    Rtf,
}

impl ExportChoice {
    /// Every target, in the order the format picker lists them.
    pub(crate) const ALL: [Self; 9] = [
        Self::Text,
        Self::Docx,
        Self::Xlsx,
        Self::Pptx,
        Self::Png,
        Self::Jpeg,
        Self::Tiff,
        Self::Html,
        Self::Rtf,
    ];

    /// Human-readable picker label.
    #[must_use]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Text => "Plain text (.txt)",
            Self::Docx => "Word document (.docx)",
            Self::Xlsx => "Excel workbook (.xlsx)",
            Self::Pptx => "PowerPoint (.pptx)",
            Self::Png => "PNG images (.png)",
            Self::Jpeg => "JPEG images (.jpg)",
            Self::Tiff => "TIFF images (.tiff)",
            Self::Html => "Web page (.html)",
            Self::Rtf => "Rich Text (.rtf)",
        }
    }

    /// File extension without the dot.
    #[must_use]
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Text => "txt",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Tiff => "tiff",
            Self::Html => "html",
            Self::Rtf => "rtf",
        }
    }

    /// Converter format for this choice.
    #[must_use]
    pub(crate) fn to_format(self) -> ExportFormat {
        match self {
            Self::Text => ExportFormat::Text,
            Self::Docx => ExportFormat::Docx,
            Self::Xlsx => ExportFormat::Xlsx,
            Self::Pptx => ExportFormat::Pptx,
            Self::Png => ExportFormat::Png,
            Self::Jpeg => ExportFormat::Jpeg,
            Self::Tiff => ExportFormat::Tiff,
            Self::Html => ExportFormat::Html,
            Self::Rtf => ExportFormat::Rtf,
        }
    }
}

/// A plain-words export failure with sanitized technical detail.
///
/// The summary says what failed and what the person can do about it. The detail
/// goes through T-0502's `super::user_error::UserError`, which strips every
/// drive letter, user name and full path with the app-log sanitizer and explains
/// any operating-system code instead of leaving a raw number (BUG-090).
fn export_failure(summary: &str, detail: &str) -> String {
    if legacy_export_polish() {
        // The pre-BUG-090 card showed the raw IO message and the full path.
        return format!("Export failed: {detail}");
    }
    // T-0502's shell error type owns path sanitizing, OS-code explaining and
    // the privacy rules. Only the summary is export-specific.
    let sanitized =
        super::user_error::UserError::from_raw(super::user_error::ErrorKind::ExportFailed, detail);
    let details = sanitized.details().trim();
    if details.is_empty() {
        summary.to_owned()
    } else {
        format!("{summary} Details: {details}")
    }
}

/// The file name and its immediate folder, without a drive or user name.
///
/// `C:\Users\someone\Documents\Quarterly reports\2026\report.pdf` becomes
/// `report.pdf in 2026`, which fits the 180-point panel content box (BUG-090).
///
/// A file saved directly in the person's profile root would otherwise read
/// `report.pdf in someone`, which repeats the account name the rest of the
/// card hides (BUG-098), so that folder is dropped.
fn short_export_path(path: &Path) -> String {
    short_export_path_with(path, profile_root().as_deref())
}

/// `file`, followed by how many more files were written beside it (BUG-157).
fn with_more_files(file: String, more: usize) -> String {
    match more {
        0 => file,
        1 => format!("{file} and 1 more file"),
        _ => format!("{file} and {more} more files"),
    }
}

/// [`short_export_path`] with an explicit profile root, for tests.
fn short_export_path_with(path: &Path, profile_root: Option<&Path>) -> String {
    let file = display_file_name(path);
    let Some(parent) = path.parent() else {
        return file;
    };
    let Some(folder) = parent.file_name() else {
        return file;
    };
    if profile_root.is_some_and(|root| same_path(parent, root)) || is_personal_home_folder(parent) {
        // The folder is the account name (this account or another account's
        // home under a conventional `Users`/`Profiles`/`home` root).
        return file;
    }
    format!("{file} in {}", folder.to_string_lossy())
}

/// The file name shown by [`short_export_path`], never a whole path.
///
/// `Path::file_name` is `None` for a path Rust parses as a single verbatim
/// prefix. Windows keeps `\\?\C:` from being a verbatim disk when a forward
/// slash follows it, so `\\?\C:/Users/Bob/report.pdf` is one component and
/// `Path::display` would leak the whole path (BUG-119). Fall back to the last
/// component of [`normalized_path`] and, when that is empty, contains a
/// separator, or contains a colon, use a neutral label.
fn display_file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| usable_component(&name.to_string_lossy()))
        .or_else(|| last_normalized_component(path))
        .unwrap_or_else(|| "the chosen file".to_owned())
}

/// `component` when it is a single path component worth showing.
///
/// A separator means the text is still a path. A colon is a drive or
/// NTFS-stream marker and cannot occur in a Windows file name, so
/// `\\?\C:report.pdf` (one verbatim component) must not surface as
/// `c:report.pdf`; neither form may reach the card.
fn usable_component(component: &str) -> Option<String> {
    if component.is_empty() || component.contains(['/', '\\', ':']) {
        return None;
    }
    Some(component.to_owned())
}

/// The final component of [`normalized_path`]'s text, when it is usable.
///
/// This is the fallback for a path whose components `Path` cannot split, and it
/// sees the same prefix strip and separator normalisation as `same_path`.
fn last_normalized_component(path: &Path) -> Option<String> {
    let normalized = normalized_path(path);
    let trimmed = normalized.trim_end_matches('\\');
    usable_component(trimmed.rsplit('\\').next()?)
}

/// The current account's profile root, when the platform provides one.
fn profile_root() -> Option<PathBuf> {
    ["USERPROFILE", "HOME"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .find(|path| !path.as_os_str().is_empty())
}

/// Whether two paths name the same place.
///
/// This mirrors `shell::empty_state`'s profile-root rule: drop the Windows
/// verbatim prefix (`\\?\` or `\\?\UNC\`), ignore a trailing separator and
/// compare case-insensitively. Separator style is also normalised.
fn same_path(left: &Path, right: &Path) -> bool {
    normalized_path(left) == normalized_path(right)
}

/// Compare text without the Windows verbatim prefix, a trailing separator, or
/// case (Windows and macOS, whose usual file systems ignore it).
///
/// Only ASCII letters are folded, via `to_ascii_lowercase`. This matches
/// `shell::empty_state` and is deliberate: Windows' case-insensitive name
/// comparison is not a full Unicode fold, so folding every code point here
/// could match two folders Windows keeps apart. A relocated profile whose path
/// differs from the root only in a non-ASCII letter is therefore not matched;
/// `normalized_path_compares_ascii_case_but_not_non_ascii_case` pins the limit.
fn normalized_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let stripped = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text.into_owned()
    };
    let normalized = stripped.replace('/', "\\");
    let trimmed = normalized.trim_end_matches('\\');
    #[cfg(any(windows, target_os = "macos"))]
    {
        trimmed.to_ascii_lowercase()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        trimmed.to_owned()
    }
}

/// Whether `path` is another account's home under a conventional home folder.
///
/// Windows uses `Users` (or a relocated `Profiles` root); Unix uses `home`
/// (macOS uses `Users`). A folder literally named like an account elsewhere
/// (`D:\Bob`) is not guessed: only conventional home locations are neutralised,
/// the same narrow policy as the Home surface in `shell::empty_state`.
fn is_personal_home_folder(path: &Path) -> bool {
    path.parent().and_then(Path::file_name).is_some_and(|name| {
        let name = name.to_string_lossy();
        name.eq_ignore_ascii_case("Users")
            || name.eq_ignore_ascii_case("home")
            || name.eq_ignore_ascii_case("Profiles")
    })
}

/// The folder a failed export names, as a quoted final component.
///
/// Only the final component is shown, never the whole directory. The profile
/// root and another account's conventional home are the account name and become
/// `the chosen folder`.
fn failed_folder_label(parent: &Path) -> String {
    failed_folder_label_with(parent, profile_root().as_deref())
}

/// [`failed_folder_label`] with an explicit profile root, for tests.
fn failed_folder_label_with(parent: &Path, profile_root: Option<&Path>) -> String {
    let is_profile = profile_root.is_some_and(|root| same_path(parent, root));
    match parent.file_name() {
        Some(name) if !is_profile && !is_personal_home_folder(parent) => {
            format!("\"{}\"", name.to_string_lossy())
        }
        _ => "the chosen folder".to_owned(),
    }
}

/// Whether the review-picture build should draw the pre-BUG-090 Export card.
///
/// The before pictures need the old single-row quality slider and the full
/// last-export path. Like [`legacy_export_combo_width`], this switch exists only
/// in test builds; the shipped viewer always uses the fixed layout.
fn legacy_export_polish() -> bool {
    #[cfg(test)]
    {
        std::env::var_os("PDFXI_EXPORT_LEGACY_POLISH").is_some()
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Whether the review-picture build should draw the old fixed 190-point picker.
///
/// The BUG-073 before picture has to show the defect, which needs the Tools
/// panel open and the pre-fix width. Like `PDFXI_TOOLS_SCROLL_END` in
/// `tools_panel.rs`, this switch exists only in test builds; the shipped viewer
/// always fits the picker to the panel.
fn legacy_export_combo_width() -> bool {
    #[cfg(test)]
    {
        std::env::var_os("PDFXI_EXPORT_LEGACY_WIDTH").is_some()
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Test-only: the drawn card rect and the panel clip rect around it.
///
/// The Tools panel keeps its own metrics private; this is the card's side of
/// the same measurement, so the reveal tests can prove the card landed inside
/// the scroll viewport without a hook in `tools_panel.rs`.
#[cfg(test)]
const EXPORT_CARD_METRICS_ID: &str = "pdfxi.export_card.metrics";

/// Test-only: the visible clip rect of the open format popup.
#[cfg(test)]
const EXPORT_POPUP_CLIP_ID: &str = "pdfxi.export_card.popup_clip";

/// Test-only: whether the format popup was open in the last drawn frame.
#[cfg(test)]
const EXPORT_POPUP_OPEN_ID: &str = "pdfxi.export_card.popup_open";

/// Test-only: the format picker button rect, used by the picture tool to click.
#[cfg(test)]
const EXPORT_PICKER_RECT_ID: &str = "pdfxi.export_card.picker_rect";

/// Test-only: one drawn card frame and the clip rect it was drawn inside.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct ExportCardMetrics {
    /// The card's laid-out rect, from its top to its bottom content line.
    card: egui::Rect,
    /// The Tools panel scroll viewport's clip rect.
    clip: egui::Rect,
}

/// State of the Export card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExportUiState {
    /// Whether the card is visible.
    pub(crate) open: bool,
    /// Selected target format.
    pub(crate) format: ExportChoice,
    /// Baseline JPEG quality, `1..=100`; ignored by other formats.
    pub(crate) jpeg_quality: u8,
    /// Raster resolution for PNG, JPEG and TIFF.
    pub(crate) dpi: u32,
    /// First file of the last successful export.
    pub(crate) last_path: Option<PathBuf>,
    /// How many files that export wrote beside the first one.
    pub(crate) last_more: usize,
    /// Typed error from the last export.
    pub(crate) error: Option<String>,
    /// Progress note shown while an export runs.
    pub(crate) progress: Option<String>,
    /// One-shot request to scroll the card into view.
    ///
    /// The card is drawn inside the Tools panel's scroll area, so at a short
    /// window it can start below the fold. [`PdfxiApp::handle_export_command`]
    /// sets this on every drawable Export command, including when the card was
    /// already open; the Tools panel owns the scroll viewport and consumes the
    /// request exactly once (BUG-081, BUG-092). A command issued in presentation
    /// mode queues nothing, because that frame never reaches the panel (BUG-098).
    pub(crate) reveal: bool,
}

impl Default for ExportUiState {
    fn default() -> Self {
        Self {
            open: false,
            format: ExportChoice::default(),
            jpeg_quality: DEFAULT_JPEG_QUALITY,
            dpi: DEFAULT_EXPORT_DPI,
            last_path: None,
            last_more: 0,
            error: None,
            progress: None,
            reveal: false,
        }
    }
}

impl PdfxiApp {
    /// Handle [`AppCommand::Export`]: open the card or explain the missing
    /// document. It never exports on its own.
    ///
    /// The card is a section of the Tools panel, so the panel is revealed too.
    /// Without that, the command wrote "Export: choose a format" while the
    /// format picker stayed in a closed panel (BUG-081).
    pub(crate) fn handle_export_command(&mut self) {
        if self.state.active_tab_id().is_none() {
            self.status = "Open a document to export".to_owned();
            return;
        }
        // BUG-098: presentation mode returns from `update` before `frame_ui`, so
        // a reveal queued here would never be consumed and would fire on the
        // next panel open. The panel is hidden while presenting, so clear any
        // pending request and do not queue a new one.
        if self.presentation {
            self.export_ui.reveal = false;
            self.tools_open = false;
            self.status = "Exit presentation to export".to_owned();
            return;
        }
        self.export_ui.open = true;
        self.export_ui.error = None;
        // Reveal the card's host panel. This is a per-command reveal, not a
        // preference change, so it is not persisted: the user's saved panel
        // choice still applies on the next launch.
        self.tools_open = true;
        // The panel may draw the card inside its scroll area, where a short
        // window leaves it below the rows until scrolled.
        self.export_ui.reveal = true;
        self.status = "Export: choose a format, then Export".to_owned();
    }

    /// Whether the Export card is open (test and harness accessor).
    #[must_use]
    pub fn export_card_open(&self) -> bool {
        self.export_ui.open
    }

    /// Drop export results that name the document that is no longer showing.
    ///
    /// The card stays open because it is a tools-panel section, and its format,
    /// quality and DPI are user preferences rather than document facts. Only the
    /// last output path, error and progress note belong to the old file and are
    /// cleared, so the next Export cannot be mistaken for the previous file's
    /// result.
    pub(crate) fn reset_export_card_for_document_change(&mut self) {
        self.export_ui.last_path = None;
        self.export_ui.error = None;
        self.export_ui.progress = None;
        self.export_ui.reveal = false;
    }

    /// Draw the Export card under the Tools panel.
    pub(crate) fn export_card_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        if !self.export_ui.open {
            return;
        }
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::new(EXPORT_POPUP_OPEN_ID), false);
        });
        // Top of the card in screen coordinates; used by the test metrics.
        #[cfg(test)]
        let card_top = ui.cursor().min;
        let document_open = self.state.active_tab_id().is_some();
        ui.separator();
        ui.label(TypeRole::Title.rich_in(ui, "Export"));
        ui.label(
            egui::RichText::new("Convert this PDF to:")
                .font(TypeRole::Caption.font_id_in(ui))
                .color(palette.text_muted),
        );
        // Only formats this build can actually write are offered; an
        // unimplemented target is absent, not a disabled ghost control.
        let implemented: Vec<ExportChoice> = ExportChoice::ALL
            .into_iter()
            .filter(|choice| choice.to_format().is_implemented())
            .collect();
        if !self.export_ui.format.to_format().is_implemented() {
            self.export_ui.format = implemented.first().copied().unwrap_or_default();
        }
        // The picker must stay inside the panel's content box. The panel is
        // 206 points wide with 14/12 point insets, so a fixed 190-point request
        // overran the right inset and touched the window edge (BUG-073).
        let picker_width = if legacy_export_combo_width() {
            190.0
        } else {
            ui.available_width().min(190.0)
        };
        let format_before = self.export_ui.format;
        let combo = egui::ComboBox::from_id_salt("export_format")
            .selected_text(self.export_ui.format.label())
            .width(picker_width)
            .show_ui(ui, |ui| {
                // Keep the app's standard 32-point control height in the menu;
                // the popup's own ScrollArea handles the nine formats.
                ui.spacing_mut().interact_size.y = crate::design::metrics::CONTROL;
                #[cfg(test)]
                ui.ctx().data_mut(|data| {
                    data.insert_temp(egui::Id::new(EXPORT_POPUP_OPEN_ID), true);
                    data.insert_temp(egui::Id::new(EXPORT_POPUP_CLIP_ID), ui.clip_rect());
                });
                for choice in implemented {
                    ui.selectable_value(&mut self.export_ui.format, choice, choice.label());
                }
            });
        // Selecting a format dismisses the menu. egui's CloseOnClick handles a
        // pointer pick, but a keyboard Enter on a focused item only changes the
        // value; closing here keeps one selection behaviour without reading
        // keys or moving the highlight.
        if self.export_ui.format != format_before {
            egui::Popup::close_id(ui.ctx(), combo.response.id.with("popup"));
        }
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::new(EXPORT_PICKER_RECT_ID), combo.response.rect);
        });
        if self.export_ui.format == ExportChoice::Jpeg {
            if legacy_export_polish() {
                ui.add(
                    egui::Slider::new(&mut self.export_ui.jpeg_quality, 1..=100)
                        .text("JPEG quality"),
                );
            } else {
                // BUG-090: the old single row put "JPEG quality" after the
                // slider and the number box, so the label overran the 180-point
                // panel content box. The label now sits above the slider, which
                // leaves the slider and the number box the whole width.
                let label = ui.label(
                    egui::RichText::new("JPEG quality")
                        .font(TypeRole::Caption.font_id_in(ui))
                        .color(palette.text_muted),
                );
                let slider = ui.add(
                    egui::Slider::new(&mut self.export_ui.jpeg_quality, 1..=100).show_value(true),
                );
                slider.labelled_by(label.id);
            }
        }
        let mut export = false;
        let can_export = document_open && self.export_ui.format.to_format().is_implemented();
        let export_button = ui
            .add_enabled_ui(can_export, |ui| {
                super::widgets::shell_button(ui, palette, "Export", crate::design::ButtonKind::Main)
            })
            .inner;
        if export_button
            .on_disabled_hover_text(crate::ui::shell::widgets::tooltip_text(
                ui,
                "Open a document and choose an implemented format",
            ))
            .clicked()
        {
            export = true;
        }
        if let Some(progress) = &self.export_ui.progress {
            ui.label(progress);
        }
        if let Some(error) = &self.export_ui.error {
            ui.add(
                egui::Label::new(egui::RichText::new(error).color(ui.visuals().error_fg_color))
                    .wrap(),
            );
        }
        if let Some(path) = &self.export_ui.last_path {
            if legacy_export_polish() {
                ui.label(
                    egui::RichText::new(format!("Last export: {}", path.display()))
                        .font(TypeRole::MonoCode.font_id_in(ui))
                        .color(palette.text_muted),
                );
            } else {
                // BUG-090: only the file and its folder; the drive and user
                // name stay out of the panel. The full path is one hover or one
                // Copy away for the person who needs it.
                let full = path.display().to_string();
                super::widgets::shell_tooltip(
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!(
                                "Last export: {}",
                                with_more_files(short_export_path(path), self.export_ui.last_more)
                            ))
                            .font(TypeRole::MonoCode.font_id_in(ui))
                            .color(palette.text_muted),
                        )
                        .wrap(),
                    ),
                    ui,
                    full.clone(),
                );
                if super::widgets::shell_tooltip(
                    super::widgets::shell_small_button(ui, "Copy path"),
                    ui,
                    "Copy the full path to the clipboard",
                )
                .clicked()
                {
                    ui.ctx().copy_text(full);
                }
            }
        }
        // BUG-092: the one-shot reveal request is consumed by the Tools panel,
        // which owns the scroll viewport and can bring the card's top into view
        // even when the card was already open. The card does not scroll itself.
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::new(EXPORT_CARD_METRICS_ID),
                ExportCardMetrics {
                    card: egui::Rect::from_min_max(card_top, ui.min_rect().max),
                    clip: ui.clip_rect(),
                },
            );
        });
        if export {
            self.choose_export_path();
        }
    }

    /// Ask for a destination with the native picker and export there.
    ///
    /// This is the only file-dialog call; tests drive
    /// [`Self::export_to_path`] instead.
    pub(crate) fn choose_export_path(&mut self) {
        let Some((stem, _title)) = self.export_document_name() else {
            self.status = "Open a document to export".to_owned();
            return;
        };
        let extension = self.export_ui.format.extension();
        let Some(path) = rfd::FileDialog::new()
            .add_filter(extension, &[extension])
            .set_file_name(format!("{stem}.{extension}"))
            .save_file()
        else {
            return;
        };
        let _ = self.export_to_path(&path);
    }

    /// Why a page-image export is refused, or `None` when it may proceed.
    ///
    /// Only the raster formats can bake a stored clear appearance into pixels.
    /// The shared value-or-appearance predicate lives in `forms`, so print,
    /// flatten and image export cannot drift apart (BUG-100 round 3).
    fn export_password_refusal(&self) -> Option<&'static str> {
        if matches!(
            self.export_ui.format,
            ExportChoice::Png | ExportChoice::Jpeg | ExportChoice::Tiff
        ) {
            // Re-read the form at guard time: the Fill & Sign cache may be
            // absent or stale, and an unreadable AcroForm is refused.
            self.raster_password_refusal()
        } else {
            None
        }
    }

    /// Run the converter for the active document.
    ///
    /// The card's format, DPI and JPEG quality are used with an all-pages
    /// selection and the active tab title. `path` only supplies the fallback
    /// title when the tab has none.
    pub(crate) fn export_document_to(&mut self, path: &Path) -> Result<ExportedFile, String> {
        let Some(id) = self.state.active_tab_id() else {
            return Err("Open a document to export".to_owned());
        };
        if let Some(message) = self.export_password_refusal() {
            return Err(message.to_owned());
        }
        let Some(session) = self.sessions.get(&id) else {
            return Err("The document has no open session".to_owned());
        };
        let title = self.state.tab_title(id).unwrap_or_else(|| {
            path.file_stem().map_or_else(
                || "document".to_owned(),
                |stem| stem.to_string_lossy().into_owned(),
            )
        });
        let mut options = ExportOptions::new();
        options.title = title;
        options.selection = TextPageSelection::All;
        options.dpi = self.export_ui.dpi;
        options.jpeg_quality = self.export_ui.jpeg_quality;
        export_pdf(
            session.document(),
            self.export_ui.format.to_format(),
            &options,
        )
        .map_err(|error| error.to_string())
    }

    /// Export to `path` and write every part.
    ///
    /// A single part is written exactly at `path`. Multiple parts (page
    /// images) are written beside it as `<stem>-<part name>.<extension>`.
    pub(crate) fn export_to_path(&mut self, path: &Path) -> Result<(), String> {
        let result = self.write_export(path);
        match result {
            Ok((first, more)) => {
                self.export_ui.error = None;
                self.export_ui.progress = None;
                self.notify_real_event(
                    "Export finished",
                    &with_more_files(first.display().to_string(), more),
                );
                self.export_ui.last_path = Some(first);
                self.export_ui.last_more = more;
                Ok(())
            }
            Err(error) => {
                self.export_ui.error = Some(error.clone());
                self.export_ui.progress = None;
                // The failure already starts with "Export failed: " and has no
                // raw code or full path (BUG-090).
                self.fail(error.clone());
                Err(error)
            }
        }
    }

    /// Write the converter's parts for `path` and set the success status.
    ///
    /// Returns the first file written and how many more there are, because
    /// `path` itself does not exist after a numbered export (BUG-157).
    fn write_export(&mut self, path: &Path) -> Result<(PathBuf, usize), String> {
        // BUG-100 round 3: return the plain refusal directly instead of letting
        // the converter wrapper turn it into a technical export failure.
        if let Some(message) = self.export_password_refusal() {
            return Err(message.to_owned());
        }
        self.export_ui.progress = Some("Exporting...".to_owned());
        let exported = self.export_document_to(path).map_err(|error| {
            export_failure(
                "Export failed: PDFXI could not convert this document.",
                &error,
            )
        })?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                // BUG-098: pass only the final folder component. Sending the
                // whole directory to an error sanitizer let a path with a space
                // be cut to a tail such as `Bob Smith\Documents`.
                let folder = failed_folder_label(parent);
                export_failure(
                    &format!(
                        "Export failed: PDFXI could not create {folder}. Check the path and that \
                         you may save there."
                    ),
                    &format!("Could not create {folder}: {error}"),
                )
            })?;
        }
        let extension = self.export_ui.format.extension();
        let stem = path.file_stem().map_or_else(
            || "document".to_owned(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        let mut first = path.to_path_buf();
        if exported.parts.len() == 1 {
            std::fs::write(path, &exported.parts[0].bytes).map_err(|error| {
                export_failure(
                    "Export failed: PDFXI could not write the file. Check that the folder \
                     exists and that you may save there.",
                    &format!("Could not write {}: {error}", path.display()),
                )
            })?;
        } else {
            let pages: Vec<_> = exported
                .parts
                .iter()
                .map(|part| {
                    (
                        path.with_file_name(format!("{stem}-{}.{extension}", part.name)),
                        part.bytes.as_slice(),
                    )
                })
                .collect();
            parts::write_pages(&pages, std::io::Write::write_all).map_err(|error| {
                if error.kind() == std::io::ErrorKind::AlreadyExists {
                    return "Export failed: a page file exists. Choose a new name.".to_owned();
                }
                export_failure(
                    "Export failed: PDFXI could not save all pages. Check the folder and available space.",
                    &format!("Numbered export: {error}"),
                )
            })?;
            if let Some((page, _)) = pages.first() {
                first.clone_from(page);
            }
        }
        let more = exported.parts.len().saturating_sub(1);
        let mut status = format!(
            "Exported {} page(s) to {}",
            exported.page_count,
            with_more_files(first.display().to_string(), more)
        );
        if !exported.unsupported.is_empty() {
            let finding = &exported.unsupported[0];
            status.push_str(&format!(
                "; {} unsupported item(s), e.g. page {} {}: {}",
                exported.unsupported.len(),
                finding.page + 1,
                finding.kind,
                finding.detail
            ));
            self.export_ui.progress = Some(status.clone());
        }
        self.status = status;
        Ok((first, more))
    }

    /// File stem and tab title for the active document.
    fn export_document_name(&self) -> Option<(String, String)> {
        let id = self.state.active_tab_id()?;
        let stem = self
            .sessions
            .get(&id)
            .and_then(|session| session.path())
            .and_then(Path::file_stem)
            .map_or_else(
                || "document".to_owned(),
                |stem| stem.to_string_lossy().into_owned(),
            );
        let title = self.state.tab_title(id).unwrap_or_else(|| stem.clone());
        Some((stem, title))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::ui::AppCommand;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
    }

    /// A per-call export directory that removes exactly itself on drop.
    ///
    /// BUG-104: the name used to be `<pid>-<tag>-<counter>`, so a later process
    /// with a reused PID adopted the previous run's folder and a stale
    /// `document.txt` made `create_dir` panic with `AlreadyExists`. The name
    /// now mixes the PID, the wall clock in nanoseconds, a per-process counter
    /// and a stack address. `create_dir` (not `create_dir_all`) runs only after
    /// proving the path is absent; an `AlreadyExists` race tries the next name.
    struct ExportDir {
        path: PathBuf,
    }

    impl ExportDir {
        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl std::ops::Deref for ExportDir {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for ExportDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn export_dir_names_are_unique_per_call() {
        let first = export_dir("unique");
        let second = export_dir("unique");
        assert_ne!(
            first.path(),
            second.path(),
            "two calls must never share one directory"
        );
        assert!(first.path().is_dir() && second.path().is_dir());
        assert_eq!(
            std::fs::read_dir(first.path()).expect("first dir").count(),
            0,
            "a fresh export directory starts empty"
        );
    }

    fn export_dir(tag: &str) -> ExportDir {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/export-card");
        std::fs::create_dir_all(&root).expect("create the export temp root");
        for _ in 0..64 {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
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
                Ok(()) => return ExportDir { path: dir },
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create the export directory: {error}"),
            }
        }
        panic!("could not create a fresh export directory");
    }

    /// BUG-104/BUG-116: a directory from a previous process whose PID was
    /// reused must never become this call's export directory. The old name was
    /// only `<pid>-<tag>-<counter>`; a stale `document.txt` inside it made
    /// `a_failed_export...` create a directory that already existed.
    #[test]
    fn export_dir_does_not_reuse_a_stale_pid_folder() {
        struct RemoveOnDrop(PathBuf);

        impl Drop for RemoveOnDrop {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/export-card");
        std::fs::create_dir_all(&root).expect("create the export temp root");
        let legacy = root.join(format!("{}-reuse-0", std::process::id()));
        let _ = std::fs::remove_dir_all(&legacy);
        std::fs::create_dir_all(&legacy).expect("create the stale legacy folder");
        std::fs::create_dir(legacy.join("document.txt")).expect("stale destination directory");
        let _legacy_cleanup = RemoveOnDrop(legacy);

        let dir = export_dir("reuse");
        assert!(
            !dir.join("document.txt").exists(),
            "a fresh export directory must not inherit a stale destination"
        );

        // The old helper produced `<pid>-reuse-<counter>`, so it adopted the
        // stale folder only when the shared counter happened to be 0 (run
        // alone). Assert the name shape instead of that coincidence: the fresh
        // name must add the wall clock, a counter and a per-process component,
        // which keeps this red under the old scheme at any counter value.
        let name = dir
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .expect("the export directory has a UTF-8 name");
        let prefix = format!("{}-reuse-", std::process::id());
        assert!(
            name.starts_with(&prefix),
            "the export directory must keep its tag: {name}"
        );
        let suffix = &name[prefix.len()..];
        assert!(
            suffix.split('-').count() >= 3,
            "a fresh export name must add nanos, a counter and a per-process component, got {name}"
        );
    }

    fn app_with_excel() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        app.open_document(&fixture());
        assert!(
            app.state.active_tab_id().is_some(),
            "the Excel fixture opens"
        );
        app
    }

    #[cfg(feature = "pdfium")]
    fn starts_with(bytes: &[u8], signature: &[u8]) -> bool {
        bytes.starts_with(signature)
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn every_export_choice_writes_real_bytes() {
        for choice in ExportChoice::ALL {
            let mut app = app_with_excel();
            app.handle_export_command();
            assert!(app.export_card_open());
            app.export_ui.format = choice;
            // Small raster pages keep the image tests fast; raster formats honour DPI.
            app.export_ui.dpi = 72;

            let dir = export_dir(choice.extension());
            let chosen = dir.join(format!("document.{}", choice.extension()));
            assert!(
                choice.to_format().is_implemented(),
                "{choice:?} must be implemented when the app is built with pdfium"
            );
            app.export_to_path(&chosen)
                .unwrap_or_else(|error| panic!("{choice:?} export failed: {error}"));
            assert!(
                app.status().starts_with("Exported"),
                "{choice:?} status: {}",
                app.status()
            );

            let bytes = match choice {
                ExportChoice::Png | ExportChoice::Jpeg => {
                    std::fs::read(dir.join(format!("document-page-1.{}", choice.extension())))
                        .unwrap_or_else(|error| panic!("{choice:?} part missing: {error}"))
                }
                _ => std::fs::read(&chosen)
                    .unwrap_or_else(|error| panic!("{choice:?} output missing: {error}")),
            };

            match choice {
                ExportChoice::Text => {
                    let text = String::from_utf8_lossy(&bytes);
                    assert!(
                        text.contains("PDFXI"),
                        "text export lacks the fixture marker: {text:?}"
                    );
                }
                ExportChoice::Docx | ExportChoice::Xlsx | ExportChoice::Pptx => {
                    assert!(
                        starts_with(&bytes, b"PK"),
                        "{choice:?} is not a ZIP package"
                    );
                }
                ExportChoice::Png => {
                    assert!(
                        starts_with(&bytes, &[0x89, b'P', b'N', b'G']),
                        "PNG signature"
                    );
                }
                ExportChoice::Jpeg => assert!(starts_with(&bytes, &[0xFF, 0xD8]), "JPEG SOI"),
                ExportChoice::Tiff => {
                    assert!(starts_with(&bytes, b"II*\0"), "little-endian TIFF header")
                }
                ExportChoice::Html => {
                    let html = String::from_utf8_lossy(&bytes).to_lowercase();
                    assert!(html.contains("<html"), "HTML root element");
                    assert!(
                        html.contains("microsoft-excel-2019-sample"),
                        "HTML carries the document title"
                    );
                }
                ExportChoice::Rtf => {
                    assert!(starts_with(&bytes, b"{\\rtf"), "RTF header");
                }
            }
        }
    }

    #[test]
    fn export_without_a_document_reports_it_and_does_not_open_the_card() {
        let mut app = PdfxiApp::new();
        app.handle_export_command();
        assert_eq!(app.status(), "Open a document to export");
        assert!(!app.export_card_open());
        assert!(
            !app.tools_open,
            "the early return must not reveal the Tools panel either"
        );
        let error = app
            .export_document_to(Path::new("unused.txt"))
            .expect_err("no document");
        assert_eq!(error, "Open a document to export");
    }

    #[test]
    fn a_missing_parent_directory_is_created() {
        let mut app = app_with_excel();
        app.export_ui.format = ExportChoice::Text;
        let dir = export_dir("nested");
        let chosen = dir.join("deep").join("nested").join("doc.txt");
        app.export_to_path(&chosen).expect("nested export");
        assert!(chosen.is_file());
        assert!(
            app.status().contains("2 page(s)"),
            "status reports the page count: {}",
            app.status()
        );
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn numbered_collision_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_NUMBERED_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        let dir = export_dir("numbered");
        std::fs::write(dir.join("doc-page-2.png"), b"occupied").expect("existing page");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                let mut app = app_with_excel();
                app.set_theme_for_picture(theme);
                app.handle_export_command();
                app.export_ui.format = ExportChoice::Png;
                app.export_ui.dpi = 72;
                app.export_to_path(&dir.join("doc.png"))
                    .expect_err("occupied page");
                let frame = draw_with_scale(
                    &mut app,
                    egui::vec2(width as f32, 760.0),
                    None,
                    1.0,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                write_bmp(&folder.join(format!("{label}-{width}-export.bmp")), &frame);
                // BUG-157: the finished card names the first page file.
                let done = export_dir("numbered-done");
                app.export_to_path(&done.join("doc.png")).expect("export");
                let frame = draw_with_scale(
                    &mut app,
                    egui::vec2(width as f32, 760.0),
                    Some(egui::pos2(width as f32 - 30.0, 600.0)),
                    1.0,
                    &mut |app, ctx| {
                        // The last export line is at the end of the panel.
                        if ctx.input(|i| i.pointer.hover_pos().is_some()) {
                            ctx.input_mut(|i| i.smooth_scroll_delta.y = -2000.0);
                        }
                        app.frame_ui(ctx);
                    },
                );
                write_bmp(&folder.join(format!("{label}-{width}-pages.bmp")), &frame);
            }
        }
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn numbered_exports_preserve_occupied_pages_and_rollback_write_failures() {
        use std::io::Write;
        let mut app = app_with_excel();
        app.export_ui.format = ExportChoice::Png;
        app.export_ui.dpi = 72;
        let dir = export_dir("collisions");
        let chosen = dir.join("doc.png");
        let first = dir.join("doc-page-1.png");
        let second = dir.join("doc-page-2.png");
        for occupied in [&first, &second] {
            std::fs::write(occupied, b"original").expect("prior page");
            assert!(app.export_to_path(&chosen).is_err());
            assert_eq!(std::fs::read(occupied).expect("preserved"), b"original");
            assert_eq!(std::fs::read_dir(dir.path()).expect("folder").count(), 1);
            std::fs::remove_file(occupied).expect("clear fixture");
        }
        let pages = [(first, b"first".as_slice()), (second, b"second".as_slice())];
        // Both names pass preflight; the second exclusive open must fail.
        let duplicate = [pages[0].clone(), pages[0].clone()];
        let error = parts::write_pages(&duplicate, |_, _| panic!("unreserved write"))
            .expect_err("duplicate reservation");
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(!pages[0].0.exists());
        let mut writes = 0;
        let result = parts::write_pages(&pages, |file, bytes| {
            writes += 1;
            file.write_all(bytes)?;
            if writes == 2 {
                return Err(std::io::Error::other("part two failed"));
            }
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(writes, 2);
        assert_eq!(std::fs::read_dir(dir.path()).expect("rollback").count(), 0);
    }

    #[test]
    #[cfg(feature = "pdfium")]
    fn page_images_are_written_beside_the_chosen_path() {
        assert!(
            ExportFormat::Png.is_implemented(),
            "PNG must be implemented with the pdfium feature"
        );
        let mut app = app_with_excel();
        app.export_ui.format = ExportChoice::Png;
        app.export_ui.dpi = 72;
        let dir = export_dir("parts");
        let chosen = dir.join("doc.png");
        app.export_to_path(&chosen).expect("multi-part export");
        assert!(dir.join("doc-page-1.png").is_file());
        assert!(dir.join("doc-page-2.png").is_file());
        assert!(
            !chosen.is_file(),
            "multi-part output does not use the chosen path"
        );
        // BUG-157: the status, the notice and Copy path name a real file.
        let first = dir.join("doc-page-1.png");
        assert_eq!(app.export_ui.last_path.as_deref(), Some(first.as_path()));
        assert_eq!(app.export_ui.last_more, 1);
        let shown = format!("{} and 1 more file", first.display());
        assert!(app.status().contains(&shown), "{}", app.status());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1200.0, 900.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.state_mut().handle_export_command();
        harness.run_steps(6);
        harness.get_by_label_contains("doc-page-1.png");
        harness.get_by_label("Copy path").click();
        harness.step();
        let copied: Vec<String> = harness
            .output()
            .platform_output
            .commands
            .iter()
            .filter_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(copied, [first.display().to_string()]);

        // One file keeps the chosen path.
        let mut app = app_with_excel();
        app.export_ui.format = ExportChoice::Text;
        let chosen = dir.join("doc.txt");
        app.export_to_path(&chosen).expect("one file");
        assert_eq!(app.export_ui.last_path.as_deref(), Some(chosen.as_path()));
        assert_eq!(app.export_ui.last_more, 0);
        assert!(chosen.is_file());
    }

    /// The screen rect of a harness built with [`Harness::builder().with_size`].
    fn harness_screen(size: egui::Vec2) -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, size)
    }

    /// The Export card's format picker, found by its selected value.
    ///
    /// The shell frame carries other combo boxes (zoom, page layout, split
    /// view), so the picker is identified by the value it shows, not by being
    /// the only `ComboBox` in the tree.
    fn export_format_combo(harness: &Harness<'_, PdfxiApp>) -> egui::Rect {
        harness
            .query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|node| node.accesskit_node().value().as_deref() == Some("Plain text (.txt)"))
            .expect("the Export card draws its format picker")
            .rect()
    }

    /// BUG-081: `AppCommand::Export` wrote the status line but left the card in
    /// the Tools panel, which the user may have closed, so the frame showed no
    /// format options at all. Opening Export must show the card even when the
    /// panel was closed.
    #[test]
    fn opening_export_shows_its_format_options_with_the_tools_panel_closed() {
        use crate::design::metrics;

        for size in [egui::vec2(1280.0, 800.0), egui::vec2(800.0, 600.0)] {
            let mut app = app_with_excel();
            app.tools_open = false;
            app.dispatch(AppCommand::Export, None);
            assert!(app.export_card_open(), "the command opens the card");
            assert!(
                app.tools_open,
                "{size:?}: opening Export must make the card's panel visible"
            );

            let mut harness = Harness::builder()
                .with_size(size)
                .build_state(|ctx, app| app.frame_ui(ctx), app);
            harness.run_steps(3);

            // The card's own labels and picker are in the drawn frame.
            let label = harness.get_by_label("Convert this PDF to:").rect();
            let combo = export_format_combo(&harness);
            let screen = harness_screen(size);
            assert!(
                screen.contains_rect(combo),
                "{size:?}: the format picker {combo:?} must be on screen {screen:?}"
            );

            // The command bar also paints an Export button, so pick the card's
            // own button: it sits below the card's "Convert this PDF to:"
            // label, inside the right Tools panel. The vacuous earlier check
            // passed on the command-bar tile alone.
            let card_button = harness
                .query_all_by_role_and_label(egui::accesskit::Role::Button, "Export")
                .map(|node| node.rect())
                .find(|rect| rect.top() >= label.bottom() - 0.5)
                .expect("the Export card draws its own Export button below the label");
            assert!(
                screen.contains_rect(card_button),
                "{size:?}: the card's Export button {card_button:?} must be on screen {screen:?}"
            );
            assert!(
                card_button.left() >= screen.right() - metrics::TOOLS - 0.5,
                "{size:?}: the card's Export button {card_button:?} must be inside the right \
                 Tools panel, not the command bar"
            );
        }
    }

    /// BUG-081 follow-up: revealing the Tools panel must not rewrite the user's
    /// saved panel preference. A closed panel stays closed in `shell.toml`, so
    /// the next launch still honours the user's choice.
    #[test]
    fn opening_export_does_not_change_the_saved_tools_panel_preference() {
        use crate::ui::shell::preferences::{self as shell_preferences, ShellPreferences};

        let dir = export_dir("prefs");
        let path = dir.join("shell.toml");
        let closed = ShellPreferences {
            tools_open: false,
            reduce_motion: false,
        };
        shell_preferences::save(&path, &closed).expect("write the closed preference");

        let mut app = app_with_excel();
        app.shell_prefs_path = Some(path.clone());
        app.shell_prefs = closed;
        app.tools_open = false;

        app.dispatch(AppCommand::Export, None);
        assert!(app.export_card_open(), "the command opens the card");
        assert!(
            app.tools_open,
            "the command reveals the panel for this frame"
        );
        assert!(
            !app.shell_prefs.tools_open,
            "the in-memory preference still says the panel was closed"
        );
        let saved = shell_preferences::load(&path);
        assert!(
            !saved.tools_open,
            "the saved shell.toml still says the panel was closed"
        );
    }

    /// BUG-073: the picker asked for 190 points inside a 206-point panel whose
    /// side margins are 14 and 12, so it overran the content box and touched the
    /// window edge. It must keep the panel's own side margins at every width and
    /// every display scale.
    #[test]
    fn the_format_picker_keeps_the_panel_side_margins() {
        use crate::design::metrics;
        const LEFT_INSET: f32 = 12.0;
        const RIGHT_INSET: f32 = 12.0;

        for pixels_per_point in [1.0_f32, 1.5, 2.0] {
            for size in [egui::vec2(1280.0, 800.0), egui::vec2(800.0, 600.0)] {
                let mut app = app_with_excel();
                app.tools_open = true;
                app.dispatch(AppCommand::Export, None);

                let mut harness = Harness::builder()
                    .with_size(size)
                    .with_pixels_per_point(pixels_per_point)
                    .build_state(|ctx, app| app.frame_ui(ctx), app);
                harness.run_steps(3);

                let combo = export_format_combo(&harness);
                // AccessKit bounds are physical pixels at the harness scale, so
                // the screen, panel and insets are scaled to match.
                let scale = pixels_per_point;
                let screen = harness_screen(size * scale);
                // The Tools panel is flush with the right window edge.
                let panel_left = screen.right() - metrics::TOOLS * scale;
                assert!(
                    combo.left() >= panel_left + LEFT_INSET * scale - 1.0,
                    "{size:?} at {pixels_per_point}x: the picker {combo:?} must keep the panel's \
                     left inset ({panel_left} + {LEFT_INSET})"
                );
                assert!(
                    combo.right() <= screen.right() - RIGHT_INSET * scale + 1.0,
                    "{size:?} at {pixels_per_point}x: the picker {combo:?} must stop at the \
                     panel's right inset, not reach the window edge {}",
                    screen.right()
                );
                assert!(
                    combo.width() <= (metrics::TOOLS - LEFT_INSET - RIGHT_INSET) * scale + 1.0,
                    "{size:?} at {pixels_per_point}x: the picker width {} must fit the panel \
                     content box",
                    combo.width()
                );
            }
        }
    }

    /// BUG-090: the JPEG quality row (label, slider and number box) overran the
    /// 180-point panel content box, so the label was cut off. Every part of the
    /// row must stay inside the panel's side margins at every review window and
    /// display scale, and the number box must stay usable.
    #[test]
    #[cfg(feature = "pdfium")]
    fn the_jpeg_quality_row_fits_the_panel_content_box() {
        use crate::design::metrics;
        const LEFT_INSET: f32 = 12.0;
        const RIGHT_INSET: f32 = 12.0;

        for pixels_per_point in [1.0_f32, 1.5, 2.0] {
            for size in [
                egui::vec2(800.0, 600.0),
                egui::vec2(1280.0, 800.0),
                egui::vec2(800.0, 400.0),
            ] {
                let mut app = app_with_excel();
                app.tools_open = true;
                app.dispatch(AppCommand::Export, None);
                app.export_ui.format = ExportChoice::Jpeg;

                let mut harness = Harness::builder()
                    .with_size(size)
                    .with_pixels_per_point(pixels_per_point)
                    .build_state(|ctx, app| app.frame_ui(ctx), app);
                harness.run_steps(3);

                let scale = pixels_per_point;
                let screen = harness_screen(size * scale);
                let content_left = screen.right() - (metrics::TOOLS - LEFT_INSET) * scale;
                let content_right = screen.right() - RIGHT_INSET * scale;

                let label = harness
                    .get_by_role_and_label(egui::accesskit::Role::Label, "JPEG quality")
                    .rect();
                let slider = harness.get_by_role(egui::accesskit::Role::Slider).rect();
                let number = harness
                    .get_by_role(egui::accesskit::Role::SpinButton)
                    .rect();
                for (part, rect) in [
                    ("quality label", label),
                    ("quality slider", slider),
                    ("quality number box", number),
                ] {
                    assert!(
                        rect.left() >= content_left - 1.0,
                        "{size:?} at {pixels_per_point}x: the {part} {rect:?} must keep the \
                         panel's left inset ({content_left})"
                    );
                    assert!(
                        rect.right() <= content_right + 1.0,
                        "{size:?} at {pixels_per_point}x: the {part} {rect:?} must stop at the \
                         panel's right inset ({content_right}), not run past the panel"
                    );
                }
                assert!(
                    slider.height() >= crate::design::metrics::CONTROL * scale - 1.0,
                    "{size:?} at {pixels_per_point}x: the slider keeps the 32-point control \
                     height, got {}",
                    slider.height()
                );
                assert!(
                    number.width() >= 32.0 * scale,
                    "{size:?} at {pixels_per_point}x: the number box must stay usable, got {}",
                    number.width()
                );
            }
        }
    }

    /// BUG-090: a failed export says in plain words what failed and shows no
    /// full path or raw OS error code.
    #[test]
    fn a_failed_export_explains_itself_without_paths_or_codes() {
        let mut app = app_with_excel();
        app.export_ui.format = ExportChoice::Text;
        let dir = export_dir("failed");
        // A directory at the destination makes `fs::write` fail, the same
        // failure a locked or unwritable file produces.
        let chosen = dir.join("document.txt");
        std::fs::create_dir(&chosen).expect("destination directory");

        let error = app
            .export_to_path(&chosen)
            .expect_err("writing over a directory fails");
        assert!(
            error.starts_with(
                "Export failed: PDFXI could not write the file. Check that the folder exists \
                 and that you may save there."
            ),
            "the summary must be plain words: {error}"
        );
        assert!(
            !error.contains("(os error 5)"),
            "the raw OS error code must not stand alone: {error}"
        );
        assert!(
            !error.contains(&dir.display().to_string()),
            "the full export path must not appear: {error}"
        );
        assert!(
            !error.contains("C:\\"),
            "no drive-qualified path may appear: {error}"
        );
        let shown = app
            .export_ui
            .error
            .as_deref()
            .expect("the card stores the failure");
        assert_eq!(shown, error, "the card shows the same plain message");
        assert!(
            app.status()
                .starts_with("Export failed: PDFXI could not write the file."),
            "the status line is plain too: {}",
            app.status()
        );
    }

    /// BUG-090: the last-export line shows only the file name and its folder,
    /// never the drive or user name. The full path stays available through the
    /// tooltip and the Copy path button.
    #[cfg(windows)] // The path is a Windows path.
    #[test]
    fn the_last_export_line_hides_the_full_path_but_copies_it() {
        const FULL: &str = "C:\\Users\\someone\\Documents\\Quarterly reports\\2026\\report.pdf";
        let mut app = app_with_excel();
        app.handle_export_command();
        app.export_ui.last_path = Some(PathBuf::from(FULL));

        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        harness.run_steps(4);

        harness.get_by_label("Last export: report.pdf in 2026");
        assert!(
            !harness
                .query_all_by_label(&format!("Last export: {}", Path::new(FULL).display()))
                .next()
                .is_some(),
            "the card must not draw the full path"
        );

        let copy = harness.get_by_label("Copy path").rect();
        let metrics = card_metrics(&harness);
        assert!(
            metrics.clip.contains_rect(copy),
            "the Copy path button {copy:?} must be inside the panel viewport {:?}",
            metrics.clip
        );
        harness.get_by_label("Copy path").click();
        // The copy command is part of the frame that handles the click; read
        // that frame's output before the next frame clears it.
        harness.run_steps(1);
        let copied = harness
            .output()
            .platform_output
            .commands
            .iter()
            .find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            });
        assert_eq!(
            copied.as_deref(),
            Some(FULL),
            "Copy path must put the full path on the clipboard"
        );
    }

    /// BUG-098: a create-folder failure must name only the folder the person
    /// chose, never a path. Before the fix the message did not name the chosen
    /// folder at all; the original card also reported that the older
    /// sanitizer path could cut a directory at its first space. This test pins
    /// the current behavior: the final component is shown, the full path is not.
    #[test]
    fn a_create_folder_failure_names_only_the_chosen_folder() {
        let dir = export_dir("create-folder");
        // A file where the folder should go makes `create_dir_all` fail.
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"not a folder").expect("create the blocking file");
        let chosen = blocker.join("Quarterly reports").join("document.txt");

        let mut app = app_with_excel();
        app.export_ui.format = ExportChoice::Text;
        let error = app
            .export_to_path(&chosen)
            .expect_err("a file cannot contain a folder");

        assert!(
            error.contains("could not create \"Quarterly reports\""),
            "the failure must name the quoted folder the person chose: {error}"
        );
        assert!(
            !error.contains("folder the chosen folder")
                && !error.contains("the folder \"Quarterly"),
            "the template must not stack a label onto its own noun: {error}"
        );
        for leaked in ["C:\\", "D:\\", "blocker", "target\\tmp"] {
            assert!(
                !error.contains(leaked),
                "{leaked:?} must not appear in the folder failure: {error}"
            );
        }
        assert!(
            !error.contains("Quarterly reports\\document.txt")
                && !error.contains("Quarterly reports\\\\document.txt"),
            "the failure must not show a path: {error}"
        );
    }

    /// BUG-098: a file saved directly in the profile root would read
    /// `report.pdf in <name>`, repeating the account name. The immediate folder
    /// is hidden when it is that root or another account's conventional home;
    /// a real folder still shows. The Windows verbatim forms must match too.
    #[cfg(windows)] // Drive letters and verbatim prefixes exist only there.
    #[test]
    fn the_last_export_line_hides_a_profile_root_folder_only() {
        let root = Path::new("C:\\Users\\Bob Smith");
        assert_eq!(
            short_export_path_with(Path::new("C:\\Users\\Bob Smith\\report.pdf"), Some(root)),
            "report.pdf",
            "the profile root folder is the account name and must be hidden"
        );
        assert_eq!(
            short_export_path_with(
                Path::new("C:\\Users\\Bob Smith\\Documents\\report.pdf"),
                Some(root),
            ),
            "report.pdf in Documents",
            "a real folder below the profile root must still show"
        );
        assert_eq!(
            short_export_path_with(
                Path::new("c:/users/bob smith/report.pdf"),
                Some(Path::new("C:\\Users\\Bob Smith")),
            ),
            "report.pdf",
            "the comparison ignores case and separator style"
        );
        assert_eq!(
            short_export_path_with(
                Path::new("\\\\?\\C:\\Users\\Bob Smith\\report.pdf"),
                Some(root),
            ),
            "report.pdf",
            "the Windows verbatim prefix must be ignored"
        );
        assert_eq!(
            short_export_path_with(
                Path::new("\\\\?\\UNC\\server\\share\\report.pdf"),
                Some(Path::new("\\\\server\\share")),
            ),
            "report.pdf",
            "the Windows verbatim UNC prefix must be ignored"
        );
        assert_eq!(
            short_export_path_with(
                Path::new("\\\\?\\D:\\Bob\\report.pdf"),
                Some(Path::new("D:\\Bob")),
            ),
            "report.pdf",
            "a verbatim drive path must match its normal form"
        );
        assert_eq!(
            short_export_path_with(
                Path::new("\\\\?\\UNC\\server\\share\\Bob\\report.pdf"),
                Some(Path::new("\\\\server\\share\\Bob")),
            ),
            "report.pdf",
            "a verbatim UNC path must match its normal form"
        );
        assert_eq!(
            short_export_path_with(Path::new("D:\\Users\\bob\\report.pdf"), Some(root)),
            "report.pdf",
            "another account's home under Users must be neutralised"
        );
        assert_eq!(
            short_export_path_with(Path::new("D:\\Users\\bob\\work\\report.pdf"), Some(root)),
            "report.pdf in work",
            "a real folder below another account's home still shows"
        );
        assert_eq!(
            short_export_path_with(Path::new("D:\\Bob\\report.pdf"), Some(root)),
            "report.pdf in Bob",
            "an unrelated folder named like an account is not guessed (narrow policy)"
        );
        // Without a known root only conventional home locations are hidden.
        assert_eq!(
            short_export_path_with(Path::new("C:\\Users\\Bob Smith\\report.pdf"), None),
            "report.pdf"
        );
        assert_eq!(
            short_export_path_with(Path::new("D:\\Documents\\report.pdf"), None),
            "report.pdf in Documents"
        );
    }

    /// The same rule for a home folder on macOS and Linux.
    #[cfg(not(windows))]
    #[test]
    fn a_unix_home_folder_name_is_hidden() {
        let home = Path::new("/home/bob");
        let short = |path: &str| short_export_path_with(Path::new(path), Some(home));
        assert_eq!(short("/home/bob/report.pdf"), "report.pdf");
        assert_eq!(
            short("/home/bob/Documents/report.pdf"),
            "report.pdf in Documents"
        );
        assert_eq!(
            failed_folder_label_with(Path::new("/home/bob"), Some(home)),
            "the chosen folder"
        );
        assert_eq!(
            failed_folder_label_with(Path::new("/home/bob/Reports"), Some(home)),
            "\"Reports\""
        );
    }

    /// BUG-098: the create-folder label is the final component, quoted, and a
    /// profile root (or another account's home) becomes `the chosen folder`.
    #[cfg(windows)]
    #[test]
    fn a_failed_folder_label_names_the_folder_or_neutralises_a_home() {
        let root = Path::new("C:\\Users\\Bob Smith");
        assert_eq!(
            failed_folder_label_with(
                Path::new("C:\\Users\\Bob Smith\\Documents\\Quarterly reports"),
                Some(root),
            ),
            "\"Quarterly reports\"",
            "a real folder is named, quoted"
        );
        assert_eq!(
            failed_folder_label_with(Path::new("C:\\Users\\Bob Smith"), Some(root)),
            "the chosen folder",
            "the profile root is the account name"
        );
        assert_eq!(
            failed_folder_label_with(Path::new("\\\\?\\C:\\Users\\Bob Smith"), Some(root)),
            "the chosen folder",
            "the verbatim profile root is the same place"
        );
        assert_eq!(
            failed_folder_label_with(Path::new("\\\\?\\D:\\Bob"), Some(Path::new("D:\\Bob"))),
            "the chosen folder",
            "a verbatim drive path must match its normal form"
        );
        assert_eq!(
            failed_folder_label_with(
                Path::new("\\\\?\\UNC\\server\\share\\Bob"),
                Some(Path::new("\\\\server\\share\\Bob")),
            ),
            "the chosen folder",
            "a verbatim UNC path must match its normal form"
        );
        assert_eq!(
            failed_folder_label_with(Path::new("D:\\Users\\bob"), Some(root)),
            "the chosen folder",
            "another account's home is neutralised"
        );
        assert_eq!(
            failed_folder_label_with(Path::new("D:\\Bob"), Some(root)),
            "\"Bob\"",
            "an unrelated folder named like an account is not guessed (narrow policy)"
        );
    }

    /// BUG-119: Rust parses `\\?\C:/Users/Bob/report.pdf` as one verbatim
    /// prefix (the forward slash after `C:` stops `\\?\C:` from being a verbatim
    /// disk), so `Path::file_name` is `None`. The pre-fix fallback drew
    /// `path.display()` and the card leaked the whole path. The display name
    /// must be the last component of the normalised text.
    #[test]
    #[cfg(windows)]
    fn a_mixed_separator_verbatim_path_does_not_show_the_full_path() {
        let mixed = Path::new(r"\\?\C:/Users/Bob/report.pdf");
        assert!(
            mixed.file_name().is_none(),
            "the mixed-separator verbatim path is one prefix component"
        );
        let shown = short_export_path_with(mixed, Some(Path::new(r"C:\Users\Bob")));
        assert_eq!(shown, "report.pdf", "only the file name may show");
        for leaked in ["C:", "Users", "Bob", "/", "\\"] {
            assert!(
                !shown.contains(leaked),
                "{leaked:?} must not appear in the shortened path: {shown}"
            );
        }
        // A bare verbatim root has no file name at all and gets a neutral label.
        assert_eq!(
            short_export_path_with(Path::new(r"\\?\C:"), None),
            "the chosen file"
        );
        assert_eq!(
            short_export_path_with(Path::new(r"\\?\C:/"), None),
            "the chosen file"
        );
        // Review follow-up: `\\?\C:report.pdf` is also one verbatim component,
        // so the old drive-only guard let its text through as `c:report.pdf`.
        // A colon cannot occur in a Windows file name, so any component that
        // still has one is refused.
        assert_eq!(
            short_export_path_with(Path::new(r"\\?\C:report.pdf"), None),
            "the chosen file",
            "a drive-relative verbatim component with a colon must be neutral"
        );
    }

    /// BUG-119: `normalized_path` folds ASCII case only, like
    /// `shell::empty_state`. This pins the documented limit: the Windows home
    /// matching stays ASCII-insensitive, while a relocated profile whose account
    /// name differs only in a non-ASCII letter is not recognised.
    #[test]
    #[cfg(windows)]
    fn normalized_path_compares_ascii_case_but_not_non_ascii_case() {
        assert!(same_path(
            Path::new(r"C:\Users\Bob"),
            Path::new(r"c:\users\bob")
        ));
        assert!(
            !same_path(Path::new(r"C:\Users\Üser"), Path::new(r"C:\Users\üser")),
            "ASCII-only folding leaves the non-ASCII letters distinct"
        );
        assert_eq!(
            short_export_path_with(
                Path::new(r"D:\People\Üser\report.pdf"),
                Some(Path::new(r"D:\People\üser")),
            ),
            "report.pdf in Üser",
            "the documented limit: a non-ASCII case difference is not folded"
        );
    }

    /// BUG-119: a folder whose own final component is literally `Users` or
    /// `home` is an ordinary folder, not a home container. The home rule looks
    /// at the component *above* the folder, so the folder name stays visible
    /// and carries no account name.
    #[test]
    fn a_folder_named_users_or_home_is_shown_and_not_treated_as_a_home_container() {
        for folder in ["Users", "home"] {
            let path = PathBuf::from(r"D:\Data").join(folder).join("report.pdf");
            assert_eq!(
                short_export_path_with(&path, None),
                format!("report.pdf in {folder}"),
                "a folder literally named {folder:?} is safe to show"
            );
            let parent = Path::new(r"D:\Data").join(folder);
            assert_eq!(
                failed_folder_label_with(&parent, None),
                format!("\"{folder}\""),
                "the create-folder label names the ordinary folder {folder:?}"
            );
        }
    }

    /// BUG-098: presentation mode returns from `update` before `frame_ui`, so a
    /// reveal queued by an Export dispatch there is never consumed and fires on
    /// the next panel open. The dispatch must not queue that reveal.
    #[test]
    fn export_while_presenting_does_not_leave_a_reveal_for_a_later_panel_open() {
        let mut app = app_with_excel();
        app.export_ui.open = true;
        // Presentation mode hides the Tools panel and the shell draws only the
        // slide; nothing can consume the reveal in this frame.
        app.apply_launch_presentation(true);
        assert!(app.is_presenting());
        assert!(!app.tools_open);

        app.dispatch(AppCommand::Export, None);
        assert!(
            !app.export_ui.reveal,
            "a dispatch that frame_ui cannot draw must not queue a reveal"
        );
        assert!(
            !app.tools_open,
            "presentation mode keeps the Tools panel hidden"
        );

        // Leaving presentation and opening the panel later must not act on a
        // request that was never drawn.
        app.apply_launch_presentation(false);
        app.tools_open = true;
        assert!(
            !app.export_ui.reveal,
            "the next panel open must not replay a reveal from presentation"
        );
    }

    /// BUG-098: the JPEG quality number box is a drag control, but a keyboard
    /// user must also be able to type a value. Focusing the box and typing then
    /// pressing Enter sets the quality.
    #[test]
    #[cfg(feature = "pdfium")]
    fn the_jpeg_quality_box_accepts_typed_keyboard_entry() {
        let mut app = app_with_excel();
        app.tools_open = true;
        app.dispatch(AppCommand::Export, None);
        app.export_ui.format = ExportChoice::Jpeg;
        app.export_ui.jpeg_quality = 90;

        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        harness.run_steps(3);

        harness
            .get_by_role(egui::accesskit::Role::SpinButton)
            .focus();
        harness.run_steps(2);
        assert!(
            harness
                .get_by_role(egui::accesskit::Role::SpinButton)
                .accesskit_node()
                .is_focused(),
            "the JPEG quality box must take keyboard focus"
        );

        harness
            .get_by_role(egui::accesskit::Role::SpinButton)
            .type_text("35");
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run_steps(2);

        assert_eq!(
            harness.state().export_ui.jpeg_quality,
            35,
            "typing 35 and pressing Enter must set the JPEG quality"
        );
    }

    /// The card rect and panel clip rect recorded by the last drawn frame.
    fn card_metrics(harness: &Harness<'_, PdfxiApp>) -> ExportCardMetrics {
        harness
            .ctx
            .data(|data| data.get_temp::<ExportCardMetrics>(egui::Id::new(EXPORT_CARD_METRICS_ID)))
            .expect("the Export card records its rect and clip")
    }

    /// The visible clip rect of the open format popup.
    fn popup_clip(harness: &Harness<'_, PdfxiApp>) -> egui::Rect {
        harness
            .ctx
            .data(|data| data.get_temp::<egui::Rect>(egui::Id::new(EXPORT_POPUP_CLIP_ID)))
            .expect("the open format popup records its clip rect")
    }

    /// Every format this build can actually write.
    fn implemented_choices() -> Vec<ExportChoice> {
        ExportChoice::ALL
            .into_iter()
            .filter(|choice| choice.to_format().is_implemented())
            .collect()
    }

    /// Click the format picker to open its popup, then let it settle.
    ///
    /// The pointer events use the picker's layout rect in points, not the
    /// scaled AccessKit rect, so the click lands at every display scale.
    fn open_format_popup(harness: &mut Harness<'_, PdfxiApp>) {
        let picker = harness
            .ctx
            .data(|data| data.get_temp::<egui::Rect>(egui::Id::new(EXPORT_PICKER_RECT_ID)))
            .expect("the card records the picker rect");
        let at = picker.center();
        harness.event(egui::Event::PointerMoved(at));
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        // The popup learns its size on the frame it opens and aligns itself on
        // the next frame.
        harness.run_steps(3);
    }

    /// Wheel `lines` at `at`; positive lines scroll toward the top.
    fn wheel(harness: &mut Harness<'_, PdfxiApp>, at: egui::Pos2, lines: f32) {
        harness.event(egui::Event::PointerMoved(at));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, lines),
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }

    /// BUG-081 reviewer finding 3: the card must land inside the Tools panel's
    /// scroll viewport, not merely somewhere on screen. The panel's own metrics
    /// are private to `tools_panel.rs`; the card records its rect and the clip
    /// rect it was drawn inside, which is the same viewport.
    /// T-0515: the reveal must show the card's primary Export action, not only
    /// its top edge. Before this test the card top and picker were inside the
    /// viewport while the Export button was cut by the panel bottom.
    #[test]
    fn opening_export_reveals_the_export_button_inside_the_viewport() {
        for size in [
            egui::vec2(1280.0, 800.0),
            egui::vec2(800.0, 600.0),
            egui::vec2(800.0, 400.0),
        ] {
            let mut app = app_with_excel();
            app.tools_open = false;
            app.dispatch(AppCommand::Export, None);

            let mut harness = Harness::builder()
                .with_size(size)
                .build_state(|ctx, app| app.frame_ui(ctx), app);
            harness.run_steps(3);

            let metrics = card_metrics(&harness);
            let export = harness
                .query_all_by_role_and_label(egui::accesskit::Role::Button, "Export")
                .map(|node| node.rect())
                .max_by(|a, b| a.top().total_cmp(&b.top()))
                .expect("the Export button is drawn");
            let export = egui::Rect::from_min_max(
                export.min / harness.ctx.pixels_per_point(),
                export.max / harness.ctx.pixels_per_point(),
            );
            assert!(
                metrics.clip.contains_rect(export),
                "{size:?}: the Export button {export:?} must be inside the panel viewport {:?}",
                metrics.clip
            );
        }
    }

    #[test]
    fn opening_export_reveals_the_card_inside_the_scroll_viewport() {
        for size in [egui::vec2(1280.0, 800.0), egui::vec2(800.0, 600.0)] {
            let mut app = app_with_excel();
            app.tools_open = false;
            app.dispatch(AppCommand::Export, None);

            let mut harness = Harness::builder()
                .with_size(size)
                .build_state(|ctx, app| app.frame_ui(ctx), app);
            harness.run_steps(3);

            let metrics = card_metrics(&harness);
            assert!(
                metrics.card.top() >= metrics.clip.top() - 1.0
                    && metrics.card.top() <= metrics.clip.bottom() - 1.0,
                "{size:?}: the revealed card top {:?} must be inside the panel viewport {:?}",
                metrics.card.top(),
                metrics.clip
            );
            let combo = export_format_combo(&harness);
            assert!(
                metrics.clip.contains_rect(combo),
                "{size:?}: the format picker {combo:?} must be inside the panel viewport {:?}",
                metrics.clip
            );
        }
    }

    /// BUG-081 reviewer finding 3: after the single reveal, the user's wheel
    /// position must win. No later frame may scroll the card back.
    #[test]
    fn the_export_reveal_is_one_shot_and_does_not_fight_the_wheel() {
        // Short enough that the tools content overflows, so the wheel has
        // somewhere to go after the one-shot reveal.
        let size = egui::vec2(800.0, 400.0);
        let mut app = app_with_excel();
        app.tools_open = false;
        app.dispatch(AppCommand::Export, None);
        let mut harness = Harness::builder()
            .with_size(size)
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        harness.run_steps(3);

        let revealed = card_metrics(&harness);
        assert!(
            revealed.clip.contains_rect(export_format_combo(&harness)),
            "the reveal must put the picker inside the viewport first: {:?}",
            revealed
        );
        // Let the reveal's scroll animation settle before the wheel.
        harness.run_steps(10);
        let revealed = card_metrics(&harness);

        // Wheel over the panel, then let frames run with no input: whatever
        // the wheel did, no later frame may scroll the card again (the reveal
        // used to re-fire every frame and fight the user). At the tight drawer
        // size the revealed card fills the scroll viewport, so the wheel's own
        // move is asserted by the tools-panel scroll tests instead.
        let viewport = revealed.clip;
        let wheel_at = egui::pos2(viewport.center().x, viewport.top() + 8.0);
        for _ in 0..10 {
            wheel(&mut harness, wheel_at, 1.0);
        }
        let after_wheel = card_metrics(&harness);
        harness.run_steps(8);
        let after = card_metrics(&harness);
        assert!(
            (after.card.top() - after_wheel.card.top()).abs() <= 0.5,
            "no frame after the wheel may move the card again: {:?} -> {:?}",
            after_wheel.card,
            after.card
        );
    }

    /// BUG-073: the popup must stay on screen at every review size and display
    /// scale, and every implemented format must be reachable inside it by
    /// scrolling the popup itself. The app's 32-point control height is kept.
    #[test]
    fn the_format_popup_stays_inside_the_screen_and_reaches_every_choice() {
        for pixels_per_point in [1.0_f32, 1.5, 2.0] {
            for size in [egui::vec2(1280.0, 800.0), egui::vec2(800.0, 600.0)] {
                let mut app = app_with_excel();
                app.tools_open = true;
                app.dispatch(AppCommand::Export, None);

                let mut harness = Harness::builder()
                    .with_size(size)
                    .with_pixels_per_point(pixels_per_point)
                    .build_state(|ctx, app| app.frame_ui(ctx), app);
                harness.run_steps(3);
                open_format_popup(&mut harness);

                let scale = pixels_per_point;
                let screen = harness_screen(size * scale);
                let popup_points = popup_clip(&harness);
                let popup = egui::Rect::from_min_size(
                    popup_points.min * scale,
                    popup_points.size() * scale,
                );
                assert!(
                    screen.contains_rect(popup),
                    "{size:?} at {pixels_per_point}x: the popup {popup:?} must be inside the \
                     screen {screen:?}"
                );
                let picker_points = harness
                    .ctx
                    .data(|data| data.get_temp::<egui::Rect>(egui::Id::new(EXPORT_PICKER_RECT_ID)))
                    .expect("the card records the picker rect");
                let picker = egui::Rect::from_min_size(
                    picker_points.min * scale,
                    picker_points.size() * scale,
                );
                // Pointer events use points; the assertions use scaled rects.
                let wheel_at = egui::pos2(picker_points.center().x, popup_points.center().y);

                let choices = implemented_choices();
                let mut seen = vec![false; choices.len()];
                for step in 0..240 {
                    let popup_points = harness
                        .ctx
                        .data(|data| {
                            data.get_temp::<egui::Rect>(egui::Id::new(EXPORT_POPUP_CLIP_ID))
                        })
                        .unwrap_or_else(|| panic!("popup closed at step {step}"));
                    let popup = egui::Rect::from_min_size(
                        popup_points.min * scale,
                        popup_points.size() * scale,
                    );
                    for (index, choice) in choices.iter().enumerate() {
                        let items: Vec<egui::Rect> = harness
                            .query_all_by_label(choice.label())
                            .map(|node| node.rect())
                            .collect();
                        assert!(
                            !items.is_empty(),
                            "{size:?}: the popup must offer {choice:?} ({})",
                            choice.label()
                        );
                        for item in items {
                            // A visible item is painted inside the popup; the
                            // layout rect of a scrolled-out item may extend
                            // past it vertically, but never sideways.
                            assert!(
                                item.left() >= picker.left() - 1.0
                                    && item.right() <= picker.right() + 1.0,
                                "{size:?} at {pixels_per_point}x: item {item:?} for {choice:?} \
                                 must stay inside the popup width {picker:?}"
                            );
                            if popup.contains_rect(item) {
                                assert!(
                                    screen.contains_rect(item),
                                    "{size:?} at {pixels_per_point}x: visible item {item:?} for \
                                     {choice:?} must be inside the screen {screen:?}"
                                );
                                seen[index] = true;
                            }
                        }
                    }
                    if seen.iter().all(|value| *value) {
                        break;
                    }
                    wheel(&mut harness, wheel_at, -1.0);
                }

                let missing: Vec<&str> = choices
                    .iter()
                    .zip(seen.iter())
                    .filter(|(_, visible)| !**visible)
                    .map(|(choice, _)| choice.label())
                    .collect();
                assert!(
                    missing.is_empty(),
                    "{size:?} at {pixels_per_point}x: these formats never became fully visible \
                     in the popup: {missing:?}"
                );
            }
        }
    }

    /// Whether the format popup was open in the last drawn frame.
    fn popup_is_open(harness: &Harness<'_, PdfxiApp>) -> bool {
        harness
            .ctx
            .data(|data| data.get_temp::<bool>(egui::Id::new(EXPORT_POPUP_OPEN_ID)))
            .unwrap_or(false)
    }

    /// Whether the closed picker shows `choice` as its value.
    fn picker_shows(harness: &Harness<'_, PdfxiApp>, choice: ExportChoice) -> bool {
        harness
            .query_all_by_role(egui::accesskit::Role::ComboBox)
            .any(|node| node.accesskit_node().value().as_deref() == Some(choice.label()))
    }

    /// Focus the closed format picker's button.
    fn focus_picker(harness: &mut Harness<'_, PdfxiApp>) {
        harness
            .query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|node| node.accesskit_node().value().as_deref() == Some("Plain text (.txt)"))
            .expect("the Export card draws its format picker")
            .focus();
        harness.run();
    }

    /// Focus the Tools search field.
    fn focus_search_field(harness: &mut Harness<'_, PdfxiApp>) {
        harness
            .get_by_role_and_label(egui::accesskit::Role::TextInput, "Search tools")
            .focus();
        harness.run();
    }

    /// The popup item that currently has keyboard focus, if any.
    fn focused_format_choice(harness: &Harness<'_, PdfxiApp>) -> Option<ExportChoice> {
        implemented_choices().into_iter().find(|choice| {
            harness
                .query_all_by_label(choice.label())
                .any(|node| node.is_focused())
        })
    }

    /// BUG-073: egui's standard keyboard behaviour must change the format
    /// exactly once. The combo button opens the popup, Tab moves to a popup
    /// item, Enter selects that item and closes the popup, and the closed
    /// picker shows the new value.
    #[test]
    fn the_picker_uses_egui_keyboard_selection_without_double_moving() {
        let mut app = app_with_excel();
        app.tools_open = true;
        app.dispatch(AppCommand::Export, None);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        harness.run_steps(3);

        let before = harness.state().export_ui.format;
        focus_picker(&mut harness);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(2);
        assert!(
            popup_is_open(&harness),
            "Enter on the focused picker opens the popup"
        );

        // egui may already focus the selected item; Tab walks the menu until a
        // different format has focus.
        let mut target = None;
        for _ in 0..8 {
            if let Some(choice) = focused_format_choice(&harness)
                && choice != before
            {
                target = Some(choice);
                break;
            }
            harness.key_press(egui::Key::Tab);
            harness.run();
        }
        let target = target.expect("the popup exposes a focusable later format");
        assert!(
            popup_is_open(&harness),
            "moving focus inside the popup must not close it"
        );

        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert_eq!(
            harness.state().export_ui.format,
            target,
            "Enter must select exactly the focused format, not a second step"
        );
        assert!(
            !popup_is_open(&harness),
            "Enter on a focused item closes the popup"
        );
        assert!(
            picker_shows(&harness, target),
            "the closed picker must show {}",
            target.label()
        );
    }

    /// BUG-073 reviewer finding 1: keys must not reach the format or the search
    /// field when neither is the focused popup item. Both with the popup closed
    /// and with it open while the Tools search field has focus, ArrowDown/Enter
    /// leave the format and the search text alone.
    #[test]
    fn arrows_and_enter_leave_the_format_and_search_text_alone() {
        const SEARCH: &str = "report";
        let mut app = app_with_excel();
        app.tools_open = true;
        app.tools_search = SEARCH.to_owned();
        app.dispatch(AppCommand::Export, None);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        harness.run_steps(3);

        let before = harness.state().export_ui.format;

        // Closed popup, search field focused.
        focus_search_field(&mut harness);
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(
            harness.state().export_ui.format,
            before,
            "ArrowDown/Enter with the popup closed must not change the format"
        );
        assert_eq!(harness.state().tools_search, SEARCH);

        // Open popup, but the search field owns the keyboard. This is the
        // high-severity case: no key handler may act behind the focused field.
        open_format_popup(&mut harness);
        focus_search_field(&mut harness);
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(
            harness.state().export_ui.format,
            before,
            "ArrowDown/Enter with the search field focused must not change the format"
        );
        assert_eq!(harness.state().tools_search, SEARCH);
    }

    /// BUG-073 reviewer finding 5: Escape closes the standard popup without
    /// selecting a format or leaving it in another state.
    #[test]
    fn escape_closes_the_format_popup_without_changing_it() {
        let mut app = app_with_excel();
        app.tools_open = true;
        app.dispatch(AppCommand::Export, None);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        harness.run_steps(3);
        open_format_popup(&mut harness);
        let before = harness.state().export_ui.format;

        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(!popup_is_open(&harness), "Escape must close the popup");
        assert_eq!(
            harness.state().export_ui.format,
            before,
            "Escape must not change the selected format"
        );
    }

    /// Offscreen open-popup pictures for this task.
    ///
    /// This mirrors the software rasterizer in `shell/shots.rs`, which fixes a
    /// 1.5x scale and is owned by another task. The local copy takes the scale
    /// as a parameter and clicks the picker with synthetic events, so no window
    /// and no real pointer are used.
    #[cfg(feature = "pdfium")]
    mod pictures {
        use super::*;
        use crate::settings::ThemePreference;
        use egui::{Color32, ColorImage, TextureId, pos2, vec2};
        use std::collections::HashMap;
        use std::path::Path;

        /// A drawn frame: opaque RGB pixels.
        struct Frame {
            width: usize,
            height: usize,
            pixels: Vec<Color32>,
        }

        fn apply_textures(
            textures: &mut HashMap<TextureId, ColorImage>,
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

        fn sample(texture: &ColorImage, u: f32, v: f32) -> [f32; 4] {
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
            texture: &ColorImage,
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
                    let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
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
                    *target = Color32::from_rgb(blend(0), blend(1), blend(2));
                }
            }
        }

        /// Run the real frame and draw it.
        ///
        /// `click_picker` clicks the format picker at steps 4/5 so the open
        /// popup can be pictured. `scroll` wheels the Tools panel to the end
        /// from step 4 so the Export card is in view.
        fn draw(
            app: &mut PdfxiApp,
            size: egui::Vec2,
            scale: f32,
            click_picker: bool,
            scroll: bool,
        ) -> Frame {
            let ctx = egui::Context::default();
            let mut textures = HashMap::new();
            let mut output = None;
            for step in 0..22 {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
                    time: Some(f64::from(step) * 0.5),
                    focused: true,
                    ..Default::default()
                };
                if click_picker && (4..=5).contains(&step) {
                    let picker = ctx.data(|data| {
                        data.get_temp::<egui::Rect>(egui::Id::new(EXPORT_PICKER_RECT_ID))
                    });
                    if let Some(rect) = picker {
                        input.events = vec![
                            egui::Event::PointerMoved(rect.center()),
                            egui::Event::PointerButton {
                                pos: rect.center(),
                                button: egui::PointerButton::Primary,
                                pressed: step == 4,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ];
                    }
                }
                if scroll && step >= 4 {
                    input.events = vec![
                        egui::Event::PointerMoved(pos2(size.x - 90.0, size.y * 0.5)),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Line,
                            delta: vec2(0.0, -40.0),
                            modifiers: egui::Modifiers::NONE,
                        },
                    ];
                }
                if let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
                    viewport.native_pixels_per_point = Some(scale);
                }
                let run = ctx.run(input, |ctx| app.frame_ui(ctx));
                apply_textures(&mut textures, &run.textures_delta);
                output = Some(run);
            }
            let output = output.expect("at least one frame ran");
            let (width, height) = ((size.x * scale) as usize, (size.y * scale) as usize);
            let mut frame = Frame {
                width,
                height,
                pixels: vec![Color32::BLACK; width * height],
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
            frame
        }

        /// Write an uncompressed 24-bit bitmap, so no image encoder is needed.
        fn write_bmp(path: &Path, frame: &Frame) {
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

        #[test]
        fn popup_open_review_pictures() {
            let Some(dir) = std::env::var_os("PDFXI_SHOTS")
                .filter(|value| !value.is_empty())
                .map(std::path::PathBuf::from)
            else {
                return;
            };
            std::fs::create_dir_all(&dir).expect("picture folder");
            for (theme, name) in [
                (ThemePreference::Dark, "dark"),
                (ThemePreference::Light, "light"),
            ] {
                for (scale, suffix) in [(1.0_f32, "100"), (1.5, "150")] {
                    let mut app = app_with_excel();
                    app.set_theme_for_picture(theme);
                    app.tools_open = true;
                    app.dispatch(AppCommand::Export, None);
                    let frame = draw(&mut app, vec2(1280.0, 800.0), scale, true, false);
                    write_bmp(
                        &dir.join(format!("{name}-export-popup-{suffix}.bmp")),
                        &frame,
                    );
                }
            }
        }

        /// A long prior successful export path; BUG-090 pictures show that the
        /// card shortens it to its file and folder.
        const LONG_LAST_PATH: &str = "C:\\Users\\someone\\Documents\\Quarterly \
            reports\\2026\\consolidated-financial-statements.pdf";

        /// Make a failed export produce a long path in its message: a
        /// directory sits where the file should go, so the write fails.
        ///
        /// BUG-126: return the private guard itself. The old `PathBuf` return
        /// pointed at a folder the guard had already deleted, so the caller
        /// received a dead path. Keeping the guard alive keeps the long path
        /// valid until the caller drops it.
        fn fail_export_with_long_path(app: &mut PdfxiApp) -> super::ExportDir {
            let guard = super::export_dir("pictures");
            let root = guard.path().join("Quarterly reports").join("2026");
            std::fs::create_dir_all(&root).expect("picture export folder");
            let target = root.join("consolidated-financial-statements.txt");
            std::fs::create_dir(&target).expect("directory at the destination");
            app.export_ui.format = ExportChoice::Text;
            let _ = app.export_to_path(&target);
            guard
        }

        /// BUG-126: the failed-export path the caller receives must not already
        /// be deleted by the guard that created it.
        #[test]
        fn failed_export_path_stays_alive_while_its_guard_does() {
            let mut app = app_with_excel();
            let guard = fail_export_with_long_path(&mut app);
            let root = guard.path().join("Quarterly reports").join("2026");
            assert!(
                root.is_dir(),
                "the returned long path must still exist for the caller: {}",
                root.display()
            );
            assert!(
                root.join("consolidated-financial-statements.txt").is_dir(),
                "the failed destination must still be in place"
            );
            drop(guard);
            assert!(
                !root.exists(),
                "the long path must not be reported after its guard drops"
            );
        }

        /// BUG-090 before/after pictures: the JPEG quality row and a failed
        /// export with a long path, both themes, 800x600 and 1280x800, at 1.0
        /// and 1.5 scale. Set `PDFXI_EXPORT_SHOTS` to the target folder.
        #[test]
        fn export_polish_review_pictures() {
            let Some(dir) = std::env::var_os("PDFXI_EXPORT_SHOTS")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
            else {
                return;
            };
            std::fs::create_dir_all(&dir).expect("picture folder");
            for (theme, name) in [
                (ThemePreference::Dark, "dark"),
                (ThemePreference::Light, "light"),
            ] {
                for (width, height) in [(800.0_f32, 600.0_f32), (1280.0, 800.0)] {
                    for (scale, scale_name) in [(1.0_f32, "100"), (1.5, "150")] {
                        let mut app = app_with_excel();
                        app.tools_open = true;
                        app.export_ui.open = true;
                        app.export_ui.last_path = Some(PathBuf::from(LONG_LAST_PATH));
                        let _failed_root = fail_export_with_long_path(&mut app);
                        app.export_ui.format = ExportChoice::Jpeg;
                        app.set_theme_for_picture(theme);
                        let frame = draw(&mut app, vec2(width, height), scale, false, true);
                        write_bmp(
                            &dir.join(format!("{name}-{width}x{height}-{scale_name}.bmp")),
                            &frame,
                        );
                    }
                }
            }
        }
    }
}
