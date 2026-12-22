//! Left side panel: page thumbnails, Recent, Home, and future rail content.

use std::path::PathBuf;

use pdfxi_edit::document_annotations::{export_xfdf, import_xfdf};

use crate::design::typography::{TypeRole, mixed_line_in};
use crate::design::{Icon, Palette, radii, space};
use crate::shared_folder::SharedFolderSource;
use crate::ui::{AppCommand, PdfxiApp};
#[cfg(feature = "pdfium")]
use pdfxi_render::{CancellationToken, thumbnail::ThumbnailSpec};

use super::capabilities::{Capability, RailItem};
use super::widgets::{shell_icon_button, shell_row_label, shell_small_button, shell_tooltip};

/// Height of the library-storage strip at the bottom of the side panel.
///
/// Component-internal (not a chrome region), kept beside its only user.
const STORAGE_METER_HEIGHT: f32 = 56.0;

/// What the storage meter measures (BUG-076 review, BUG-115).
///
/// The meter counts only the `.pdf` files under the library folder and its
/// subfolders. The Files panel lists only the top folder, so the two are not
/// the same set. The shared folder is a separate location and is not part of
/// this total. The bar has a fixed 10 GB scale and hides its fill when the
/// library is larger, instead of pinning at 100% above 1 GB.
pub(crate) const STORAGE_HINT: &str = "Total size of the PDFs in your library folder and its subfolders. The Files list shows only the top folder. The bar shows up to 10 GB; above that the track stays empty. Click to open the folder.";

/// Fixed scale of the storage bar, in bytes.
///
/// BUG-115: the old scale was `max(used, 1 GB)`, so every library above 1 GB
/// painted a full bar and the fill stopped meaning anything. A fixed 10 GB
/// scale makes 1-10 GB readable; a larger library hides the fill rather than
/// claiming it is exactly full.
pub(crate) const STORAGE_BAR_SCALE_BYTES: u64 = 10 * 1024 * 1024 * 1024;

/// The fill fraction of the storage bar, or `None` when it is over its scale.
///
/// `None` hides the accent fill; the track and the textual total stay, so the
/// meter never pins a larger library at 100%.
pub(crate) fn storage_fraction(used: u64) -> Option<f32> {
    if used > STORAGE_BAR_SCALE_BYTES {
        None
    } else {
        Some((used as f64 / STORAGE_BAR_SCALE_BYTES as f64).clamp(0.0, 1.0) as f32)
    }
}

/// The storage line split into prose and data runs.
///
/// DESIGN.md 4.2 asks file sizes to use the mono data face, so the label is one
/// mixed-role line: the sentence stays Caption and the byte counts paint in
/// MonoData. Keeping it a single widget leaves the accessible text unchanged.
fn storage_line_runs(used: &str, scale_text: &str, over_scale: bool) -> Vec<(TypeRole, String)> {
    let value = if over_scale {
        format!("{used} (over {scale_text})")
    } else {
        format!("{used} of {scale_text}")
    };
    vec![
        (TypeRole::Caption, "Library storage · ".to_owned()),
        (TypeRole::MonoData, value),
    ]
}

/// Icons the side panel paints, shared with the chrome icon-uniqueness test.
pub(crate) const ICON_REFRESH: Icon = Icon::Refresh;
pub(crate) const ICON_PAGE_MENU: Icon = Icon::More;
pub(crate) const ICON_ADD_PAGE: Icon = Icon::Plus;
pub(crate) const ICON_TOGGLE_GRID: Icon = Icon::Grid;
pub(crate) const ICON_TOGGLE_LIST: Icon = Icon::List;

/// Test-only: id under which the thumbnail scroll geometry is recorded.
#[cfg(test)]
const THUMBNAILS_SCROLL_ID: &str = "pdfxi.pages_panel.thumbnails_scroll";

/// Test-only: id under which the whole Pages panel geometry is recorded.
#[cfg(test)]
const PAGES_LAYOUT_ID: &str = "pdfxi.pages_panel.layout";

// Test-only: the last drawn storage bar and its optional fill.
#[cfg(test)]
thread_local! {
    static STORAGE_BAR_LAYOUT: std::cell::RefCell<Option<(egui::Rect, Option<egui::Rect>)>> =
        const { std::cell::RefCell::new(None) };
}

/// The last drawn storage bar and fill, for the painted-scale tests.
#[cfg(test)]
fn storage_bar_layout() -> Option<(egui::Rect, Option<egui::Rect>)> {
    STORAGE_BAR_LAYOUT.with(|layout| *layout.borrow())
}

/// Context temp-data key for the height the user dragged the bookmark dock to.
///
/// `None` (no value) keeps the dock on its automatic 220-point default, so
/// growing the window restores it. A value is the height in points the user
/// last chose with the resize handle (BUG-094).
const DOCK_USER_HEIGHT_ID: &str = "pdfxi.pages_panel.dock_user_height";

/// Test-only: the drawn geometry of the Pages panel in one frame, in points.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct PagesLayout {
    /// The side panel content box (inside its margins).
    panel: egui::Rect,
    /// The visible part of the thumbnail scroll area.
    thumbnails_viewport: egui::Rect,
    /// The thumbnail content size (all page tiles).
    thumbnails_content: egui::Vec2,
    /// The bookmark dock when it was drawn.
    bookmarks: Option<BookmarkDockLayout>,
}

/// Test-only: the drawn geometry of the bookmark dock in one frame, in points.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct BookmarkDockLayout {
    /// The dock's own rectangle.
    panel: egui::Rect,
    /// The visible part of its scroll area.
    viewport: egui::Rect,
    /// The dock content size.
    content: egui::Vec2,
}

/// One PDF listed from the shared folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SharedEntry {
    /// File name shown in the panel.
    pub(crate) name: String,
    /// Absolute path opened on click.
    pub(crate) path: PathBuf,
    /// File size in bytes.
    pub(crate) size: u64,
}

impl PdfxiApp {
    /// Draw the side panel selected by the rail.
    pub(crate) fn side_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        self.side_panel_body_ui(ui, palette, false);
    }

    /// Draw the side panel as an overlay drawer: same body, no storage strip.
    ///
    /// A drawer is transient and already shares the window with the canvas and
    /// the status bars, so the library-storage meter (a docked-panel footer)
    /// is skipped to keep the panel's rows and bookmark dock usable at the
    /// minimum window height.
    pub(crate) fn side_panel_drawer_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        self.side_panel_body_ui(ui, palette, true);
    }

    /// The side panel body; `drawer` drops the storage footer and relaxes the
    /// page-list minimum.
    fn side_panel_body_ui(&mut self, ui: &mut egui::Ui, palette: Palette, drawer: bool) {
        if !drawer {
            egui::TopBottomPanel::bottom("shell_storage")
                .exact_height(STORAGE_METER_HEIGHT)
                .frame(egui::Frame::new().inner_margin(egui::Margin {
                    left: 0,
                    right: 0,
                    top: space::S8 as i8,
                    bottom: space::S4 as i8,
                }))
                .show_inside(ui, |ui| self.storage_meter_ui(ui, palette));
        }

        match self.active_rail {
            RailItem::Pages => self.pages_panel_ui(ui, palette, drawer),
            RailItem::Recent => self.recent_panel_ui(ui, palette),
            RailItem::Home => self.home_panel_ui(ui, palette),
            RailItem::Files => self.files_panel_ui(ui, palette),
            RailItem::Starred => self.starred_panel_ui(ui, palette),
            RailItem::Shared => self.shared_panel_ui(ui, palette),
            RailItem::Comments => self.comments_panel_ui(ui, palette),
            RailItem::AiAssistant => self.assistant_panel_ui(ui, palette),
        }
    }

    /// Storage total and a bar with a fixed 10 GB scale.
    ///
    /// BUG-076: the old line said only `0.0 MB used in PDFXI`, which explained
    /// neither which storage it measured nor why the bar was nearly empty.
    /// BUG-115: the bar used to scale to `max(used, 1 GB)`, so it was always
    /// full above 1 GB. The caption now names the fixed scale and the recursive
    /// total, the AccessKit names carry the same scale, and a library above the
    /// scale hides the fill instead of claiming 100%.
    fn storage_meter_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        let used = crate::ui::library::format_bytes(self.storage_bytes);
        let scale_text = crate::ui::library::format_bytes(STORAGE_BAR_SCALE_BYTES);
        let over_scale = self.storage_bytes > STORAGE_BAR_SCALE_BYTES;
        // State the denominator in the painted line as well as the hover text;
        // a 6 pt hairline with no scale read as an unexplained bar. The byte
        // counts paint in the mono data face (DESIGN.md 4.2) while the line
        // stays one label, so its accessible text is unchanged.
        let runs = storage_line_runs(&used, &scale_text, over_scale);
        let label = ui.add(
            egui::Label::new(mixed_line_in(ui, &runs, palette.text_muted))
                .wrap_mode(egui::TextWrapMode::Extend)
                .sense(egui::Sense::click()),
        );
        // The value must survive into AccessKit; the old node said only
        // "Library storage" and dropped the number (BUG-076 review). BUG-115:
        // name the bar's fixed scale too, so a screen reader hears the same
        // denominator the painted line shows.
        label.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("Library storage, {used} used, bar up to {scale_text}"),
            )
        });
        let label = shell_tooltip(label, ui, STORAGE_HINT);
        let (rect, bar) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::click());
        let bar_name = if over_scale {
            format!("Storage bar, {used} used, over the {scale_text} scale")
        } else {
            format!("Storage bar, {used} of {scale_text} used")
        };
        bar.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Other, true, bar_name.clone())
        });
        let bar = shell_tooltip(bar, ui, STORAGE_HINT);
        let fraction = storage_fraction(self.storage_bytes);
        ui.painter()
            .rect_filled(rect, radii::corner(radii::R1), palette.surface);
        ui.painter().rect_stroke(
            rect,
            radii::corner(radii::R1),
            egui::Stroke::new(1.0_f32, palette.border),
            egui::StrokeKind::Inside,
        );
        let fill = fraction.map(|fraction| {
            egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * fraction, rect.height()))
        });
        if let Some(fill) = fill {
            ui.painter()
                .rect_filled(fill, radii::corner(radii::R1), palette.accent);
        }
        #[cfg(test)]
        STORAGE_BAR_LAYOUT.with(|layout| {
            *layout.borrow_mut() = Some((rect, fill));
        });
        if label.clicked() || bar.clicked() {
            self.dispatch(AppCommand::OpenStorageFolder, Some(ui.ctx()));
        }
    }

    /// Library folder listing with open and reveal actions.
    fn files_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Files")
                    .font(TypeRole::Title.font_id_in(ui))
                    .color(palette.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if shell_tooltip(
                    shell_icon_button(ui, palette, ICON_REFRESH, 24.0, "Refresh"),
                    ui,
                    "Refresh the library",
                )
                .clicked()
                {
                    self.dispatch(AppCommand::RefreshLibrary, Some(ui.ctx()));
                }
            });
        });
        if !self.library_loaded {
            self.refresh_library();
        }
        if self.library_entries.is_empty() {
            ui.label(egui::RichText::new("No PDFs in this folder yet").color(palette.text_muted));
            if super::widgets::shell_button(
                ui,
                palette,
                "Open a PDF",
                crate::design::ButtonKind::Main,
            )
            .clicked()
            {
                self.dispatch(AppCommand::OpenDialog, Some(ui.ctx()));
            }
            return;
        }
        for entry in self.library_entries.clone() {
            let title = short_title(&entry.title, 18);
            ui.horizontal(|ui| {
                if shell_row_label(ui, &title).clicked() {
                    self.dispatch(
                        AppCommand::OpenPath(entry.path.to_string_lossy().into_owned()),
                        Some(ui.ctx()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if shell_small_button(ui, "Reveal").clicked() {
                        self.dispatch(
                            AppCommand::RevealInExplorer(entry.path.clone()),
                            Some(ui.ctx()),
                        );
                    }
                });
            });
        }
    }

    /// Recent documents, with missing entries marked and removable.
    fn recent_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        ui.label(
            egui::RichText::new("Recent")
                .font(TypeRole::Title.font_id_in(ui))
                .color(palette.text_muted),
        );
        if self.library.recent().is_empty() {
            ui.label(
                egui::RichText::new("Recent files appear after you open documents")
                    .color(palette.text_muted),
            );
            return;
        }
        for entry in self.library.recent().to_vec() {
            ui.horizontal(|ui| {
                let title = if entry.is_missing() {
                    format!("{} (missing)", entry.title)
                } else {
                    entry.title.clone()
                };
                let title = short_title(&title, 20);
                if shell_row_label(ui, &title).clicked() && !entry.is_missing() {
                    self.dispatch(
                        AppCommand::OpenPath(entry.path.to_string_lossy().into_owned()),
                        Some(ui.ctx()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if entry.is_missing() {
                        if shell_small_button(ui, "Remove").clicked() {
                            self.dispatch(
                                AppCommand::RemoveRecent(entry.path.clone()),
                                Some(ui.ctx()),
                            );
                        }
                    } else if shell_small_button(ui, "Star").clicked() {
                        self.dispatch(AppCommand::ToggleStar(entry.path.clone()), Some(ui.ctx()));
                    }
                });
            });
        }
    }

    /// Starred documents.
    fn starred_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        ui.label(
            egui::RichText::new("Starred")
                .font(TypeRole::Title.font_id_in(ui))
                .color(palette.text_muted),
        );
        let starred: Vec<std::path::PathBuf> = self.library.starred().iter().cloned().collect();
        if starred.is_empty() {
            ui.label(
                egui::RichText::new("Star a document to keep it here").color(palette.text_muted),
            );
            return;
        }
        for path in starred {
            let title = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Untitled");
            let title = short_title(title, 18);
            ui.horizontal(|ui| {
                if shell_row_label(ui, &title).clicked() {
                    self.dispatch(
                        AppCommand::OpenPath(path.to_string_lossy().into_owned()),
                        Some(ui.ctx()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if shell_small_button(ui, "Unstar").clicked() {
                        self.dispatch(AppCommand::ToggleStar(path.clone()), Some(ui.ctx()));
                    }
                });
            });
        }
    }

    /// Shared folder contents from the configured folder.
    fn shared_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        ui.label(
            egui::RichText::new("Shared")
                .font(TypeRole::Title.font_id_in(ui))
                .color(palette.text_muted),
        );
        let Some(root) = self.settings.shared_folder.clone() else {
            ui.label(egui::RichText::new("No shared folder chosen").color(palette.text_muted));
            ui.label(
                egui::RichText::new("Choose one in Settings (gear) > Shared folder.")
                    .font(TypeRole::Caption.font_id_in(ui))
                    .color(palette.text_muted),
            );
            return;
        };
        ui.label(
            egui::RichText::new(format!("Folder: {}", root.display()))
                .font(TypeRole::MonoCode.font_id_sized_in(ui, 10.0))
                .color(palette.text_muted),
        );
        let mut open = None;
        match self.shared_entries() {
            Ok(entries) => {
                if entries.is_empty() {
                    ui.label(egui::RichText::new("This folder is empty").color(palette.text_muted));
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            for entry in &entries {
                                let label = format!(
                                    "{}  ({})",
                                    entry.name,
                                    crate::ui::library::format_bytes(entry.size)
                                );
                                if shell_row_label(ui, &label).clicked() {
                                    open = Some(entry.path.clone());
                                }
                            }
                        });
                }
            }
            Err(error) => {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        }

        if let Some(sidecar) = self.shared_review_sidecar() {
            ui.separator();
            ui.label(TypeRole::Body.strong_in(ui, "Shared review"));
            let review_name = sidecar.file_name().map_or_else(
                || sidecar.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            let exists = sidecar.is_file();
            ui.label(
                egui::RichText::new(format!(
                    "Review file: {review_name} ({})",
                    if exists { "present" } else { "not written yet" }
                ))
                .font(TypeRole::MonoCode.font_id_sized_in(ui, 10.0))
                .color(palette.text_muted),
            );
            let mut share = false;
            let mut import = false;
            ui.horizontal_wrapped(|ui| {
                if super::widgets::shell_button(
                    ui,
                    palette,
                    "Share review comments",
                    crate::design::ButtonKind::Normal,
                )
                .clicked()
                {
                    share = true;
                }
                let import_response = ui
                    .add_enabled_ui(exists, |ui| {
                        super::widgets::shell_button(
                            ui,
                            palette,
                            "Import review comments",
                            crate::design::ButtonKind::Normal,
                        )
                    })
                    .inner;
                let import_response = if exists {
                    import_response
                } else {
                    import_response.on_disabled_hover_text(crate::ui::shell::widgets::tooltip_text(
                        ui,
                        "Share this document's review first",
                    ))
                };
                if import_response.clicked() {
                    import = true;
                }
            });
            if share {
                let _ = self.sync_review_to_shared_folder();
            }
            if import {
                let _ = self.import_review_from_shared_folder();
            }
        }

        if let Some(path) = open {
            let _ = self.open_document(&path);
        }
    }

    /// PDFs in the configured shared folder, sorted by name and capped at 200.
    pub(crate) fn shared_entries(&self) -> Result<Vec<SharedEntry>, String> {
        let Some(root) = &self.settings.shared_folder else {
            return Ok(Vec::new());
        };
        let source = SharedFolderSource::new(root.to_string_lossy().into_owned())
            .map_err(|error| error.to_string())?
            .with_recursive(false)
            .with_max_entries(200)
            .with_extension("pdf");
        let read = std::fs::read_dir(root)
            .map_err(|error| format!("Could not read {}: {error}", root.display()))?;
        let mut entries = Vec::new();
        for item in read {
            let item = item.map_err(|error| error.to_string())?;
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            let name = item.file_name().to_string_lossy().into_owned();
            if !name.to_ascii_lowercase().ends_with(".pdf") {
                continue;
            }
            source
                .validate_child(&name)
                .map_err(|error| error.to_string())?;
            let size = item.metadata().map_or(0, |metadata| metadata.len());
            entries.push(SharedEntry { name, path, size });
        }
        entries.sort_by(|left, right| {
            left.name
                .to_ascii_lowercase()
                .cmp(&right.name.to_ascii_lowercase())
                .then_with(|| left.name.cmp(&right.name))
        });
        entries.truncate(source.max_entries());
        Ok(entries)
    }

    /// The sidecar XFDF path for the active document, when it is shared.
    pub(crate) fn shared_review_sidecar(&self) -> Option<PathBuf> {
        self.shared_review_target()
            .ok()
            .map(|(_, _, sidecar)| sidecar)
    }

    /// Export the active document's annotations beside it as `<stem>.xfdf`.
    pub(crate) fn sync_review_to_shared_folder(&mut self) -> Result<PathBuf, String> {
        let (id, document_path, sidecar) = self.shared_review_target()?;
        let xml = self
            .sessions
            .get(&id)
            .ok_or_else(|| "The document has no open session".to_owned())
            .and_then(|session| {
                export_xfdf(session.document()).map_err(|error| error.to_string())
            })?;
        let temporary = sidecar.with_extension("xfdf.tmp");
        std::fs::write(&temporary, xml)
            .map_err(|error| format!("Could not write {}: {error}", temporary.display()))?;
        if let Err(error) = std::fs::rename(&temporary, &sidecar) {
            let _ = std::fs::remove_file(&temporary);
            return Err(format!("Could not write {}: {error}", sidecar.display()));
        }
        let name = document_path.file_name().map_or_else(
            || document_path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.notify_real_event("Review comments shared", &name);
        self.status = format!("Shared review comments to {}", sidecar.display());
        Ok(sidecar)
    }

    /// Import the sidecar XFDF into the active document as one session edit.
    pub(crate) fn import_review_from_shared_folder(&mut self) -> Result<usize, String> {
        let (id, _document_path, sidecar) = self.shared_review_target()?;
        if !sidecar.is_file() {
            return Err(format!("No review file at {}", sidecar.display()));
        }
        if self.read_only_tabs.contains(&id) {
            return Err("The document permissions do not allow changes".to_owned());
        }
        let xml = std::fs::read_to_string(&sidecar)
            .map_err(|error| format!("Could not read {}: {error}", sidecar.display()))?;
        let author = if self.settings.display_name.trim().is_empty() {
            "PDFXI reviewer".to_owned()
        } else {
            self.settings.display_name.trim().to_owned()
        };
        let mut candidate = self
            .sessions
            .get(&id)
            .ok_or_else(|| "The document has no open session".to_owned())?
            .document()
            .clone();
        let imported =
            import_xfdf(&mut candidate, &xml, &author).map_err(|error| error.to_string())?;
        self.sessions
            .get_mut(&id)
            .ok_or_else(|| "The document has no open session".to_owned())?
            .edit(|document| {
                *document = candidate;
                Ok(())
            })
            .map_err(|error| error.to_string())?;
        self.after_session_edit(id);
        self.status = format!("Imported {imported} review comment(s)");
        Ok(imported)
    }

    /// Active tab id, canonical document path and sidecar for shared review.
    fn shared_review_target(&self) -> Result<(crate::TabId, PathBuf, PathBuf), String> {
        let root = self
            .settings
            .shared_folder
            .as_ref()
            .ok_or_else(|| "Choose a shared folder first".to_owned())?;
        let id = self
            .state
            .active_tab_id()
            .ok_or_else(|| "Open a document first".to_owned())?;
        let path = self
            .sessions
            .get(&id)
            .and_then(|session| session.path())
            .ok_or_else(|| "The document has no file path".to_owned())?;
        let document = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        if !document.starts_with(&root) {
            return Err("The active document is not inside the shared folder".to_owned());
        }
        let sidecar = document.with_extension("xfdf");
        Ok((id, document, sidecar))
    }

    /// Pages panel: header, grid/list toggle, optional organise actions.
    ///
    /// `drawer` says the panel is a transient overlay rather than a docked
    /// column: the page list gives up some of its minimum so the bookmark dock
    /// keeps at least one full row and its scrollbar at the minimum window.
    fn pages_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette, drawer: bool) {
        #[cfg(test)]
        let panel_rect = ui.max_rect();
        #[cfg(test)]
        let mut bookmarks_layout: Option<BookmarkDockLayout> = None;
        let page_count = self.state.active_tab().map_or(0, |tab| tab.page_count());
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Pages ({page_count})"))
                    .font(TypeRole::Title.font_id_in(ui))
                    .color(palette.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.capabilities.contains(Capability::Export) {
                    if shell_tooltip(
                        shell_icon_button(ui, palette, ICON_PAGE_MENU, 24.0, "Page options"),
                        ui,
                        "Page options",
                    )
                    .clicked()
                    {
                        self.dispatch(AppCommand::PageMenu, Some(ui.ctx()));
                    }
                    if shell_tooltip(
                        shell_icon_button(ui, palette, ICON_ADD_PAGE, 24.0, "Add page"),
                        ui,
                        "Add page",
                    )
                    .clicked()
                    {
                        self.dispatch(AppCommand::AddPage, Some(ui.ctx()));
                    }
                }
                let glyph = if self.grid_view {
                    ICON_TOGGLE_LIST
                } else {
                    ICON_TOGGLE_GRID
                };
                if shell_tooltip(
                    shell_icon_button(ui, palette, glyph, 24.0, "Toggle page layout"),
                    ui,
                    "Grid or list view",
                )
                .clicked()
                {
                    self.dispatch(AppCommand::ToggleGrid, Some(ui.ctx()));
                }
            });
        });
        ui.add_space(space::S8);
        if page_count == 0 {
            ui.label(egui::RichText::new("Open a document to see pages").color(palette.text_muted));
            return;
        }
        // The bookmark section is its own bottom panel above the storage meter.
        // Drawing it after the thumbnail scroll area clipped it entirely and
        // let "Add bookmark" overlap the storage meter in short windows.
        //
        // The dock never takes the whole remaining height: at the 800x400
        // minimum that left the thumbnail scroll area with zero height, and its
        // tiles painted over the "Bookmarks" header (BUG-091). Always keep a
        // scrolling pages list above the dock; both regions scroll when the
        // panel is short, and the dock keeps its 220-point default when there
        // is room.
        const THUMBNAILS_MIN_HEIGHT: f32 = 96.0;
        // T-0515: the dock must always show its header and scroll its rows.
        // When Find or the error banner removes most of a 400-point window the
        // old `(available - 96).clamp(0, 360)` collapsed the dock to zero and
        // half-covered the "Bookmarks" header. Only those transient overlays
        // may take the whole panel and skip the page list. On an ordinary
        // screen (Tools, Settings, App log, Export) the page list keeps its
        // 96-point minimum so at least one tile stays visible; the bookmark
        // dock takes what is left and scrolls its rows.
        const DOCK_MIN_HEIGHT: f32 = 96.0;
        // The page list needs at least this much to render a tile and scroll.
        const THUMBNAILS_DRAW_MIN: f32 = 48.0;
        const BOTH_MIN_HEIGHT: f32 = DOCK_MIN_HEIGHT + THUMBNAILS_DRAW_MIN;
        // The dock's roomy default. A short or empty bookmark list keeps this
        // height; it never shrinks the dock (BUG-120).
        const DOCK_DEFAULT_HEIGHT: f32 = 220.0;
        let mut skip_thumbnails = false;
        if self.capabilities.contains(Capability::Bookmarks) && self.state.active_tab_id().is_some()
        {
            let available = ui.available_height().max(0.0);
            // A drawer is transient and shares the window with the bottom bar,
            // so its page list may shrink to one scaled tile while the
            // bookmark dock keeps a full row and its scrollbar. With room for
            // both, the page list keeps its normal minimum so a complete
            // thumbnail and label stay visible.
            let thumbnails_min = if drawer {
                (available - 72.0).clamp(64.0, THUMBNAILS_MIN_HEIGHT)
            } else {
                THUMBNAILS_MIN_HEIGHT
            };
            let transient = self.find_open || self.open_error_banner.is_some();
            skip_thumbnails = transient && available < BOTH_MIN_HEIGHT;
            let (min_dock, max_dock) = if skip_thumbnails {
                (available, available)
            } else {
                let max_dock = (available - thumbnails_min).clamp(0.0, 360.0);
                (DOCK_MIN_HEIGHT.min(max_dock), max_dock)
            };
            let dock_id = egui::Id::new("pages_bookmarks");
            // BUG-094: egui remembers a resizable panel's last height, so the
            // clamp from an 800x400 window survived into 800x600 and 1280x800
            // until the user dragged the handle. Forget the remembered height
            // unless the user dragged it; then re-apply the dragged height
            // (clamped to the current room) so a deliberate size survives a
            // resize. Without a drag the dock keeps its 220-point default,
            // clamped to the room and to at least one row; a short or empty
            // bookmark list does not shrink it, so the default is the same at
            // every supported size.
            //
            // Discarding the persisted `PanelState` drops egui's remembered
            // height and rect only. `check_for_id_clash` still runs inside
            // `show_inside` and uses the per-pass `used_ids`, so id-clash
            // detection for `pages_bookmarks` is not disabled; if egui ever
            // moves that check behind the persisted-state path, this removal
            // would bypass it for this panel.
            ui.ctx()
                .data_mut(|data| data.remove::<egui::containers::panel::PanelState>(dock_id));
            let user_height = ui
                .ctx()
                .data(|data| data.get_temp::<f32>(egui::Id::new(DOCK_USER_HEIGHT_ID)));
            let requested = user_height
                .unwrap_or(DOCK_DEFAULT_HEIGHT)
                .clamp(min_dock, max_dock);
            let dock = egui::TopBottomPanel::bottom(dock_id)
                .resizable(true)
                .default_height(requested)
                .height_range(min_dock..=max_dock)
                .frame(egui::Frame::new())
                .show_inside(ui, |ui| {
                    let scroll = egui::ScrollArea::vertical()
                        .id_salt("pages_bookmarks_scroll")
                        .show(ui, |ui| self.bookmarks_section_ui(ui, palette));
                    // Fill the requested height so a short list cannot
                    // auto-shrink the dock below its 220-point default; the
                    // page list above keeps the space it would have with a
                    // full-length list (BUG-094).
                    ui.expand_to_include_rect(ui.max_rect());
                    scroll
                });
            // A drag of the top edge is the user's choice: remember the height
            // they landed on so a later window growth keeps it (BUG-094). At
            // the 800x400 minimum the range is one point, so a drag cannot
            // choose a height and must not be stored; it would pin the dock to
            // the minimum after growth. There is no double-click reset: only a
            // later drag replaces the stored height.
            let dragged = ui
                .ctx()
                .read_response(dock_id.with("__resize"))
                .is_some_and(|response| response.dragged());
            if dragged && min_dock < max_dock {
                let height = dock.response.rect.height();
                if (height - requested).abs() > 0.5 {
                    ui.ctx().data_mut(|data| {
                        data.insert_temp(egui::Id::new(DOCK_USER_HEIGHT_ID), height);
                    });
                }
            }
            #[cfg(test)]
            {
                let scroll = &dock.inner;
                bookmarks_layout = Some(BookmarkDockLayout {
                    panel: dock.response.rect,
                    viewport: scroll.inner_rect,
                    content: scroll.content_size,
                });
            }
            #[cfg(not(test))]
            let _ = dock;
        }
        // A scroll area forced into a few points does not clip its tiles and
        // paints them over the dock header. That is why only the transient
        // overlays above may skip the list; an ordinary screen always keeps it.
        if !skip_thumbnails && ui.available_height() >= THUMBNAILS_DRAW_MIN {
            self.thumbnails_ui(ui);
        }

        #[cfg(test)]
        {
            let (thumbnails_viewport, thumbnails_content) = ui
                .ctx()
                .data(|data| {
                    data.get_temp::<(egui::Rect, egui::Vec2)>(egui::Id::new(THUMBNAILS_SCROLL_ID))
                })
                .unwrap_or((egui::Rect::NOTHING, egui::Vec2::ZERO));
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    egui::Id::new(PAGES_LAYOUT_ID),
                    PagesLayout {
                        panel: panel_rect,
                        thumbnails_viewport,
                        thumbnails_content,
                        bookmarks: bookmarks_layout,
                    },
                );
            });
        }
    }

    /// Home panel: a short recent hint, no second open action.
    fn home_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        ui.label(TypeRole::Title.rich_in(ui, "Home"));
        ui.add_space(space::S8);
        let count = self.library.recent().len();
        let message = match count {
            0 => "Recent files appear after you open documents".to_owned(),
            1 => "1 recent document".to_owned(),
            _ => format!("{count} recent documents"),
        };
        let message = if count == 0 {
            egui::RichText::new(message)
        } else {
            TypeRole::MonoData.rich_in(ui, message)
        };
        ui.label(message.color(palette.text_muted));
    }

    /// Generate the visible thumbnails, then draw them as a list or a grid.
    fn thumbnails_ui(&mut self, ui: &mut egui::Ui) {
        let page_count = self.state.active_tab().map_or(0, |tab| tab.page_count());
        // T-0515: a short Pages panel (Tools, Settings, App log, Export at
        // 800x400) scales the tile down instead of clipping it to a red
        // border. The list stays scrollable.
        let scale = thumbnail_scale(ui.available_height());
        self.ensure_thumbnails(ui, page_count, scale);
        if self.grid_view {
            self.thumbnail_grid_ui(ui, page_count, scale);
        } else {
            self.thumbnail_list_ui(ui, page_count, scale);
        }
    }

    /// Enqueue and generate a bounded number of visible thumbnails.
    fn ensure_thumbnails(&mut self, ui: &mut egui::Ui, page_count: usize, scale: f32) {
        if self.thumbs.page_count() != page_count {
            self.thumbs.reset(page_count);
            #[cfg(feature = "pdfium")]
            self.thumb_textures.clear();
        }
        self.thumbs
            .set_row_height(crate::ui::THUMB_ROW_HEIGHT * scale);
        self.thumbs
            .set_viewport_height(ui.available_height().max(1.0));

        #[cfg(feature = "pdfium")]
        {
            if let Some(renderer) = self.pdfium_renderer.as_ref() {
                let spec = ThumbnailSpec::new(crate::ui::THUMB_MAX_SIDE, crate::ui::THUMB_MAX_SIDE);
                let _ = self.thumbs.enqueue_visible(&spec);
                let token = CancellationToken::new();
                for _ in 0..crate::ui::THUMBS_PER_FRAME {
                    match self
                        .thumbs
                        .generate_pending(renderer, &spec, 1, &token, &mut |_| {})
                    {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(error) => {
                            self.status = format!("Thumbnail error: {error}");
                            break;
                        }
                    }
                }
            }
        }
    }

    /// Draw the vertical thumbnail list.
    fn thumbnail_list_ui(&mut self, ui: &mut egui::Ui, page_count: usize, scale: f32) {
        let palette = Palette::for_mode(self.theme);
        let active = self.thumbs.active_page();
        let follow = self.thumb_follow_active;
        let mut clicked = None;
        let tile_size = egui::vec2(
            crate::ui::THUMB_TILE_WIDTH * scale,
            crate::ui::THUMB_TILE_HEIGHT * scale,
        );
        #[cfg(feature = "pdfium")]
        let spec = ThumbnailSpec::new(crate::ui::THUMB_MAX_SIDE, crate::ui::THUMB_MAX_SIDE);

        let output = egui::ScrollArea::vertical().show(ui, |ui| {
            for page in 0..page_count {
                let is_active = page == active;
                let (_, _response) = ui
                    .vertical_centered(|ui| {
                        let (rect, response) =
                            ui.allocate_exact_size(tile_size, egui::Sense::click());
                        let page_label = format!("Page {}", page + 1);
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                page_label.as_str(),
                            )
                        });
                        // BUG-076: one selection colour shared with the rail
                        // and the title-bar tabs. An unselected tile uses the
                        // neutral border; the inactive widget text stroke was
                        // near-white in dark mode and drew a white frame around
                        // the white page raster.
                        let (fill, stroke, label_color) = thumbnail_style(is_active, palette);
                        paint_thumbnail_tile(ui.painter(), rect, fill, stroke);

                        #[cfg(feature = "pdfium")]
                        if let Some(texture) = self.thumbnail_texture(ui.ctx(), page, &spec) {
                            let full_uv = egui::Rect::from_min_max(
                                egui::pos2(0.0, 0.0),
                                egui::pos2(1.0, 1.0),
                            );
                            // Keep the page's own aspect ratio inside the tile;
                            // stretching a landscape page into a fixed box
                            // distorted it.
                            let image_rect = fit_inside(texture.size_vec2(), rect.shrink(3.0));
                            ui.painter().image(
                                texture.id(),
                                image_rect,
                                full_uv,
                                egui::Color32::WHITE,
                            );
                        }

                        if response.clicked() {
                            clicked = Some(page);
                        }
                        // Keyboard focus reveals the tile once; it never
                        // re-scrolls on later frames (BUG-091 review).
                        if response.gained_focus() {
                            response.scroll_to_me(Some(egui::Align::Center));
                        }
                        if follow && is_active {
                            response.scroll_to_me(Some(egui::Align::Center));
                        }
                        ui.label(
                            TypeRole::MonoData
                                .strong_in(ui, format!("Page {}", page + 1))
                                .color(label_color),
                        );
                        (rect, response)
                    })
                    .inner;
                ui.add_space(space::S8);
            }
        });

        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            let viewport = egui::Rect::from_min_size(
                output.inner_rect.min,
                egui::vec2(
                    output.inner_rect.width(),
                    output.content_size.y.min(output.inner_rect.height()),
                ),
            );
            data.insert_temp(
                egui::Id::new(THUMBNAILS_SCROLL_ID),
                (viewport, output.content_size),
            );
        });
        self.thumbs.set_scroll_offset(output.state.offset.y);
        self.thumb_follow_active = false;
        if let Some(page) = clicked {
            self.dispatch(AppCommand::SelectThumbnailPage(page), Some(ui.ctx()));
        }
    }

    /// Draw a compact thumbnail grid (two columns in the pages panel).
    fn thumbnail_grid_ui(&mut self, ui: &mut egui::Ui, page_count: usize, scale: f32) {
        let palette = Palette::for_mode(self.theme);
        let active = self.thumbs.active_page();
        let follow = self.thumb_follow_active;
        let mut clicked = None;
        let tile = egui::vec2(84.0 * scale, 104.0 * scale);
        #[cfg(feature = "pdfium")]
        let spec = ThumbnailSpec::new(crate::ui::THUMB_MAX_SIDE, crate::ui::THUMB_MAX_SIDE);

        let output = egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for page in 0..page_count {
                    let is_active = page == active;
                    let (rect, response) = ui.allocate_exact_size(tile, egui::Sense::click());
                    let page_label = format!("Page {}", page + 1);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            page_label.as_str(),
                        )
                    });
                    let (fill, stroke, label_color) = thumbnail_style(is_active, palette);
                    paint_thumbnail_tile(ui.painter(), rect, fill, stroke);

                    #[cfg(feature = "pdfium")]
                    if let Some(texture) = self.thumbnail_texture(ui.ctx(), page, &spec) {
                        let available = egui::Rect::from_min_max(
                            egui::pos2(rect.left() + 6.0, rect.top() + 6.0),
                            egui::pos2(rect.right() - 6.0, rect.bottom() - 18.0),
                        );
                        let image_rect = fit_inside(texture.size_vec2(), available);
                        if image_rect.width() > 0.0 && image_rect.height() > 0.0 {
                            let full_uv = egui::Rect::from_min_max(
                                egui::pos2(0.0, 0.0),
                                egui::pos2(1.0, 1.0),
                            );
                            ui.painter().image(
                                texture.id(),
                                image_rect,
                                full_uv,
                                egui::Color32::WHITE,
                            );
                        }
                    }

                    ui.painter().text(
                        egui::pos2(rect.center().x, rect.bottom() - 6.0),
                        egui::Align2::CENTER_BOTTOM,
                        format!("{}", page + 1),
                        TypeRole::MonoData.font_id_sized_in(ui, 9.5),
                        label_color,
                    );
                    if response.clicked() {
                        clicked = Some(page);
                    }
                    // Keyboard focus reveals the tile once; it never re-scrolls
                    // on later frames (BUG-091 review).
                    if response.gained_focus() {
                        response.scroll_to_me(Some(egui::Align::Center));
                    }
                    if follow && is_active {
                        response.scroll_to_me(Some(egui::Align::Center));
                    }
                    ui.add_space(space::S2);
                }
            });
        });

        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            let viewport = egui::Rect::from_min_size(
                output.inner_rect.min,
                egui::vec2(
                    output.inner_rect.width(),
                    output.content_size.y.min(output.inner_rect.height()),
                ),
            );
            data.insert_temp(
                egui::Id::new(THUMBNAILS_SCROLL_ID),
                (viewport, output.content_size),
            );
        });
        self.thumbs.set_scroll_offset(output.state.offset.y);
        self.thumb_follow_active = false;
        if let Some(page) = clicked {
            self.dispatch(AppCommand::SelectThumbnailPage(page), Some(ui.ctx()));
        }
    }

    /// Upload (or refresh) the cached thumbnail for `page` into an egui texture.
    #[cfg(feature = "pdfium")]
    #[allow(dead_code)]
    fn thumbnail_texture(
        &mut self,
        ctx: &egui::Context,
        page: usize,
        spec: &ThumbnailSpec,
    ) -> Option<egui::TextureHandle> {
        let thumbnail = self.thumbs.cached_thumbnail(page, spec)?.clone();
        let width = thumbnail.width() as usize;
        let height = thumbnail.height() as usize;
        let pixels = thumbnail.pixels();
        let expected = width.checked_mul(height)?.checked_mul(4)?;
        if width == 0 || height == 0 || pixels.len() != expected {
            return None;
        }
        let image = || egui::ColorImage::from_rgba_unmultiplied([width, height], pixels);
        match self.thumb_textures.get_mut(&page) {
            Some(handle) => handle.set(image(), egui::TextureOptions::LINEAR),
            None => {
                let handle = ctx.load_texture(
                    format!("pdfxi-thumb-{page}"),
                    image(),
                    egui::TextureOptions::LINEAR,
                );
                self.thumb_textures.insert(page, handle);
            }
        }
        self.thumb_textures.get(&page).cloned()
    }
}

/// Scale factor for one page tile when the Pages panel is short.
///
/// The tile plus its label is about 152 points. A panel that only has 84
/// points left shows a tile scaled to about 0.45 instead of clipping the fixed
/// tile to its red border.
fn thumbnail_scale(available_height: f32) -> f32 {
    let natural = crate::ui::THUMB_TILE_HEIGHT;
    // The label and spacing below the tile do not scale.
    ((available_height - 28.0) / natural).clamp(0.4, 1.0)
}

/// Fill, frame and label colour of one page thumbnail.
///
/// Selected tiles use the shared [`crate::design::SelectionStyle`]; unselected
/// tiles use the neutral panel border. The inactive widget text stroke is
/// near-white in dark mode, which drew a bright frame around the white page
/// raster (BUG-076 review).
fn thumbnail_style(active: bool, palette: Palette) -> (egui::Color32, egui::Stroke, egui::Color32) {
    let selection = palette.selection();
    if active {
        (
            selection.fill,
            egui::Stroke::new(2.0_f32, selection.border),
            selection.text,
        )
    } else {
        (
            palette.surface,
            egui::Stroke::new(1.0_f32, palette.border),
            palette.text,
        )
    }
}

/// Paint one page-thumbnail tile on the shared component radius.
///
/// DESIGN.md 5.3 lists thumbnails under `r-2`; the tile used a one-off 3 pt
/// radius before T-0583, so list and grid now share this exact call.
fn paint_thumbnail_tile(
    painter: &egui::Painter,
    rect: egui::Rect,
    fill: egui::Color32,
    stroke: egui::Stroke,
) {
    painter.rect_filled(rect, radii::corner(radii::R2), fill);
    painter.rect_stroke(
        rect,
        radii::corner(radii::R2),
        stroke,
        egui::StrokeKind::Outside,
    );
}

/// Fit a texture of `size` inside `available`, preserving its aspect ratio.
///
/// The thumbnail renderer already honours the page's aspect; the panel used to
/// stretch the texture to a fixed tile, which squashed landscape pages.
#[cfg(feature = "pdfium")]
fn fit_inside(size: egui::Vec2, available: egui::Rect) -> egui::Rect {
    if size.x <= 0.0 || size.y <= 0.0 || available.width() <= 0.0 || available.height() <= 0.0 {
        return available;
    }
    let scale = (available.width() / size.x).min(available.height() / size.y);
    egui::Rect::from_center_size(available.center(), size * scale)
}

/// Shorten a title for a narrow panel row, adding an ellipsis when clipped.
fn short_title(title: &str, max_chars: usize) -> String {
    let mut chars = title.chars();
    let mut shortened: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        shortened.push('…');
    }
    shortened
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::ThemeMode;
    use pdfxi_document::DocumentSession;
    use pdfxi_edit::{Rect, add_highlight, list_annotations};
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld")
            .join(name)
    }

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        // Build an absolute root without `..`; SharedFolderSource rejects
        // parent traversal and verbatim (`\\?\`) paths.
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let root = workspace
            .parent()
            .and_then(Path::parent)
            .expect("the workspace root")
            .to_path_buf();
        let dir = root
            .join("target/tmp/shared-panel")
            .join(format!("{}-{unique}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create the shared folder");
        dir
    }

    fn copy_fixture(fixture_name: &str, dir: &Path, name: &str) -> PathBuf {
        let target = dir.join(name);
        std::fs::copy(fixture(fixture_name), &target).expect("copy the fixture");
        target
    }

    // -----------------------------------------------------------------------
    // BUG-091 / T-0500: the Pages list and the Bookmarks dock.
    // -----------------------------------------------------------------------

    use crate::settings::ThemePreference;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// D-05 (DESIGN.md 5.3, carried from the D-02 review): page thumbnail
    /// tiles use the `r-2` component radius, not the old one-off 3 pt.
    #[test]
    fn thumbnail_tiles_use_the_r2_component_radius() {
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Background,
                egui::Id::new("thumbnail-radius"),
            ));
            paint_thumbnail_tile(
                &painter,
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(40.0, 40.0)),
                egui::Color32::RED,
                egui::Stroke::new(1.0_f32, egui::Color32::BLUE),
            );
        });
        let mut corner_radii = Vec::new();
        for clipped in output.shapes {
            if let egui::Shape::Rect(shape) = clipped.shape {
                corner_radii.push(shape.corner_radius.nw);
            }
        }
        assert_eq!(corner_radii, vec![radii::R2, radii::R2]);
    }

    /// The documented window sizes, in points.
    const SIZES: [(f32, f32); 3] = [(800.0, 400.0), (800.0, 600.0), (1280.0, 800.0)];

    /// The documented display scales.
    const SCALES: [f32; 3] = [1.0, 1.5, 2.0];

    /// Both themes a review picture uses.
    const THEMES: [(ThemePreference, &str); 2] = [
        (ThemePreference::Light, "light"),
        (ThemePreference::Dark, "dark"),
    ];

    /// A Pages-panel app on a real fixture with a known page count.
    ///
    /// The page count is pinned because the non-PDFium build has no renderer
    /// to fill it in; the tiles and the bookmark dock are shell layout, so this
    /// keeps the regression test running under both feature sets.
    fn pages_app(fixture_name: &str, page_count: usize) -> PdfxiApp {
        let mut app = PdfxiApp::new();
        let outcome = app.open_document(&fixture(fixture_name));
        assert!(
            matches!(outcome, crate::OpenOutcome::Opened { .. }),
            "the fixture must open: {outcome:?}"
        );
        if let Some(tab) = app.state.active_tab_mut() {
            tab.set_page_count(page_count);
        }
        app.active_rail = RailItem::Pages;
        app
    }

    /// The Pages panel with one bookmark selected, so Rename/Delete/Move are
    /// enabled and focusable.
    fn selected_bookmarks_app() -> PdfxiApp {
        let mut app = pages_app("powerpoint-slides.pdf", 3);
        app.bookmarks.selected = Some(vec![0]);
        app
    }

    fn pages_harness(
        size: egui::Vec2,
        scale: f32,
        theme: ThemePreference,
        app: PdfxiApp,
    ) -> Harness<'static, PdfxiApp> {
        let mut app = app;
        app.set_theme_for_picture(theme);
        Harness::builder()
            .with_size(size)
            .with_pixels_per_point(scale)
            .build_state(|ctx, app| app.frame_ui(ctx), app)
    }

    /// The drawn Pages panel geometry recorded by the last frame.
    fn pages_layout(harness: &Harness<'_, PdfxiApp>) -> PagesLayout {
        harness
            .ctx
            .data(|data| data.get_temp::<PagesLayout>(egui::Id::new(PAGES_LAYOUT_ID)))
            .expect("the Pages panel records its layout")
    }

    /// AccessKit bounds are physical pixels; panel geometry is in points.
    fn scaled(rect: egui::Rect, scale: f32) -> egui::Rect {
        egui::Rect::from_min_max(rect.min * scale, rect.max * scale)
    }

    fn wheel(harness: &mut Harness<'_, PdfxiApp>, at: egui::Pos2, lines: f32) {
        harness.event(egui::Event::PointerMoved(at));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -lines),
            modifiers: egui::Modifiers::NONE,
        });
    }

    fn button_rect(harness: &Harness<'_, PdfxiApp>, label: &str) -> egui::Rect {
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, label)
            .rect()
    }

    fn context(width: f32, height: f32, scale: f32, theme: &str) -> String {
        format!("{width}x{height} at {scale}x ({theme})")
    }

    /// BUG-076 review: an unselected dark thumbnail used the near-white
    /// inactive text stroke as its frame. It must use the neutral border; the
    /// selected tile keeps the shared selection outline.
    #[test]
    fn thumbnail_frames_are_neutral_unselected_and_accent_selected() {
        for theme in [ThemePreference::Light, ThemePreference::Dark] {
            let palette = Palette::for_mode(match theme {
                ThemePreference::Light => crate::design::ThemeMode::Light,
                ThemePreference::Dark => crate::design::ThemeMode::Dark,
                ThemePreference::System => crate::design::ThemeMode::Light,
            });
            let (_, unselected, _) = thumbnail_style(false, palette);
            assert_eq!(unselected.color, palette.border);
            assert_eq!(unselected.width, 1.0);
            let selection = palette.selection();
            let (_, selected, _) = thumbnail_style(true, palette);
            assert_eq!(selected.color, selection.border);
            assert_eq!(selected.width, 2.0);
            assert_ne!(unselected.color, crate::design::Palette::dark().text);
        }
    }

    /// BUG-076/BUG-115: the storage meter must say what it measures, state the
    /// fixed 10 GB scale in the painted line and the AccessKit names, and say
    /// that the recursive meter is not the shallow Files list.
    #[test]
    fn storage_meter_names_what_it_measures() {
        let app = pages_app("microsoft-excel-2019-sample.pdf", 2);
        let used = crate::ui::library::format_bytes(app.storage_bytes);
        let scale = crate::ui::library::format_bytes(STORAGE_BAR_SCALE_BYTES);
        // Docked presentation: the storage strip belongs to the full panel,
        // not to a transient drawer (which skips it for its rows' room).
        let mut harness =
            pages_harness(egui::vec2(1280.0, 800.0), 1.0, ThemePreference::Light, app);
        harness.run_steps(2);
        harness.get_by_label(&format!("Library storage, {used} used, bar up to {scale}"));
        harness.get_by_label(&format!("Storage bar, {used} of {scale} used"));
        assert!(
            STORAGE_HINT.contains("library folder"),
            "the hover text must name the library folder: {STORAGE_HINT}"
        );
        assert!(
            STORAGE_HINT.contains("10 GB"),
            "the hover text must state the bar's scale: {STORAGE_HINT}"
        );
        assert!(
            STORAGE_HINT.contains("subfolders") && STORAGE_HINT.contains("Files list"),
            "the hover text must distinguish the recursive meter from the shallow Files list: \
             {STORAGE_HINT}"
        );
    }

    /// D-01 follow-up: the storage byte counts paint in the mono data face
    /// while the sentence stays Caption; both runs form one label whose text is
    /// unchanged.
    #[test]
    fn storage_line_paints_byte_counts_in_mono_data() {
        for over_scale in [false, true] {
            let runs = storage_line_runs("2.5 MB", "10.0 GB", over_scale);
            assert_eq!(
                runs[0],
                (TypeRole::Caption, "Library storage · ".to_owned())
            );
            assert_eq!(runs[1].0, TypeRole::MonoData, "the byte count is data");
            assert!(runs[1].1.contains("2.5 MB"), "{:?}", runs[1].1);
            assert!(runs[1].1.contains("10.0 GB"), "{:?}", runs[1].1);
            let joined: String = runs.iter().map(|(_, text)| text.as_str()).collect();
            assert_eq!(
                joined,
                if over_scale {
                    "Library storage · 2.5 MB (over 10.0 GB)"
                } else {
                    "Library storage · 2.5 MB of 10.0 GB"
                }
            );
        }
    }

    /// D-01 follow-up: the painted storage label really carries the mixed
    /// Caption + MonoData runs. A revert to one Caption run turns this red.
    #[test]
    fn storage_label_paints_mixed_caption_and_mono_runs() {
        let mut app = pages_app("microsoft-excel-2019-sample.pdf", 2);
        app.storage_bytes = 2_500_000;
        let mut harness =
            pages_harness(egui::vec2(1280.0, 800.0), 1.0, ThemePreference::Light, app);
        harness.run_steps(2);
        let painted = crate::ui::shell::shots::painted_text(harness.output());
        let (text, formats) = painted
            .iter()
            .find(|(text, _)| text.starts_with("Library storage"))
            .unwrap_or_else(|| {
                panic!(
                    "the storage line was not painted; painted texts were {:?}",
                    painted.iter().map(|(text, _)| text).collect::<Vec<_>>()
                )
            });
        let used = crate::ui::library::format_bytes(2_500_000);
        let scale = crate::ui::library::format_bytes(STORAGE_BAR_SCALE_BYTES);
        assert_eq!(text, &format!("Library storage · {used} of {scale}"));
        assert_eq!(formats.len(), 2, "prose and data are separate runs");
        assert_eq!(formats[0].font_id.family, egui::FontFamily::Proportional);
        assert_eq!(formats[0].font_id.size, TypeRole::Caption.size());
        assert_eq!(formats[1].font_id.family, egui::FontFamily::Monospace);
        assert_eq!(formats[1].font_id.size, TypeRole::MonoData.size());
    }

    /// D-01 follow-up: the Home recent count paints in the mono data face for
    /// counted states. A revert to the default body face turns this red.
    #[test]
    fn home_recent_count_paints_in_the_mono_data_face() {
        let mut app = PdfxiApp::new();
        app.library = crate::ui::library::Library::new(None);
        for (name, title) in [
            ("microsoft-excel-2019-sample.pdf", "Quarterly budget"),
            ("powerpoint-slides.pdf", "Board deck"),
        ] {
            app.library.record_open(&fixture(name), title, 1);
        }
        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 360.0))
            .build_state(
                |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        app.home_panel_ui(ui, Palette::for_mode(ThemeMode::Light));
                    });
                },
                app,
            );
        harness.run_steps(2);
        let painted = crate::ui::shell::shots::painted_text(harness.output());
        let (text, formats) = painted
            .iter()
            .find(|(text, _)| {
                text.ends_with("recent documents") || text.ends_with("recent document")
            })
            .unwrap_or_else(|| {
                panic!(
                    "the recent count was not painted; painted texts were {:?}",
                    painted.iter().map(|(text, _)| text).collect::<Vec<_>>()
                )
            });
        assert_eq!(text, "2 recent documents");
        assert_eq!(formats[0].font_id.family, egui::FontFamily::Monospace);
        assert_eq!(formats[0].font_id.size, TypeRole::MonoData.size());
    }

    /// D-01 follow-up: the thumbnail-list "Page N" label paints the Medium
    /// mono face. A revert to a colour-only strong body label turns this red.
    #[test]
    fn thumbnail_page_label_paints_in_mono_medium() {
        let app = pages_app("microsoft-excel-2019-sample.pdf", 2);
        let mut harness =
            pages_harness(egui::vec2(1280.0, 800.0), 1.0, ThemePreference::Light, app);
        harness.run_steps(2);
        let painted = crate::ui::shell::shots::painted_text(harness.output());
        let (text, formats) = painted
            .iter()
            .find(|(text, _)| text == "Page 1")
            .unwrap_or_else(|| {
                panic!(
                    "the page label was not painted; painted texts were {:?}",
                    painted.iter().map(|(text, _)| text).collect::<Vec<_>>()
                )
            });
        assert_eq!(text, "Page 1");
        assert_eq!(formats.len(), 1);
        assert_eq!(
            formats[0].font_id.family,
            egui::FontFamily::Name(crate::design::typography::MONO_MEDIUM_FAMILY.into()),
            "the page label is mono data"
        );
        assert_eq!(formats[0].font_id.size, TypeRole::MonoData.size());
    }

    /// Render the storage meter alone and return the frame, the bar rect and the
    /// fill rect (if the fill is painted).
    fn render_storage_meter(
        theme: ThemeMode,
        used: u64,
    ) -> (
        crate::ui::shell::widgets::tests::Frame,
        egui::Rect,
        Option<egui::Rect>,
    ) {
        use crate::ui::shell::widgets::tests::draw_scene;
        let palette = Palette::for_mode(theme);
        let mut app = PdfxiApp::new();
        app.storage_bytes = used;
        let size = egui::vec2(240.0, 96.0);
        let (frame, _) = draw_scene(theme, size, None, false, 2, &mut |ui, _| {
            app.storage_meter_ui(ui, palette);
        });
        let (bar, fill) = storage_bar_layout().expect("the storage meter recorded its bar");
        (frame, bar, fill)
    }

    /// BUG-115: the bar had a `max(used, 1 GB)` scale, so every library above
    /// 1 GB painted a full bar. At 2 GB the fill must stop near one fifth.
    #[test]
    fn storage_bar_is_not_full_above_one_gigabyte() {
        use crate::ui::shell::widgets::tests::pixel;
        let gb = 1024_u64 * 1024 * 1024;
        assert_eq!(storage_fraction(gb), Some(0.1));
        let two = storage_fraction(2 * gb).expect("2 GB is inside the 10 GB scale");
        assert!(two > 0.0 && two < 0.5, "2 GB paints {two} of the bar");

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let (frame, bar, fill) = render_storage_meter(theme, 2 * gb);
            let fill = fill.expect("2 GB is inside the scale, so a fill is painted");
            assert!(
                fill.width() < bar.width() * 0.5,
                "{theme:?}: the 2 GB fill is {:?} of the bar {bar:?}",
                fill
            );
            assert_eq!(
                pixel(&frame, bar.left() + bar.width() * 0.1, bar.center().y),
                palette.accent,
                "{theme:?}: the left tenth must be filled"
            );
            assert_eq!(
                pixel(&frame, bar.left() + bar.width() * 0.5, bar.center().y),
                palette.surface,
                "{theme:?}: the middle of a 2 GB bar must still be the track"
            );
        }
    }

    /// BUG-115: above the fixed 10 GB scale the fill is hidden instead of
    /// pretending the library is exactly full; the AccessKit name says so.
    #[test]
    fn storage_bar_hides_the_fill_above_its_scale() {
        use crate::ui::shell::widgets::tests::pixel;
        let gb = 1024_u64 * 1024 * 1024;
        assert_eq!(storage_fraction(12 * gb), None);

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let (frame, bar, fill) = render_storage_meter(theme, 12 * gb);
            assert_eq!(fill, None, "{theme:?}: the over-scale fill must be hidden");
            for fraction in [0.1_f32, 0.5, 0.9] {
                assert_eq!(
                    pixel(&frame, bar.left() + bar.width() * fraction, bar.center().y),
                    palette.surface,
                    "{theme:?}: the track at {fraction} must stay empty"
                );
            }
        }

        let mut app = PdfxiApp::new();
        app.storage_bytes = 12 * gb;
        app.active_rail = RailItem::Files;
        app.library_loaded = true;
        // Docked presentation: the storage strip is a docked-panel footer.
        let mut harness =
            pages_harness(egui::vec2(1280.0, 800.0), 1.0, ThemePreference::Light, app);
        harness.run_steps(2);
        let used = crate::ui::library::format_bytes(12 * gb);
        let scale = crate::ui::library::format_bytes(STORAGE_BAR_SCALE_BYTES);
        harness.get_by_label(&format!("Library storage, {used} used, bar up to {scale}"));
        harness.get_by_label(&format!("Storage bar, {used} used, over the {scale} scale"));
    }

    /// BUG-076 review: measure the painted inset, not only the constant. The
    /// text must sit at least 6 points from each side of every bookmark button.
    #[test]
    fn bookmark_buttons_keep_a_six_point_text_inset() {
        let app = selected_bookmarks_app();
        let mut harness = pages_harness(egui::vec2(800.0, 600.0), 1.0, ThemePreference::Light, app);
        harness.run_steps(3);
        let font = harness
            .ctx
            .style()
            .text_styles
            .get(&TypeRole::Caption.text_style())
            .cloned()
            .unwrap_or_else(|| TypeRole::Caption.fallback_font_id());
        for (label, painted) in [
            ("Add bookmark", "Add"),
            ("Rename", "Rename"),
            ("Delete", "Delete"),
            ("Move up", "Move up"),
            ("Move down", "Move down"),
        ] {
            let rect = button_rect(&harness, label);
            let text_width = harness.ctx.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(painted.to_owned(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            });
            let inset = (rect.width() - text_width) / 2.0;
            assert!(
                inset >= 6.0,
                "{label} paints {painted:?} with only {inset} points of inset: {rect:?}"
            );
        }
    }

    /// T-0515: icon buttons in the side panels must still be 24-point targets.
    #[test]
    fn panel_icon_actions_meet_the_24_point_target() {
        let mut pages = pages_harness(
            egui::vec2(1280.0, 800.0),
            1.0,
            ThemePreference::Light,
            pages_app("powerpoint-slides.pdf", 3),
        );
        pages.run_steps(3);
        for label in ["Page options", "Add page", "Toggle page layout"] {
            let rect = button_rect(&pages, label);
            assert!(
                rect.height() >= 23.5,
                "{label} is only {} points tall",
                rect.height()
            );
        }

        let mut files = PdfxiApp::new();
        files.active_rail = RailItem::Files;
        files.library_loaded = true;
        let mut files = pages_harness(
            egui::vec2(1280.0, 800.0),
            1.0,
            ThemePreference::Light,
            files,
        );
        files.run_steps(3);
        let rect = button_rect(&files, "Refresh");
        assert!(
            rect.height() >= 23.5,
            "Files Refresh is only {} points tall",
            rect.height()
        );
    }

    /// BUG-115 review: the real Files-panel Refresh action reaches the shared
    /// focus ring, not only the widget test's copy of it.
    #[test]
    fn the_real_panel_icon_actions_paint_the_shared_ring() {
        use crate::ui::shell::widgets::tests::{focus_rings, reset_focus_rings};
        let mut app = PdfxiApp::new();
        app.active_rail = RailItem::Files;
        app.library_loaded = true;
        let mut harness =
            pages_harness(egui::vec2(1280.0, 800.0), 1.0, ThemePreference::Light, app);
        harness.run_steps(3);
        reset_focus_rings();
        harness.get_by_label("Refresh").focus();
        harness.run_steps(3);
        let scale = harness.ctx.pixels_per_point();
        let node = button_rect(&harness, "Refresh");
        let center = egui::pos2(node.center().x / scale, node.center().y / scale);
        let rings = focus_rings();
        assert!(
            rings.iter().any(|ring| ring.contains(center)),
            "the real Refresh button painted no shared ring; rings {rings:?}, center {center:?}"
        );
    }

    /// BUG-076: the five bookmark actions share one width and one height.
    #[test]
    fn bookmark_actions_share_one_width_and_height() {
        let app = selected_bookmarks_app();
        let mut harness = pages_harness(egui::vec2(800.0, 600.0), 1.0, ThemePreference::Light, app);
        harness.run_steps(3);
        let labels = ["Add bookmark", "Rename", "Delete", "Move up", "Move down"];
        let rects: Vec<(&str, egui::Rect)> = labels
            .into_iter()
            .map(|label| (label, button_rect(&harness, label)))
            .collect();
        for (label, rect) in &rects {
            assert!(
                (rect.width() - rects[0].1.width()).abs() < 0.5
                    && (rect.height() - rects[0].1.height()).abs() < 0.5,
                "{label} is not the same size as Add bookmark: {rect:?} vs {:?}",
                rects[0].1
            );
        }
    }

    /// BUG-091: at every documented size and scale the page thumbnail viewport
    /// must end above the Bookmarks dock. Before the fix the dock was clamped to
    /// the whole remaining height, the thumbnail scroll area was laid out with
    /// zero height, and its tiles painted over the "Bookmarks" header and its
    /// "0 bookmarks" line.
    #[test]
    fn pages_and_bookmarks_do_not_overlap_at_documented_sizes_and_scales() {
        for scale in SCALES {
            for (width, height) in SIZES {
                for (theme, theme_name) in THEMES {
                    let app = pages_app("microsoft-excel-2019-sample.pdf", 2);
                    let mut harness = pages_harness(egui::vec2(width, height), scale, theme, app);
                    harness.run_steps(3);
                    let label = context(width, height, scale, theme_name);
                    let layout = pages_layout(&harness);
                    let px = harness.ctx.pixels_per_point();
                    let viewport = scaled(layout.thumbnails_viewport, px);
                    let dock = layout.bookmarks.expect("the bookmark dock is drawn");
                    let dock_panel = scaled(dock.panel, px);
                    let panel = scaled(layout.panel, px);
                    let header = button_rect(&harness, "Bookmarks");

                    assert!(
                        panel.contains_rect(viewport),
                        "{label}: the thumbnail viewport {viewport:?} must stay inside the \
                         panel {panel:?}"
                    );
                    assert!(
                        panel.contains_rect(dock_panel),
                        "{label}: the bookmark dock {dock_panel:?} must stay inside the panel \
                         {panel:?}"
                    );
                    assert!(
                        viewport.height() > 0.0,
                        "{label}: the thumbnail viewport must have height, got {viewport:?}"
                    );
                    assert!(
                        dock_panel.height() > 0.0,
                        "{label}: the bookmark dock must have height, got {dock_panel:?}"
                    );
                    assert!(
                        viewport.bottom() <= dock_panel.top() + 0.5,
                        "{label}: the thumbnail viewport {viewport:?} must end at or above the \
                         bookmark dock {dock_panel:?}"
                    );
                    assert!(
                        header.top() >= viewport.bottom() - 0.5,
                        "{label}: the Bookmarks header {header:?} must sit below the thumbnail \
                         viewport {viewport:?}"
                    );
                    assert!(
                        dock_panel.contains_rect(header),
                        "{label}: the Bookmarks header {header:?} must be inside the dock \
                         {dock_panel:?}"
                    );

                    // The first tile is visible at the top of the list; later
                    // tiles are reached by scrolling (covered by the
                    // reachability test). Whatever part of a tile is visible
                    // must never paint over the dock header.
                    let first = button_rect(&harness, "Page 1");
                    let first_visible = first.intersect(viewport);
                    assert!(
                        first_visible.height() > 0.0 && first_visible.width() > 0.0,
                        "{label}: page 1 tile {first:?} must be at least partly visible in the \
                         thumbnail viewport {viewport:?}"
                    );
                    for page in 1..=2 {
                        let tile = button_rect(&harness, &format!("Page {page}"));
                        let visible = tile.intersect(viewport);
                        assert!(
                            !visible.intersects(header),
                            "{label}: the visible part of page {page} ({visible:?}) must not \
                             intersect the Bookmarks header {header:?}"
                        );
                    }
                }
            }
        }
    }

    /// T-0515: with Find or the error banner open at the 800x400 minimum (and
    /// 800x600), the Bookmarks dock keeps a visible header and every bookmark
    /// action can be reached by scrolling. The old clamp collapsed the dock to
    /// zero and half-covered the header.
    #[test]
    fn pages_dock_stays_visible_with_find_or_banner_at_the_minimum_window() {
        use crate::ui::AppCommand;
        for (width, height) in [(800.0_f32, 400.0_f32), (800.0, 600.0)] {
            for (theme, theme_name) in THEMES {
                for overlay in ["find", "banner"] {
                    let mut app = selected_bookmarks_app();
                    let row_title = app
                        .bookmarks
                        .outline
                        .as_ref()
                        .and_then(|outline| outline.roots.last())
                        .map(|root| root.title.clone())
                        .expect("the fixture has a bookmark row");
                    if overlay == "find" {
                        app.dispatch(AppCommand::OpenFind, None);
                    } else {
                        app.show_open_error("PDFXI could not open \"report.pdf\".");
                    }
                    let label = format!("{width}x{height} ({theme_name}), {overlay}");
                    let mut harness = pages_harness(egui::vec2(width, height), 1.0, theme, app);
                    harness.run_steps(4);
                    let layout = pages_layout(&harness);
                    let pixels_per_point = harness.ctx.pixels_per_point();
                    let dock = layout.bookmarks.expect("the bookmark dock is drawn");
                    let dock_panel = scaled(dock.panel, pixels_per_point);
                    let panel = scaled(layout.panel, pixels_per_point);
                    assert!(
                        dock_panel.height() > 0.0,
                        "{label}: the dock has no height ({dock_panel:?})"
                    );
                    assert!(
                        panel.contains_rect(dock_panel),
                        "{label}: the dock {dock_panel:?} escapes the panel {panel:?}"
                    );
                    let header = button_rect(&harness, "Bookmarks");
                    assert!(
                        dock_panel.contains_rect(header),
                        "{label}: the Bookmarks header {header:?} is clipped by the dock \
                         {dock_panel:?}"
                    );

                    let dock_viewport = scaled(dock.viewport, pixels_per_point).expand(0.5);
                    let dock_input = dock.viewport;
                    for control in ["Add bookmark", "Rename", "Delete", "Move up", "Move down"] {
                        let mut steps = 0;
                        while !dock_viewport.contains_rect(button_rect(&harness, control))
                            && steps < 400
                        {
                            wheel(&mut harness, dock_input.center(), 1.0);
                            harness.run_steps(3);
                            steps += 1;
                        }
                        let rect = button_rect(&harness, control);
                        assert!(
                            dock_viewport.contains_rect(rect),
                            "{label}: {control} {rect:?} never became reachable inside \
                             {dock_viewport:?} after {steps} wheel steps"
                        );
                    }

                    // The rows themselves, not only the action buttons, must be
                    // reachable: wheel to the last bookmark title and require a
                    // visible slice of the row inside the dock.
                    let mut steps = 0;
                    while !dock_viewport.contains_rect(harness.get_by_label(&row_title).rect())
                        && steps < 400
                    {
                        wheel(&mut harness, dock_input.center(), 1.0);
                        harness.run_steps(3);
                        steps += 1;
                    }
                    let row = harness.get_by_label(&row_title).rect();
                    let visible = row.intersect(dock_viewport);
                    assert!(
                        visible.height() >= 8.0 && visible.width() >= 8.0,
                        "{label}: bookmark row {row_title:?} {row:?} never became visible in \
                         {dock_viewport:?} after {steps} wheel steps (visible {visible:?})"
                    );
                }
            }
        }
    }

    /// T-0515 round 2: an ordinary screen (Tools, Settings, App log, Export) at
    /// 800x400 must keep a visible page tile. Only the transient Find/error
    /// banner overlays may skip the page list.
    #[test]
    fn page_tile_stays_on_ordinary_screens_at_800x400() {
        use crate::ui::AppCommand;
        for (theme, theme_name) in THEMES {
            for screen in ["tools", "settings", "app-log", "export"] {
                let app = pages_app("microsoft-excel-2019-sample.pdf", 2);
                let mut harness = pages_harness(egui::vec2(800.0, 400.0), 1.0, theme, app);
                harness.run_steps(2);
                match screen {
                    "tools" => harness.state_mut().tools_open = true,
                    "app-log" => {
                        harness.state_mut().dispatch(AppCommand::OpenAppLog, None);
                    }
                    "export" => {
                        harness.state_mut().dispatch(AppCommand::Export, None);
                    }
                    "settings" => {
                        harness.get_by_label("Settings").click();
                    }
                    _ => {}
                }
                harness.run_steps(4);

                let label = format!("800x400 ({theme_name}), {screen}");
                let layout = pages_layout(&harness);
                let pixels_per_point = harness.ctx.pixels_per_point();
                let viewport = scaled(layout.thumbnails_viewport, pixels_per_point);
                assert!(
                    viewport.height() >= 48.0,
                    "{label}: the page viewport collapsed to {viewport:?}"
                );
                let page = button_rect(&harness, "Page 1");
                assert!(
                    viewport.expand(0.5).contains_rect(page),
                    "{label}: page 1 {page:?} is clipped by the page viewport {viewport:?}"
                );
                assert!(
                    viewport.bottom() >= page.bottom() + 12.0,
                    "{label}: page 1 {page:?} leaves no room for its label in {viewport:?}"
                );

                let dock = layout.bookmarks.expect("the bookmark dock is drawn");
                let dock_panel = scaled(dock.panel, pixels_per_point);
                let header = button_rect(&harness, "Bookmarks");
                assert!(
                    dock_panel.contains_rect(header),
                    "{label}: the Bookmarks header {header:?} is clipped by the dock \
                     {dock_panel:?}"
                );
            }
        }
    }

    /// BUG-091: every page tile and every bookmark button can be reached at the
    /// documented sizes and scales, even when the two regions must share a short
    /// panel. The last bookmark button is "Move down".
    #[test]
    fn every_page_and_bookmark_control_is_reachable() {
        for scale in SCALES {
            for (width, height) in SIZES {
                for (theme, theme_name) in THEMES {
                    let app = pages_app("microsoft-excel-2019-sample.pdf", 2);
                    let mut harness = pages_harness(egui::vec2(width, height), scale, theme, app);
                    harness.run_steps(3);
                    let label = context(width, height, scale, theme_name);
                    let layout = pages_layout(&harness);
                    let px = harness.ctx.pixels_per_point();
                    let viewport = scaled(layout.thumbnails_viewport, px);
                    let dock = layout.bookmarks.expect("the bookmark dock is drawn");
                    let dock_viewport = scaled(dock.viewport, px).expand(0.5);
                    // Pointer positions are logical points; AccessKit bounds are
                    // physical pixels at the harness scale.
                    let thumbnails_input = layout.thumbnails_viewport;
                    let dock_input = dock.viewport;

                    // The last page must be clickable after wheeling the list.
                    let mut steps = 0;
                    let mut visible = egui::Rect::NOTHING;
                    while steps < 400 {
                        let tile = button_rect(&harness, "Page 2");
                        visible = tile.intersect(viewport);
                        if visible.height() >= 24.0 && visible.width() >= 24.0 {
                            break;
                        }
                        wheel(&mut harness, thumbnails_input.center(), 1.0);
                        harness.run_steps(3);
                        steps += 1;
                    }
                    assert!(
                        visible.height() >= 24.0 && visible.width() >= 24.0,
                        "{label}: page 2 never became clickable in {viewport:?}: last visible \
                         {visible:?} after {steps} wheel steps"
                    );

                    // Every bookmark button in reading order must be reachable.
                    for control in ["Add bookmark", "Rename", "Delete", "Move up", "Move down"] {
                        let mut steps = 0;
                        while !dock_viewport.contains_rect(button_rect(&harness, control))
                            && steps < 400
                        {
                            wheel(&mut harness, dock_input.center(), 1.0);
                            harness.run_steps(3);
                            steps += 1;
                        }
                        let rect = button_rect(&harness, control);
                        assert!(
                            dock_viewport.contains_rect(rect),
                            "{label}: {control} {rect:?} must be reachable inside the dock \
                             {dock_viewport:?}, still off-screen after {steps} wheel steps"
                        );
                    }
                }
            }
        }
    }

    /// BUG-091: a keyboard-focused bookmark button is revealed once, then never
    /// fights the user's wheel (the earlier `has_focus()` + `scroll_to_me` on
    /// every frame was rejected for exactly that).
    #[test]
    fn a_focused_bookmark_control_is_revealed_once() {
        let (width, height) = (800.0, 400.0);
        let mut harness = pages_harness(
            egui::vec2(width, height),
            1.5,
            ThemePreference::Light,
            selected_bookmarks_app(),
        );
        harness.run_steps(3);
        let layout = pages_layout(&harness);
        let px = harness.ctx.pixels_per_point();
        let dock = layout.bookmarks.expect("the bookmark dock is drawn");
        let dock_viewport = scaled(dock.viewport, px).expand(0.5);
        let dock_input = dock.viewport;
        let label = "800x400 at 1.5x (light)";

        let before = button_rect(&harness, "Move down");
        assert!(
            !dock_viewport.contains_rect(before),
            "{label}: Move down {before:?} must start below the dock viewport {dock_viewport:?}"
        );

        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Move down")
            .focus();
        harness.run_steps(3);
        let revealed = button_rect(&harness, "Move down");
        assert!(
            dock_viewport.contains_rect(revealed),
            "{label}: focusing Move down must reveal it once: {revealed:?} not inside \
             {dock_viewport:?}"
        );

        // The user wheels it away while it still has focus.
        let mut steps = 0;
        while dock_viewport.contains_rect(button_rect(&harness, "Move down")) && steps < 200 {
            wheel(&mut harness, dock_input.center(), -1.0);
            harness.run_steps(3);
            steps += 1;
        }
        let away = button_rect(&harness, "Move down");
        assert!(
            !dock_viewport.contains_rect(away),
            "{label}: the user must be able to wheel a focused control out of view: {away:?} \
             still inside {dock_viewport:?}"
        );

        // No input: the one-shot reveal must not fire again.
        harness.run_steps(6);
        let after = button_rect(&harness, "Move down");
        assert!(
            !dock_viewport.contains_rect(after),
            "{label}: a focused control must not fight the wheel: {after:?} came back inside \
             {dock_viewport:?}"
        );
    }

    /// BUG-091/BUG-094: with plenty of room the dock keeps its 220-point
    /// default even for an empty bookmark list, and neither the pages nor the
    /// bookmarks need a scrollbar.
    #[test]
    fn a_roomy_window_keeps_the_dock_and_needs_no_scrollbar() {
        for scale in SCALES {
            for (theme, theme_name) in THEMES {
                let app = pages_app("microsoft-excel-2019-sample.pdf", 2);
                let mut harness = pages_harness(egui::vec2(1280.0, 800.0), scale, theme, app);
                harness.run_steps(3);
                let label = context(1280.0, 800.0, scale, theme_name);
                let layout = pages_layout(&harness);
                let dock = layout.bookmarks.expect("the bookmark dock is drawn");

                assert!(
                    (dock.panel.height() - 220.0).abs() < 2.0,
                    "{label}: the roomy dock must keep its 220-point default even for an \
                     empty list, got {}",
                    dock.panel.height()
                );
                assert!(
                    dock.panel.height() > 180.0,
                    "{label}: the roomy window must not shrink the dock like a short one, got {}",
                    dock.panel.height()
                );
                assert!(
                    dock.panel.height() <= 222.0,
                    "{label}: the roomy dock must not grow past its 220-point default, got {}",
                    dock.panel.height()
                );
                assert!(
                    layout.thumbnails_content.y <= layout.thumbnails_viewport.height() + 0.5,
                    "{label}: two pages must fit without a thumbnail scrollbar: content {:?}, \
                     viewport {:?}",
                    layout.thumbnails_content,
                    layout.thumbnails_viewport
                );
                assert!(
                    dock.content.y <= dock.viewport.height() + 0.5,
                    "{label}: the bookmark content must fit without a dock scrollbar: content \
                     {:?}, viewport {:?}",
                    dock.content,
                    dock.viewport
                );
                assert!(
                    layout.thumbnails_viewport.height() > 300.0,
                    "{label}: the roomy window must keep a full-height pages list, got {:?}",
                    layout.thumbnails_viewport
                );
            }
        }
    }

    /// The drawn dock rectangle from the last frame.
    fn dock_rect(harness: &Harness<'_, PdfxiApp>) -> egui::Rect {
        pages_layout(harness)
            .bookmarks
            .expect("the bookmark dock is drawn")
            .panel
    }

    /// A Pages app with `count` root bookmarks, so the dock content is taller
    /// than any allowed dock height.
    fn long_bookmarks_app(count: usize) -> PdfxiApp {
        use pdfxi_edit::geometry::PageIndex;
        use pdfxi_edit::navigation::{Bookmark, Destination, FitType, Outline};
        let mut app = pages_app("microsoft-excel-2019-sample.pdf", 2);
        let mut outline = Outline::new();
        for index in 0..count {
            let bookmark = Bookmark::new(format!("Bookmark {}", index + 1))
                .expect("a valid bookmark title")
                .with_destination(Destination::new(PageIndex::new(index % 2), FitType::Fit));
            outline.roots.push(bookmark);
        }
        app.bookmarks.outline = Some(outline);
        app.bookmarks.open = true;
        app
    }

    /// A Pages app with exactly one root bookmark (BUG-120 short-content
    /// coverage).
    fn one_bookmark_app() -> PdfxiApp {
        long_bookmarks_app(1)
    }

    /// BUG-120: a single bookmark is short content; it must not shrink the
    /// 220-point default dock.
    #[test]
    fn a_single_bookmark_does_not_shrink_the_220_default() {
        for (theme, theme_name) in THEMES {
            let app = one_bookmark_app();
            assert_eq!(
                app.bookmarks
                    .outline
                    .as_ref()
                    .expect("the one-bookmark outline")
                    .roots
                    .len(),
                1,
                "the fixture must carry exactly one bookmark"
            );
            let mut harness = pages_harness(egui::vec2(1280.0, 800.0), 1.0, theme, app);
            harness.run_steps(4);
            let layout = pages_layout(&harness);
            let dock = layout.bookmarks.expect("the bookmark dock is drawn");
            assert!(
                (dock.panel.height() - 220.0).abs() < 2.0,
                "{theme_name}: one bookmark must keep the 220-point default, got {}",
                dock.panel.height()
            );
            assert!(
                dock.viewport.height() > 180.0,
                "{theme_name}: the dock must keep its roomy viewport, got {:?}",
                dock.viewport
            );
        }
    }

    /// Drag the dock's top edge from `from_y` to `to_y` at `x`.
    fn drag_dock_edge(harness: &mut Harness<'_, PdfxiApp>, x: f32, from_y: f32, to_y: f32) {
        let point = |y: f32| egui::pos2(x, y);
        harness.event(egui::Event::PointerMoved(point(from_y)));
        harness.run_steps(1);
        harness.event(egui::Event::PointerButton {
            pos: point(from_y),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
        harness.event(egui::Event::PointerMoved(point(to_y)));
        harness.run_steps(3);
        harness.event(egui::Event::PointerButton {
            pos: point(to_y),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(2);
    }

    /// BUG-094: the dock used to keep the height it was clamped to in a smaller
    /// window. After the window grows it must return to the 220-point default
    /// (capped by the room and by its content) unless the user dragged it.
    #[test]
    fn bookmark_dock_returns_to_its_default_height_after_the_window_grows() {
        for (theme, theme_name) in THEMES {
            let mut harness = pages_harness(
                egui::vec2(800.0, 400.0),
                1.0,
                theme,
                long_bookmarks_app(100),
            );
            harness.run_steps(4);
            let small = dock_rect(&harness).height();
            assert!(
                small >= 72.0,
                "{theme_name}: the 800x400 dock must keep at least one row, got {small}"
            );
            assert!(
                small < 160.0,
                "{theme_name}: the 800x400 dock must stay short, got {small}"
            );

            harness.set_size(egui::vec2(800.0, 600.0));
            harness.run_steps(4);
            let middle = dock_rect(&harness).height();
            assert!(
                (middle - 220.0).abs() < 3.0,
                "{theme_name}: 800x600 must restore the 220-point default, got {middle}"
            );

            harness.set_size(egui::vec2(1280.0, 800.0));
            harness.run_steps(4);
            let grown = dock_rect(&harness).height();
            assert!(
                (grown - 220.0).abs() < 3.0,
                "{theme_name}: 1280x800 must keep the 220-point default, got {grown}"
            );
            assert!(
                grown > small + 40.0,
                "{theme_name}: growing the window must give the dock room back: {small} -> {grown}"
            );
        }
    }

    /// BUG-094: once the user drags the dock to a height, growing the window
    /// must not snap it back to the automatic default.
    #[test]
    fn a_user_dragged_dock_height_survives_a_window_growth() {
        const TARGET: f32 = 160.0;
        for (theme, theme_name) in THEMES {
            let mut harness = pages_harness(
                egui::vec2(800.0, 600.0),
                1.0,
                theme,
                long_bookmarks_app(100),
            );
            harness.run_steps(4);
            let before = dock_rect(&harness);
            assert!(
                (before.height() - 220.0).abs() < 3.0,
                "{theme_name}: the default dock is 220 points, got {}",
                before.height()
            );

            drag_dock_edge(
                &mut harness,
                before.center().x,
                before.top(),
                before.bottom() - TARGET,
            );
            let dragged = dock_rect(&harness).height();
            assert!(
                (dragged - TARGET).abs() < 6.0,
                "{theme_name}: dragging the top edge must set about {TARGET} points, got {dragged}"
            );

            harness.set_size(egui::vec2(1280.0, 800.0));
            harness.run_steps(4);
            let grown = dock_rect(&harness).height();
            assert!(
                (grown - dragged).abs() < 6.0,
                "{theme_name}: the dragged height must survive growth: {dragged} -> {grown}"
            );
            assert!(
                (grown - 220.0).abs() > 20.0,
                "{theme_name}: growth must not snap back to the automatic default, got {grown}"
            );

            // BUG-120: 1280x800 -> 800x400 -> 1280x800. The minimum room
            // clamps the dragged height, but the stored user height must come
            // back when the window grows again.
            harness.set_size(egui::vec2(800.0, 400.0));
            harness.run_steps(4);
            let small = dock_rect(&harness).height();
            assert!(
                small >= 72.0 && small < grown,
                "{theme_name}: the 800x400 room must clamp the dragged height, got {small} \
                 from {grown}"
            );
            harness.set_size(egui::vec2(1280.0, 800.0));
            harness.run_steps(4);
            let regrown = dock_rect(&harness).height();
            assert!(
                (regrown - grown).abs() < 6.0,
                "{theme_name}: the dragged height must survive shrink and regrow: \
                 {grown} -> {small} -> {regrown}"
            );
        }
    }

    /// BUG-094: at the 800x400 minimum the allowed range is a single point, so
    /// a drag cannot choose a height. It must not be stored as the user's
    /// height, or growth would keep the dock small; growth must restore the
    /// 220-point default.
    #[test]
    fn a_drag_at_the_minimum_does_not_pin_the_dock_height() {
        for (theme, theme_name) in THEMES {
            let mut harness = pages_harness(
                egui::vec2(800.0, 400.0),
                1.0,
                theme,
                long_bookmarks_app(100),
            );
            harness.run_steps(4);
            let before = dock_rect(&harness);
            assert!(
                before.height() < 96.0,
                "{theme_name}: the 800x400 dock is clamped below one row, got {}",
                before.height()
            );

            drag_dock_edge(
                &mut harness,
                before.center().x,
                before.top(),
                before.top() + 20.0,
            );
            let stored = harness
                .ctx
                .data(|data| data.get_temp::<f32>(egui::Id::new(DOCK_USER_HEIGHT_ID)));
            assert!(
                stored.is_none(),
                "{theme_name}: a drag inside a one-point range must not store a user height, \
                 got {stored:?}"
            );

            harness.set_size(egui::vec2(1280.0, 800.0));
            harness.run_steps(4);
            let grown = dock_rect(&harness).height();
            assert!(
                (grown - 220.0).abs() < 3.0,
                "{theme_name}: growth after a minimum drag must restore the 220-point default, \
                 got {grown}"
            );
        }
    }

    /// BUG-094: the same restore must hold in grid view and in the narrow
    /// 800-wide panel, and a 100-row list must scroll rather than collapse.
    #[test]
    fn bookmark_dock_restores_in_grid_view_and_a_narrow_panel() {
        for (theme, theme_name) in THEMES {
            let mut app = long_bookmarks_app(100);
            app.grid_view = true;
            let mut harness = pages_harness(egui::vec2(800.0, 400.0), 1.0, theme, app);
            harness.run_steps(4);
            let small = dock_rect(&harness).height();
            assert!(
                small >= 72.0,
                "{theme_name}: grid view at 800x400 kept only {small} points"
            );

            harness.set_size(egui::vec2(800.0, 600.0));
            harness.run_steps(4);
            let middle = dock_rect(&harness).height();
            assert!(
                (middle - 220.0).abs() < 3.0,
                "{theme_name}: grid view at 800x600 must restore 220, got {middle}"
            );

            harness.set_size(egui::vec2(1280.0, 800.0));
            harness.run_steps(4);
            let grown = dock_rect(&harness).height();
            assert!(
                (grown - 220.0).abs() < 3.0,
                "{theme_name}: grid view at 1280x800 must keep 220, got {grown}"
            );
            assert!(
                grown > small + 40.0,
                "{theme_name}: grid view growth must return room: {small} -> {grown}"
            );
        }
    }

    /// BUG-094: 100 bookmarks keep the 220-point default when there is room and
    /// leave a scrollable ("more") dock at the 800x400 minimum.
    #[test]
    fn a_long_bookmark_list_keeps_the_220_default_and_scrolls_at_the_minimum() {
        for (theme, theme_name) in THEMES {
            let mut harness = pages_harness(
                egui::vec2(1280.0, 800.0),
                1.0,
                theme,
                long_bookmarks_app(100),
            );
            harness.run_steps(4);
            let layout = pages_layout(&harness);
            let dock = layout.bookmarks.expect("the bookmark dock is drawn");
            assert!(
                (dock.panel.height() - 220.0).abs() < 3.0,
                "{theme_name}: 100 bookmarks with room must cap the dock at its 220-point \
                 default, got {}",
                dock.panel.height()
            );
            assert!(
                dock.content.y > dock.viewport.height() + 1.0,
                "{theme_name}: 100 bookmarks must overflow the dock and scroll, content {:?} \
                 viewport {:?}",
                dock.content,
                dock.viewport
            );
            assert!(
                layout.thumbnails_viewport.height() > 300.0,
                "{theme_name}: the page list must keep its room above the dock, got {:?}",
                layout.thumbnails_viewport
            );

            harness.set_size(egui::vec2(800.0, 400.0));
            harness.run_steps(4);
            let small = pages_layout(&harness)
                .bookmarks
                .expect("the bookmark dock is drawn");
            assert!(
                small.panel.height() >= 72.0,
                "{theme_name}: the dock must not collapse below one row at 800x400, got {}",
                small.panel.height()
            );
            assert!(
                small.content.y > small.viewport.height() + 1.0,
                "{theme_name}: the minimum dock must still offer its scrollbar, content {:?} \
                 viewport {:?}",
                small.content,
                small.viewport
            );
        }
    }

    #[test]
    fn lists_pdfs_sorted_by_name_and_opens_a_row() {
        let dir = temp_dir("list");
        copy_fixture("microsoft-excel-2019-sample.pdf", &dir, "a-excel.pdf");
        copy_fixture("powerpoint-slides.pdf", &dir, "z-slides.pdf");
        std::fs::write(dir.join("notes.txt"), b"not a PDF").expect("write a non-PDF");
        let mut app = PdfxiApp::new();
        app.set_shared_folder(Some(dir.clone()));

        let entries = app.shared_entries().expect("list the shared folder");
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["a-excel.pdf", "z-slides.pdf"]);
        assert!(entries.iter().all(|entry| entry.size > 0));

        let outcome = app.open_document(&entries[1].path);
        assert!(matches!(outcome, crate::OpenOutcome::Opened { .. }));
        assert_eq!(
            app.state
                .active_tab()
                .and_then(|tab| tab.path())
                .map(Path::to_path_buf),
            Some(entries[1].path.clone())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_folder_and_empty_folder_states() {
        let app = PdfxiApp::new();
        assert!(app.shared_entries().expect("no folder").is_empty());
        assert_eq!(app.shared_review_sidecar(), None);

        let dir = temp_dir("empty");
        let mut app = PdfxiApp::new();
        app.set_shared_folder(Some(dir.clone()));
        assert!(app.shared_entries().expect("empty folder").is_empty());
        assert!(matches!(
            app.sync_review_to_shared_folder(),
            Err(error) if error.contains("Open a document")
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn share_review_writes_the_sidecar_with_the_highlight() {
        let dir = temp_dir("share");
        let path = copy_fixture("microsoft-excel-2019-sample.pdf", &dir, "review.pdf");
        let mut app = PdfxiApp::new();
        app.set_shared_folder(Some(dir.clone()));
        app.open_document(&path);
        let id = app.state.active_tab_id().expect("the fixture opens");
        let mut candidate = app.sessions.get(&id).expect("session").document().clone();
        let rect = Rect::new(72.0, 700.0, 200.0, 716.0).expect("a valid rect");
        add_highlight(&mut candidate, 0, &[rect], "Review note", "Reviewer")
            .expect("add a highlight");
        app.sessions
            .get_mut(&id)
            .expect("session")
            .edit(|document| {
                *document = candidate;
                Ok(())
            })
            .expect("commit the highlight");

        let sidecar = app
            .sync_review_to_shared_folder()
            .expect("share the review");
        assert_eq!(
            sidecar.file_name().and_then(|name| name.to_str()),
            Some("review.xfdf")
        );
        let xml = std::fs::read_to_string(&sidecar).expect("read the sidecar");
        assert!(xml.contains("<annots"), "XFDF annots root: {xml}");
        assert!(xml.contains("Highlight"), "XFDF subtype: {xml}");
        assert!(app.status().starts_with("Shared review comments"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_review_adds_one_annotation_and_persists() {
        let dir = temp_dir("import");
        let path = copy_fixture("microsoft-excel-2019-sample.pdf", &dir, "review.pdf");
        {
            let mut author = PdfxiApp::new();
            author.set_shared_folder(Some(dir.clone()));
            author.open_document(&path);
            let id = author.state.active_tab_id().expect("the fixture opens");
            let mut candidate = author
                .sessions
                .get(&id)
                .expect("session")
                .document()
                .clone();
            let rect = Rect::new(72.0, 700.0, 200.0, 716.0).expect("a valid rect");
            add_highlight(&mut candidate, 0, &[rect], "Review note", "Reviewer")
                .expect("add a highlight");
            author
                .sessions
                .get_mut(&id)
                .expect("session")
                .edit(|document| {
                    *document = candidate;
                    Ok(())
                })
                .expect("commit the highlight");
            author
                .sync_review_to_shared_folder()
                .expect("share the review");
        }
        // Restore the clean copy so the import is the only annotation source.
        std::fs::copy(fixture("microsoft-excel-2019-sample.pdf"), &path)
            .expect("reset to the clean fixture");

        let mut app = PdfxiApp::new();
        app.set_shared_folder(Some(dir.clone()));
        app.open_document(&path);
        assert_eq!(
            app.annotations().len(),
            0,
            "the clean copy has no annotations"
        );
        let imported = app
            .import_review_from_shared_folder()
            .expect("import the review");
        assert_eq!(imported, 1);
        assert_eq!(app.annotations().len(), 1);
        assert!(app.status().starts_with("Imported 1 review comment"));

        let checkpoint = dir.join("review-imported.pdf");
        app.save_active_as(&checkpoint)
            .expect("save the imported review");
        let reopened = DocumentSession::open(&checkpoint).expect("reopen the saved file");
        assert_eq!(
            list_annotations(reopened.document(), 0)
                .expect("read annotations")
                .len(),
            1,
            "the imported annotation persists through save and reopen"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Offscreen pictures for this task.
    ///
    /// This mirrors the software rasterizer in `shell/shots.rs`, which fixes a
    /// window size per screen and is owned by another task. It is test-only,
    /// opens no window and uses no pointer input.
    #[cfg(feature = "pdfium")]
    mod pictures {
        use super::{ThemePreference, pages_app};
        use crate::ui::PdfxiApp;
        use egui::{Color32, ColorImage, TextureId, pos2, vec2};
        use std::collections::HashMap;
        use std::path::{Path, PathBuf};

        /// Physical pixels per UI point, matching the review desktop.
        const SCALE: f32 = 1.5;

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

        /// Run the real frame until it settles and draw it. With `scroll`, the
        /// last frames wheel at that point so the picture shows the dock's
        /// scrolled-to-end state.
        fn draw(app: &mut PdfxiApp, size: egui::Vec2, scroll: Option<egui::Pos2>) -> Frame {
            let ctx = egui::Context::default();
            let mut textures = HashMap::new();
            let mut output = None;
            for step in 0..8 {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
                    time: Some(f64::from(step) * 0.5),
                    focused: true,
                    ..Default::default()
                };
                if let Some(at) = scroll.filter(|_| step >= 4) {
                    input.events = vec![
                        egui::Event::PointerMoved(at),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Line,
                            delta: vec2(0.0, -20.0),
                            modifiers: egui::Modifiers::NONE,
                        },
                    ];
                }
                if let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
                    viewport.native_pixels_per_point = Some(SCALE);
                }
                let run = ctx.run(input, |ctx| app.frame_ui(ctx));
                apply_textures(&mut textures, &run.textures_delta);
                output = Some(run);
            }
            let output = output.expect("at least one frame ran");
            let (width, height) = ((size.x * SCALE) as usize, (size.y * SCALE) as usize);
            let mut frame = Frame {
                width,
                height,
                pixels: vec![Color32::BLACK; width * height],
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

        fn write_pictures(size: egui::Vec2, suffix: &str) {
            let Some(dir) = std::env::var_os("PDFXI_PAGES_SHOTS")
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
                let mut app = pages_app("microsoft-excel-2019-sample.pdf", 2);
                app.set_theme_for_picture(theme);
                let frame = draw(&mut app, size, None);
                write_bmp(&dir.join(format!("{name}-{suffix}.bmp")), &frame);
            }
        }

        /// BUG-091: the 800x400 minimum window with the dock wheeled to its end,
        /// so the last bookmark controls are visible.
        #[test]
        fn pages_panel_800x400_scrolled_review_pictures() {
            let Some(dir) = std::env::var_os("PDFXI_PAGES_SHOTS")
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
                let mut app = pages_app("microsoft-excel-2019-sample.pdf", 2);
                app.set_theme_for_picture(theme);
                // Points inside the dock at 800x400.
                let frame = draw(&mut app, vec2(800.0, 400.0), Some(pos2(180.0, 300.0)));
                write_bmp(&dir.join(format!("{name}-800x400-scrolled.bmp")), &frame);
            }
        }

        /// BUG-091: the 800x400 minimum window in both themes.
        #[test]
        fn pages_panel_800x400_review_pictures() {
            write_pictures(vec2(800.0, 400.0), "800x400");
        }

        /// BUG-091: the default review window in both themes.
        #[test]
        fn pages_panel_1280x800_review_pictures() {
            write_pictures(vec2(1280.0, 800.0), "1280x800");
        }

        /// BUG-091: the 800x600 window in both themes.
        #[test]
        fn pages_panel_800x600_review_pictures() {
            write_pictures(vec2(800.0, 600.0), "800x600");
        }
    }
}
