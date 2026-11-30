//! The empty-document Home (empty state) surface.

use crate::design::{Icon, Palette, icon};
use crate::ui::library::RecentEntry;
use crate::ui::{AppCommand, PdfxiApp};
use std::path::Path;

/// Scroll-area result returned by the compact recent list.
type RecentScrollOutput = egui::containers::scroll_area::ScrollAreaOutput<()>;

/// Height of one compact recent row, in UI points.
const ROW_HEIGHT: f32 = 48.0;
/// Narrowest comfortable recent column, in UI points.
const MIN_COLUMN_WIDTH: f32 = 280.0;
/// Most columns the responsive recent grid ever uses.
const MAX_COLUMNS: usize = 3;
/// Gap between recent rows and columns, in UI points.
const COLUMN_GAP: f32 = 8.0;

/// Pure responsive geometry for the Recent list.
///
/// Columns are derived from the available width and clamped to `1..=3`; rows
/// are `ceil(entries / columns)`. Keeping this free of `egui` lets a widget test
/// assert compactness without depending on the painted geometry.
#[derive(Debug, Clone, Copy)]
struct RecentLayout {
    columns: usize,
    rows: usize,
    row_height: f32,
    column_width: f32,
}

impl RecentLayout {
    /// Compute the layout for `entry_count` entries in `available_width`.
    fn new(available_width: f32, entry_count: usize) -> Self {
        let fit = ((available_width + COLUMN_GAP) / (MIN_COLUMN_WIDTH + COLUMN_GAP)).floor();
        let columns = (fit as isize).clamp(1, MAX_COLUMNS as isize) as usize;
        let column_width = (available_width - COLUMN_GAP * (columns - 1) as f32) / columns as f32;
        let rows = if entry_count == 0 {
            0
        } else {
            entry_count.div_ceil(columns)
        };
        Self {
            columns,
            rows,
            row_height: ROW_HEIGHT,
            column_width,
        }
    }
}

impl PdfxiApp {
    /// Empty-document Home state: compact recent list when available, else CTA.
    ///
    /// Returns the scroll-area output when recents were rendered so widget tests
    /// can compare the content extent with the visible viewport. The
    /// "Open another PDF" action stays outside the scroll area.
    pub(crate) fn empty_home_ui(
        &mut self,
        ui: &mut egui::Ui,
        palette: Palette,
    ) -> Option<RecentScrollOutput> {
        let recents: Vec<_> = if self.active_rail == crate::ui::RailItem::Home {
            self.library.recent().to_vec()
        } else {
            Vec::new()
        };
        if !recents.is_empty() {
            return ui
                .vertical_centered_justified(|ui| {
                    ui.add_space(24.0);
                    ui.label(
                        egui::RichText::new("Recent")
                            .size(18.0)
                            .strong()
                            .color(palette.text),
                    );
                    ui.add_space(8.0);
                    let output = self.recent_list_ui(ui, palette, &recents);
                    ui.add_space(16.0);
                    if ui.button("Open another PDF").clicked() {
                        self.dispatch(AppCommand::OpenDialog, Some(ui.ctx()));
                    }
                    output
                })
                .inner
                .into();
        }

        ui.vertical_centered(|ui| {
            ui.add_space(96.0);
            let (mark, _) = ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::hover());
            ui.painter().rect_filled(mark, 14.0, palette.accent);
            icon(
                ui.painter(),
                mark.shrink(15.0),
                Icon::File,
                egui::Color32::WHITE,
            );
            ui.add_space(16.0);
            ui.label(
                egui::RichText::new("Open a PDF to begin")
                    .size(20.0)
                    .strong()
                    .color(palette.text),
            );
            ui.add_space(14.0);
            let open =
                egui::Button::new(egui::RichText::new("Open a PDF").color(egui::Color32::WHITE))
                    .fill(palette.accent)
                    .corner_radius(8.0)
                    .min_size(egui::vec2(150.0, 36.0));
            if ui.add(open).clicked() {
                self.dispatch(AppCommand::OpenDialog, Some(ui.ctx()));
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new("or drop a file here").color(palette.text_muted));
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Ctrl+O")
                    .monospace()
                    .color(palette.text_muted),
            );
        });
        None
    }

    /// Draw every persisted recent in a compact, scrollable responsive grid.
    fn recent_list_ui(
        &mut self,
        ui: &mut egui::Ui,
        palette: Palette,
        recents: &[RecentEntry],
    ) -> RecentScrollOutput {
        // Derive the grid from the width available before the scroll area so the
        // column count does not depend on the scroll area's own content width.
        let layout = RecentLayout::new(ui.available_width() - 24.0, recents.len());
        // Key the scroll state by the planned grid so a layout change starts
        // from the top instead of keeping an offset into a different shape.
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .id_salt(("pdfxi-recent-grid", layout.rows, layout.columns))
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(12, 0))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(COLUMN_GAP, COLUMN_GAP);
                        for row in recents.chunks(layout.columns) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(COLUMN_GAP, 0.0);
                                for entry in row {
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(layout.column_width, layout.row_height),
                                        egui::Layout::top_down(egui::Align::LEFT),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.y = 0.0;
                                            self.recent_row_ui(ui, palette, entry);
                                        },
                                    );
                                }
                            });
                        }
                    });
            })
    }

    /// Draw one transparent, full-width recent row.
    ///
    /// The row is a frameless interactive rect: no fill, no border, no tile.
    /// Hover paints only a subtle surface wash; keyboard focus paints a 2px
    /// ring; a 0.5px rule closes the row. Missing entries keep the same shape
    /// with muted text and an AccessKit-disabled node, never a disabled box.
    fn recent_row_ui(&mut self, ui: &mut egui::Ui, palette: Palette, entry: &RecentEntry) {
        let missing = entry.is_missing();
        let title = if missing {
            format!("{} (missing)", entry.title)
        } else {
            entry.title.clone()
        };
        let folder = entry
            .path
            .parent()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| entry.path.to_string_lossy().into_owned());
        let date: String = entry.last_opened.chars().take(10).collect();
        let location = if entry.last_page > 1 {
            format!("{folder}  {date}  p{}", entry.last_page)
        } else {
            format!("{folder}  {date}")
        };

        let row_width = ui.available_width();
        let sense = if missing {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        };
        let (rect, response) = ui.allocate_exact_size(egui::vec2(row_width, ROW_HEIGHT), sense);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, !missing, title.clone())
        });

        if !missing && response.hovered() {
            ui.painter()
                .rect_filled(rect, 6.0_f32, palette.surface_hover);
        }
        ui.painter().hline(
            rect.x_range(),
            rect.max.y - 0.5,
            egui::Stroke::new(0.5_f32, palette.border),
        );

        let mut title_font = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Button)
            .cloned()
            .unwrap_or_else(|| egui::FontId::new(13.0, egui::FontFamily::Proportional));
        title_font.size = 13.0;
        let mut meta_font = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Body)
            .cloned()
            .unwrap_or_else(|| egui::FontId::new(11.0, egui::FontFamily::Proportional));
        meta_font.size = 11.0;
        let meta_size = meta_font.size;

        let left = rect.min.x + 12.0;
        let right = rect.max.x - 12.0;
        let clip =
            egui::Rect::from_min_max(egui::pos2(left, rect.min.y), egui::pos2(right, rect.max.y));
        let painter = ui.painter().with_clip_rect(clip);
        let title_color = if missing {
            palette.text_muted
        } else {
            palette.text
        };
        painter.text(
            egui::pos2(left, rect.min.y + 5.0),
            egui::Align2::LEFT_TOP,
            &title,
            title_font,
            title_color,
        );
        painter.text(
            egui::pos2(right, rect.min.y + 6.0),
            egui::Align2::RIGHT_TOP,
            &date,
            meta_font.clone(),
            palette.text_muted,
        );
        painter.text(
            egui::pos2(left, rect.min.y + 24.0),
            egui::Align2::LEFT_TOP,
            &location,
            meta_font,
            palette.text_muted,
        );

        // Expose the painted metadata line (folder, date, last page) as its own
        // accessible label. `Ui::interact` registers a hover-sense widget for
        // this rect without touching the layout cursor, so row height, spacing
        // and the list extent are unchanged and the row's Button keeps its
        // title-only name.
        let metadata_rect = egui::Rect::from_min_max(
            egui::pos2(left, rect.min.y + 24.0),
            egui::pos2(right, rect.min.y + 24.0 + meta_size),
        );
        ui.interact(
            metadata_rect,
            response.id.with("recent-metadata"),
            egui::Sense::hover(),
        )
        .widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, !missing, location.clone())
        });

        if response.clicked() {
            self.dispatch(
                AppCommand::OpenPath(entry.path.to_string_lossy().into_owned()),
                Some(ui.ctx()),
            );
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                6.0_f32,
                egui::Stroke::new(2.0_f32, palette.accent),
                egui::StrokeKind::Outside,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    fn fixture(relative: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
    }

    fn recent_dir() -> PathBuf {
        fixture("../../target/tmp/t0397-layout")
    }

    /// Seed `count` real files so entries are enabled and their titles match
    /// exactly (missing entries append " (missing)" to the button label).
    fn seed_recents(app: &mut PdfxiApp, count: usize) -> Vec<String> {
        let root = recent_dir();
        std::fs::create_dir_all(&root).expect("create the temporary fixture folder");
        let source = fixture("../../fixtures/minimal.pdf");
        let mut titles = Vec::new();
        for index in (0..count).rev() {
            let title = format!("Document {index:02}");
            let path = root.join(format!("doc-{index:02}.pdf"));
            std::fs::copy(&source, &path).expect("copy the fixture PDF");
            app.library.record_open(&path, &title, 1);
            titles.push(title);
        }
        titles.reverse();
        app.active_rail = crate::ui::RailItem::Home;
        titles
    }

    /// Render the real Home surface in a harness of the requested size.
    fn harness_at(app: PdfxiApp, size: egui::Vec2) -> Harness<'static, PdfxiApp> {
        Harness::builder().with_size(size).build_state(
            |ctx, app| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let palette = Palette::for_mode(app.theme);
                    let _ = app.empty_home_ui(ui, palette);
                });
            },
            app,
        )
    }

    #[test]
    fn recent_layout_is_compact_at_three_widths() {
        let wide = RecentLayout::new(1200.0, 20);
        assert_eq!(wide.columns, 3);
        assert_eq!(wide.rows, 7);
        assert!(wide.row_height <= 48.0);

        let medium = RecentLayout::new(700.0, 20);
        assert_eq!(medium.columns, 2);
        assert_eq!(medium.rows, 10);

        let narrow = RecentLayout::new(360.0, 20);
        assert_eq!(narrow.columns, 1);
        assert_eq!(narrow.rows, 20);

        assert_eq!(RecentLayout::new(1200.0, 0).rows, 0);
    }

    #[test]
    fn all_twenty_recent_entries_render_and_the_last_is_reachable() {
        let mut app = PdfxiApp::new();
        let titles = seed_recents(&mut app, 20);
        assert_eq!(app.library.recent().len(), 20);

        // Capture the scroll-area viewport and scroll offset from the real
        // ScrollAreaOutput on every frame. These are UI-point coordinates, the
        // same space as Node::rect() from the AccessKit tree.
        #[derive(Debug, Clone, Copy)]
        struct Viewport {
            content_size: egui::Vec2,
            inner_rect: egui::Rect,
            offset_y: f32,
        }
        let viewport = Rc::new(RefCell::new(None));
        let viewport_for_ui = Rc::clone(&viewport);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 300.0))
            .build_state(
                move |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let palette = Palette::for_mode(app.theme);
                        let output = app.empty_home_ui(ui, palette);
                        *viewport_for_ui.borrow_mut() = output.map(|out| Viewport {
                            content_size: out.content_size,
                            inner_rect: out.inner_rect,
                            offset_y: out.state.offset.y,
                        });
                    });
                },
                app,
            );
        harness.run();

        let before = (*viewport.borrow()).expect("the recent list rendered");
        assert!(
            before.content_size.y > before.inner_rect.height(),
            "content {:?} must exceed the viewport {:?}",
            before.content_size,
            before.inner_rect
        );

        let last = &titles[19];
        // The last row is a real AccessKit node even while off-screen, so its
        // bounding box can be measured before and after the scroll.
        let rect_before = harness.get_by_label(last).rect();
        assert!(
            rect_before.center().y > before.inner_rect.max.y,
            "the 20th row {rect_before:?} must start below the viewport bottom \
             {:?} before scrolling",
            before.inner_rect
        );

        harness.get_by_label(last).scroll_to_me();
        harness.run();

        let after = (*viewport.borrow()).expect("the recent list rendered again");
        let rect_after = harness.get_by_label(last).rect();
        assert!(
            rect_after.center().y <= after.inner_rect.max.y
                && rect_after.center().y >= after.inner_rect.min.y,
            "the 20th row {rect_after:?} must be inside the viewport {:?} after scrolling",
            after.inner_rect
        );
        // Two independent proofs that scrolling actually happened: the row
        // moved up in screen coordinates, and the ScrollArea's own offset
        // advanced. `scroll_to_me` sends a ScrollIntoView action rather than
        // returning an offset, so both are read back after the frame runs.
        assert!(
            rect_after.center().y < rect_before.center().y,
            "the 20th row must move up: before {:?}, after {:?}",
            rect_before.center(),
            rect_after.center()
        );
        assert!(
            after.offset_y > before.offset_y,
            "the ScrollArea offset must advance: before {}, after {}",
            before.offset_y,
            after.offset_y
        );
    }

    #[test]
    fn missing_recent_row_is_disabled_and_labelled() {
        let mut app = PdfxiApp::new();
        app.active_rail = crate::ui::RailItem::Home;
        app.library
            .record_open(&recent_dir().join("not-on-disk.pdf"), "Gone", 3);

        let mut harness = harness_at(app, egui::vec2(1000.0, 300.0));
        harness.run();

        let row = harness.get_by_label("Gone (missing)");
        assert!(row.accesskit_node().is_disabled());
    }

    #[test]
    fn recent_row_click_opens_the_fixture_and_reports_a_status() {
        let mut app = PdfxiApp::new();
        app.active_rail = crate::ui::RailItem::Home;
        let path = fixture("../../fixtures/minimal.pdf");
        app.library.record_open(&path, "minimal", 1);

        let mut harness = harness_at(app, egui::vec2(1000.0, 300.0));
        harness.run();
        harness.get_by_label("minimal").click();
        harness.run();

        assert_eq!(harness.state().state().tab_count(), 1);
        assert!(
            harness.state().status().contains("Opened"),
            "status after the click: {}",
            harness.state().status()
        );
    }

    #[test]
    fn recent_rows_expose_their_metadata_to_accessibility() {
        let mut app = PdfxiApp::new();
        app.active_rail = crate::ui::RailItem::Home;

        // Two real files under a neutral folder so both rows are enabled and
        // the painted folder name comes from the path, not an absolute user path.
        let root = fixture("../../target/tmp/t0397-a11y/t0397-fixtures");
        std::fs::create_dir_all(&root).expect("create the accessibility fixture folder");
        let source = fixture("../../fixtures/minimal.pdf");
        for (file, title, page) in [("alpha.pdf", "Alpha", 1), ("beta.pdf", "Beta", 3)] {
            let path = root.join(file);
            std::fs::copy(&source, &path).expect("copy the fixture PDF");
            app.library.record_open(&path, title, page);
        }

        // Build the exact strings the production code paints for each row.
        let metadata: Vec<String> = app
            .library
            .recent()
            .iter()
            .map(|entry| {
                let date: String = entry.last_opened.chars().take(10).collect();
                if entry.last_page > 1 {
                    format!("t0397-fixtures  {date}  p{}", entry.last_page)
                } else {
                    format!("t0397-fixtures  {date}")
                }
            })
            .collect();
        assert_eq!(metadata.len(), 2);

        // Render the real Home surface and inspect its AccessKit tree.
        let mut harness = harness_at(app, egui::vec2(1000.0, 300.0));
        harness.run();

        for text in &metadata {
            let node = harness.get_by_role_and_label(egui::accesskit::Role::Label, text.as_str());
            assert_eq!(node.accesskit_node().role(), egui::accesskit::Role::Label);
        }

        // The row Buttons remain named by their titles only.
        for title in ["Alpha", "Beta"] {
            let button = harness.get_by_role_and_label(egui::accesskit::Role::Button, title);
            assert_eq!(button.accesskit_node().label().as_deref(), Some(title));
        }
        for text in &metadata {
            assert!(
                harness
                    .query_by_role_and_label(egui::accesskit::Role::Button, text.as_str())
                    .is_none(),
                "the row Button label must stay title-only, found metadata: {text}"
            );
        }
    }
}
