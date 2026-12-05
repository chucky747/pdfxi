//! Left side panel: page thumbnails, Recent, Home, and future rail content.

use std::path::PathBuf;

use pdfxi_edit::document_annotations::{export_xfdf, import_xfdf};

use crate::design::{Icon, Palette};
use crate::shared_folder::SharedFolderSource;
use crate::ui::{AppCommand, PdfxiApp};
#[cfg(feature = "pdfium")]
use pdfxi_render::{CancellationToken, thumbnail::ThumbnailSpec};

use super::capabilities::{Capability, RailItem};
use super::widgets::shell_icon_button;

/// Test-only: id under which the thumbnail scroll geometry is recorded.
#[cfg(test)]
const THUMBNAILS_SCROLL_ID: &str = "pdfxi.pages_panel.thumbnails_scroll";

/// Test-only: id under which the bookmark scroll geometry is recorded.
#[cfg(test)]
const BOOKMARKS_SCROLL_ID: &str = "pdfxi.pages_panel.bookmarks_scroll";

/// Test-only: id under which the whole Pages panel geometry is recorded.
#[cfg(test)]
const PAGES_LAYOUT_ID: &str = "pdfxi.pages_panel.layout";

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
        egui::TopBottomPanel::bottom("shell_storage")
            .exact_height(56.0)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 0,
                right: 0,
                top: 6,
                bottom: 4,
            }))
            .show_inside(ui, |ui| self.storage_meter_ui(ui, palette));

        match self.active_rail {
            RailItem::Pages => self.pages_panel_ui(ui, palette),
            RailItem::Recent => self.recent_panel_ui(ui, palette),
            RailItem::Home => self.home_panel_ui(ui, palette),
            RailItem::Files => self.files_panel_ui(ui, palette),
            RailItem::Starred => self.starred_panel_ui(ui, palette),
            RailItem::Shared => self.shared_panel_ui(ui, palette),
            RailItem::Comments => self.comments_panel_ui(ui, palette),
            RailItem::AiAssistant => self.assistant_panel_ui(ui, palette),
        }
    }

    /// Storage total and a bar scaled to the larger of used and 1 GB.
    fn storage_meter_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        let root = self.settings.library_root_or_default();
        let folder = root
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("library");
        let text = format!(
            "{} used in {folder}",
            crate::ui::library::format_bytes(self.storage_bytes)
        );
        let label = ui.add(
            egui::Label::new(
                egui::RichText::new(text)
                    .size(10.0)
                    .color(palette.text_muted),
            )
            .wrap_mode(egui::TextWrapMode::Extend)
            .sense(egui::Sense::click()),
        );
        let (rect, bar) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::click());
        bar.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Open storage folder")
        });
        let used = self.storage_bytes as f32;
        let scale = used.max(1024.0 * 1024.0 * 1024.0);
        let fraction = (used / scale).clamp(0.0, 1.0);
        ui.painter().rect_filled(rect, 3.0, palette.surface);
        let fill =
            egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * fraction, rect.height()));
        ui.painter().rect_filled(fill, 3.0, palette.accent);
        if label.clicked() || bar.clicked() {
            self.dispatch(AppCommand::OpenStorageFolder, Some(ui.ctx()));
        }
    }

    /// Library folder listing with open and reveal actions.
    fn files_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Files")
                    .size(13.0)
                    .color(palette.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if shell_icon_button(ui, palette, Icon::Recent, 22.0, "Refresh")
                    .on_hover_text("Refresh the library")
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
            if ui.button("Open a PDF").clicked() {
                self.dispatch(AppCommand::OpenDialog, Some(ui.ctx()));
            }
            return;
        }
        for entry in self.library_entries.clone() {
            let title = short_title(&entry.title, 18);
            ui.horizontal(|ui| {
                if ui.selectable_label(false, title).clicked() {
                    self.dispatch(
                        AppCommand::OpenPath(entry.path.to_string_lossy().into_owned()),
                        Some(ui.ctx()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Reveal").clicked() {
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
                .size(13.0)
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
                if ui.selectable_label(false, title).clicked() && !entry.is_missing() {
                    self.dispatch(
                        AppCommand::OpenPath(entry.path.to_string_lossy().into_owned()),
                        Some(ui.ctx()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if entry.is_missing() {
                        if ui.small_button("Remove").clicked() {
                            self.dispatch(
                                AppCommand::RemoveRecent(entry.path.clone()),
                                Some(ui.ctx()),
                            );
                        }
                    } else if ui.small_button("Star").clicked() {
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
                .size(13.0)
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
                if ui.selectable_label(false, title).clicked() {
                    self.dispatch(
                        AppCommand::OpenPath(path.to_string_lossy().into_owned()),
                        Some(ui.ctx()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Unstar").clicked() {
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
                .size(13.0)
                .color(palette.text_muted),
        );
        let Some(root) = self.settings.shared_folder.clone() else {
            ui.label(egui::RichText::new("No shared folder chosen").color(palette.text_muted));
            ui.label(
                egui::RichText::new("Choose one in Settings (gear) > Shared folder.")
                    .size(10.0)
                    .color(palette.text_muted),
            );
            return;
        };
        ui.label(
            egui::RichText::new(format!("Folder: {}", root.display()))
                .size(10.0)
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
                                if ui.selectable_label(false, label).clicked() {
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
            ui.label(egui::RichText::new("Shared review").strong());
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
                .size(10.0)
                .color(palette.text_muted),
            );
            let mut share = false;
            let mut import = false;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Share review comments").clicked() {
                    share = true;
                }
                if ui
                    .add_enabled(exists, egui::Button::new("Import review comments"))
                    .on_disabled_hover_text("Share this document's review first")
                    .clicked()
                {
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
    fn pages_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        #[cfg(test)]
        let panel_rect = ui.max_rect();
        #[cfg(test)]
        let mut bookmarks_layout: Option<BookmarkDockLayout> = None;
        let page_count = self.state.active_tab().map_or(0, |tab| tab.page_count());
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Pages ({page_count})"))
                    .size(13.0)
                    .color(palette.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.capabilities.contains(Capability::Export) {
                    if shell_icon_button(ui, palette, Icon::More, 22.0, "Page options")
                        .on_hover_text("Page options")
                        .clicked()
                    {
                        self.dispatch(AppCommand::PageMenu, Some(ui.ctx()));
                    }
                    if shell_icon_button(ui, palette, Icon::Plus, 22.0, "Add page")
                        .on_hover_text("Add page")
                        .clicked()
                    {
                        self.dispatch(AppCommand::AddPage, Some(ui.ctx()));
                    }
                }
                let glyph = if self.grid_view {
                    Icon::List
                } else {
                    Icon::Grid
                };
                if shell_icon_button(ui, palette, glyph, 22.0, "Toggle page layout")
                    .on_hover_text("Grid or list view")
                    .clicked()
                {
                    self.dispatch(AppCommand::ToggleGrid, Some(ui.ctx()));
                }
            });
        });
        ui.add_space(6.0);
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
        if self.capabilities.contains(Capability::Bookmarks) && self.state.active_tab_id().is_some()
        {
            let available = ui.available_height();
            let max_dock = (available - THUMBNAILS_MIN_HEIGHT).clamp(0.0, 360.0);
            let min_dock = 96.0_f32.min(max_dock);
            let dock = egui::TopBottomPanel::bottom("pages_bookmarks")
                .resizable(true)
                .default_height(220.0)
                .height_range(min_dock..=max_dock)
                .frame(egui::Frame::new())
                .show_inside(ui, |ui| {
                    let scroll = egui::ScrollArea::vertical()
                        .id_salt("pages_bookmarks_scroll")
                        .show(ui, |ui| self.bookmarks_section_ui(ui, palette));
                    #[cfg(test)]
                    ui.ctx().data_mut(|data| {
                        data.insert_temp(
                            egui::Id::new(BOOKMARKS_SCROLL_ID),
                            (scroll.inner_rect, scroll.content_size),
                        );
                    });
                    #[cfg(not(test))]
                    let _ = scroll;
                });
            #[cfg(test)]
            {
                let (viewport, content) = ui
                    .ctx()
                    .data(|data| {
                        data.get_temp::<(egui::Rect, egui::Vec2)>(egui::Id::new(
                            BOOKMARKS_SCROLL_ID,
                        ))
                    })
                    .unwrap_or((egui::Rect::NOTHING, egui::Vec2::ZERO));
                bookmarks_layout = Some(BookmarkDockLayout {
                    panel: dock.response.rect,
                    viewport,
                    content,
                });
            }
            #[cfg(not(test))]
            let _ = dock;
        }
        self.thumbnails_ui(ui);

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
        ui.label(egui::RichText::new("Home").strong().size(13.0));
        ui.add_space(6.0);
        let count = self.library.recent().len();
        let message = match count {
            0 => "Recent files appear after you open documents".to_owned(),
            1 => "1 recent document".to_owned(),
            _ => format!("{count} recent documents"),
        };
        ui.label(egui::RichText::new(message).color(palette.text_muted));
    }

    /// Generate the visible thumbnails, then draw them as a list or a grid.
    fn thumbnails_ui(&mut self, ui: &mut egui::Ui) {
        let page_count = self.state.active_tab().map_or(0, |tab| tab.page_count());
        self.ensure_thumbnails(ui, page_count);
        if self.grid_view {
            self.thumbnail_grid_ui(ui, page_count);
        } else {
            self.thumbnail_list_ui(ui, page_count);
        }
    }

    /// Enqueue and generate a bounded number of visible thumbnails.
    fn ensure_thumbnails(&mut self, ui: &mut egui::Ui, page_count: usize) {
        if self.thumbs.page_count() != page_count {
            self.thumbs.reset(page_count);
            #[cfg(feature = "pdfium")]
            self.thumb_textures.clear();
        }
        self.thumbs.set_row_height(crate::ui::THUMB_ROW_HEIGHT);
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
    fn thumbnail_list_ui(&mut self, ui: &mut egui::Ui, page_count: usize) {
        let active = self.thumbs.active_page();
        let follow = self.thumb_follow_active;
        let mut clicked = None;
        let tile_size = egui::vec2(crate::ui::THUMB_TILE_WIDTH, crate::ui::THUMB_TILE_HEIGHT);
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
                        let fill = if is_active {
                            egui::Color32::from_rgb(214, 231, 252)
                        } else {
                            ui.visuals().extreme_bg_color
                        };
                        let stroke = if is_active {
                            egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(40, 110, 200))
                        } else {
                            ui.visuals().widgets.inactive.fg_stroke
                        };
                        ui.painter().rect_filled(rect, 3.0, fill);
                        ui.painter()
                            .rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Outside);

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
                        if is_active {
                            ui.label(egui::RichText::new(format!("Page {}", page + 1)).strong());
                        } else {
                            ui.label(format!("Page {}", page + 1));
                        }
                        (rect, response)
                    })
                    .inner;
                ui.add_space(8.0);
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
    fn thumbnail_grid_ui(&mut self, ui: &mut egui::Ui, page_count: usize) {
        let active = self.thumbs.active_page();
        let follow = self.thumb_follow_active;
        let mut clicked = None;
        let tile = egui::vec2(84.0, 104.0);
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
                    let fill = if is_active {
                        egui::Color32::from_rgb(214, 231, 252)
                    } else {
                        ui.visuals().extreme_bg_color
                    };
                    let stroke = if is_active {
                        egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(40, 110, 200))
                    } else {
                        ui.visuals().widgets.inactive.fg_stroke
                    };
                    ui.painter().rect_filled(rect, 3.0, fill);
                    ui.painter()
                        .rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Outside);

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
                        egui::FontId::proportional(9.5),
                        ui.visuals().text_color(),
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
                    ui.add_space(2.0);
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

    /// BUG-091: with plenty of room the dock keeps its natural content height
    /// and neither the pages nor the bookmarks need a scrollbar.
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
                    (dock.panel.height() - dock.content.y).abs() < 2.0,
                    "{label}: the dock must shrink to its content when there is room, got {} \
                     for content {:?}",
                    dock.panel.height(),
                    dock.content
                );
                assert!(
                    dock.panel.height() > 180.0,
                    "{label}: the roomy window must not shrink the dock like a short one, got {}",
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
