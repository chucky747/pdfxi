//! Right-hand tools panel with a search filter.

use crate::design::Palette;
use crate::design::space;
use crate::design::typography::TypeRole;
use crate::ui::PdfxiApp;

use super::capabilities::{ToolRow, tool_rows_for};
use super::widgets::shell_tool_row;

/// Test-only: id under which the drawn panel metrics are recorded.
///
/// Only the crate's tests read this back through [`egui::Context::data`]. It is
/// not persisted, and release builds never write it.
#[cfg(test)]
const ROWS_METRICS_ID: &str = "pdfxi.tools_panel.rows_metrics";

/// Test-only: the panel content box, the scroll viewport and the scroll content
/// size from one frame.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowsMetrics {
    /// The side panel's content box (inside its margins).
    pub(crate) panel: egui::Rect,
    /// The visible part of the scroll area.
    pub(crate) viewport: egui::Rect,
    /// The laid-out content size (rows and the Export card).
    pub(crate) content_size: egui::Vec2,
}

/// Test-only: read back the metrics of the last drawn tools panel.
#[cfg(test)]
pub(crate) fn rows_metrics(ctx: &egui::Context) -> Option<RowsMetrics> {
    ctx.data(|data| data.get_temp(egui::Id::new(ROWS_METRICS_ID)))
}

impl PdfxiApp {
    /// The tools-panel rows for the open document.
    ///
    /// A capability alone is not enough: Fill & Sign is listed only when the
    /// active document actually carries an AcroForm, so the panel never offers
    /// a tool that could only report "no form fields". Place signature needs an
    /// open document for the same reason: placement edits the active page.
    /// Every other row is filtered by capability and by the search query.
    #[must_use]
    pub fn tools_panel_rows(&self) -> Vec<ToolRow> {
        let forms_available = self.forms_available();
        let document_open = self.state.active_tab_id().is_some();
        tool_rows_for(self.capabilities, &self.tools_search)
            .into_iter()
            .filter(|row| forms_available || row.command.label() != "fill-and-sign")
            .filter(|row| document_open || row.command.label() != "place-signature")
            .filter(|row| document_open || row.command.label() != "request-signature")
            .filter(|row| document_open || row.command.label() != "document-properties")
            .filter(|row| document_open || row.command.label() != "redact")
            .collect()
    }

    /// Draw the tools panel. Rows appear only when their capability is enabled
    /// and, for document-dependent tools, when the document supports them.
    pub(crate) fn tools_panel_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        // BUG-098: the panel is the only consumer of the one-shot reveal. A
        // request is meaningful only for a panel that is drawing the open card;
        // drop a stale one so it cannot fire on a later open.
        if !self.tools_open || !self.export_ui.open {
            self.export_ui.reveal = false;
        }
        #[cfg(test)]
        let panel_rect = ui.max_rect();

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Tools")
                    .font(TypeRole::Title.font_id_in(ui))
                    .color(palette.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let search = ui.add(
                    crate::ui::shell::widgets::text_box(&mut self.tools_search)
                        .hint_text("Search tools")
                        .desired_width(112.0),
                );
                search.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Search tools")
                });
            });
        });
        ui.add_space(space::S8);

        // Rows and the Export card share one scroll area. The card is drawn in
        // the same content, so it can never clip the rows or collapse them to a
        // sliver in a short window, and in a tall window the area shrinks to
        // their combined content.
        let rows = self.tools_panel_rows();
        let empty = rows.is_empty();
        // The scroll area may never claim more than the panel's remaining
        // height: in an overlay drawer the body ends above the bottom bar, and
        // a viewport taller than that would paint rows past the drawer edge.
        let cursor_top = ui.cursor().top();
        let row_room = (ui.max_rect().bottom() - cursor_top).max(0.0);
        let _output = egui::ScrollArea::vertical()
            .id_salt("tools_panel_rows")
            .auto_shrink([false, true])
            .max_height(row_room)
            // egui floors a scroll area at its `min_scrolled_size` (64 pt by
            // default); without this the viewport would be taller than the
            // drawer and paint rows past its edge.
            .min_scrolled_height(0.0)
            .show(ui, |ui| {
                for row in rows {
                    let response = shell_tool_row(ui, palette, row.icon, row.label, false);
                    // BUG-085: a keyboard-focused row gets one scroll when the
                    // focus arrives, and then never fights the user's wheel.
                    if response.gained_focus() {
                        response.scroll_to_me(Some(egui::Align::Center));
                    }
                    if response.clicked() {
                        self.dispatch(row.command.clone(), Some(ui.ctx()));
                    }
                }
                if empty {
                    let message = if self.tools_search.trim().is_empty() {
                        "Tools appear as features are enabled"
                    } else {
                        "No tools match your search"
                    };
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(message)
                                .font(TypeRole::Caption.font_id_in(ui))
                                .color(palette.text_muted),
                        )
                        .wrap_mode(egui::TextWrapMode::Extend),
                    );
                }
                // BUG-092: `/Export` always carries a one-shot reveal request.
                // The panel owns the scroll viewport, so it consumes the
                // request here. This works when the card was already open, the
                // user scrolled to the top and the panel was closed: reopening
                // brings the card's top back, and no later frame fights the
                // wheel. The card itself no longer scrolls.
                if self.export_ui.open && self.export_ui.reveal {
                    self.export_ui.reveal = false;
                    let top = ui.cursor().top();
                    let card_top = egui::Rect::from_min_max(
                        egui::pos2(ui.max_rect().left(), top),
                        egui::pos2(ui.max_rect().right(), top),
                    );
                    ui.scroll_to_rect(card_top, Some(egui::Align::TOP));
                }

                // The Export card belongs to the panel, not to the shell after
                // it: draw it as the last part of the scrolling content. Wrap
                // its labels at the panel width so a long IO error or absolute
                // path is readable instead of clipped at the panel edge.
                ui.scope(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    self.export_card_ui(ui, palette);
                });

                // The card's controls are created inside export_card_ui, so
                // give whichever one just gained keyboard focus the same
                // one-shot reveal as a row (notably the card's Export button).
                // Not in the frame of a click: `read_response` then makes egui
                // take the focus from a field that this click opened (BUG-224).
                if !ui.input(|input| input.pointer.any_click())
                    && let Some(focused) = ui.ctx().memory(|memory| memory.focused())
                    && let Some(response) = ui.ctx().read_response(focused)
                    && response.gained_focus()
                    && ui.min_rect().contains_rect(response.rect)
                {
                    response.scroll_to_me(Some(egui::Align::Center));
                }
            });

        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            // The paint viewport is computed after `auto_shrink`:
            // `ScrollAreaOutput::inner_rect` is the area offered to the scroll
            // area, and the allocation shrinks its height to the content when
            // the content fits.
            let inner = _output.inner_rect;
            let viewport = egui::Rect::from_min_size(
                inner.min,
                egui::vec2(inner.width(), inner.height().min(_output.content_size.y)),
            );
            data.insert_temp(
                egui::Id::new(ROWS_METRICS_ID),
                RowsMetrics {
                    panel: panel_rect,
                    viewport,
                    content_size: _output.content_size,
                },
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::ui::shell::export_card::ExportChoice;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use std::path::PathBuf;

    /// A realistic worst-case IO error: wrapped text and a long absolute path.
    const LONG_ERROR: &str = "Could not write C:\\Users\\someone\\Documents\\Quarterly \
        reports\\2026\\consolidated-financial-statements.pdf: access denied (os error 5)";

    /// The long path shown by the last-export line.
    const LONG_EXPORT_PATH: &str = "C:/Users/someone/Documents/Quarterly \
        reports/2026/consolidated-financial-statements.pdf";

    /// BUG-090: the card shows only the file and its folder, never the full
    /// drive-qualified path.
    fn last_export_label() -> String {
        "Last export: consolidated-financial-statements.pdf in 2026".to_owned()
    }

    /// A pathless tab: the document-dependent rows are present without needing
    /// PDFium, so these tests run under both feature sets.
    fn app_with_tools() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        app.state.open_tab("tools-panel-test.pdf");
        app.tools_open = true;
        app
    }

    fn harness_at(size: egui::Vec2, app: PdfxiApp) -> Harness<'static, PdfxiApp> {
        let mut harness = Harness::builder()
            .with_size(size)
            .build_state(|ctx, app| app.frame_ui(ctx), app);
        harness.run_steps(3);
        harness
    }

    /// The panel and scroll metrics recorded by the last drawn frame.
    fn rows_metrics(harness: &Harness<'_, PdfxiApp>) -> RowsMetrics {
        harness
            .ctx
            .data(|data| data.get_temp::<RowsMetrics>(egui::Id::new(ROWS_METRICS_ID)))
            .expect("the tools panel records its metrics")
    }

    fn wheel(harness: &mut Harness<'_, PdfxiApp>, at: egui::Pos2, lines: f32) {
        harness.event(egui::Event::PointerMoved(at));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -lines),
            modifiers: egui::Modifiers::NONE,
        });
    }

    /// Wheel to the top of the panel content. Opening the Export card reveals
    /// it once, so scroll tests start from the top on purpose.
    fn scroll_to_top(harness: &mut Harness<'_, PdfxiApp>, viewport: egui::Rect) {
        for _ in 0..400 {
            if harness.get_by_label("Edit PDF").rect().top() >= viewport.top() - 0.5 {
                return;
            }
            wheel(harness, viewport.center(), -1.0);
            harness.run();
        }
        panic!("the rows never reached the top of the viewport");
    }

    /// The worst-case card: JPEG when this build can write it, plus a long
    /// wrapped error and a long last-export path.
    fn worst_case_export(app: &mut PdfxiApp) {
        app.export_ui.open = true;
        #[cfg(feature = "pdfium")]
        {
            app.export_ui.format = ExportChoice::Jpeg;
        }
        #[cfg(not(feature = "pdfium"))]
        {
            app.export_ui.format = ExportChoice::Text;
        }
        app.export_ui.error = Some(LONG_ERROR.to_owned());
        app.export_ui.last_path = Some(PathBuf::from(LONG_EXPORT_PATH));
    }

    /// The Export card's format picker, identified by the value it shows.
    fn export_combo_rect(harness: &Harness<'_, PdfxiApp>) -> egui::Rect {
        harness
            .query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|node| node.accesskit_node().value().as_deref() == Some("Plain text (.txt)"))
            .expect("the Export card draws its format picker")
            .rect()
    }

    /// The card's own Export button, not the command bar tile.
    fn card_export_rect(harness: &Harness<'_, PdfxiApp>) -> egui::Rect {
        harness
            .query_all_by_role_and_label(egui::accesskit::Role::Button, "Export")
            .map(|node| node.rect())
            .max_by(|a, b| a.top().total_cmp(&b.top()))
            .expect("the Export card has an Export button")
    }

    /// Whether the whole line is inside the viewport vertically. A long
    /// unbreakable path token may still extend past the panel's right edge.
    fn vertically_inside(viewport: egui::Rect, rect: egui::Rect) -> bool {
        rect.top() >= viewport.top() - 0.5 && rect.bottom() <= viewport.bottom() + 0.5
    }

    fn scroll_until_vertically_visible(
        harness: &mut Harness<'_, PdfxiApp>,
        viewport: egui::Rect,
        label: &str,
    ) -> usize {
        let mut steps = 0;
        while !vertically_inside(viewport, harness.get_by_label(label).rect()) && steps < 1200 {
            wheel(harness, viewport.center(), 1.0);
            harness.run();
            steps += 1;
        }
        steps
    }

    /// BUG-085: at 800x600 points the panel ran past the window, so the last
    /// row (Document properties) was painted outside the panel and no wheel or
    /// keyboard path could reach it. The rows now live in a vertical scroll
    /// area, and the last row must scroll fully inside its viewport.
    #[test]
    fn document_properties_scrolls_into_view_in_a_short_window() {
        let mut harness = harness_at(egui::vec2(800.0, 600.0), app_with_tools());
        let metrics = rows_metrics(&harness);
        assert!(
            harness
                .state()
                .tools_panel_rows()
                .iter()
                .any(|row| row.label == "Document properties"),
            "Document properties is the last row and must be laid out"
        );
        assert!(
            metrics.content_size.y > metrics.viewport.height() + 0.5,
            "the rows must be taller than their viewport: content {:?}, viewport {:?}",
            metrics.content_size,
            metrics.viewport
        );

        let mut steps = 0;
        while !metrics
            .viewport
            .contains_rect(harness.get_by_label("Document properties").rect())
            && steps < 400
        {
            wheel(&mut harness, metrics.viewport.center(), 1.0);
            harness.run();
            steps += 1;
        }
        let after = harness.get_by_label("Document properties").rect();
        assert!(
            metrics.viewport.contains_rect(after),
            "Document properties never scrolled into view: {after:?} not inside {:?} after \
             {steps} wheel steps",
            metrics.viewport
        );
    }

    /// BUG-085 (review finding 1): Tab-focusing the last row must scroll it into
    /// the visible viewport, not leave it focused but off-screen.
    #[test]
    fn tab_focusing_document_properties_scrolls_it_into_view() {
        let mut harness = harness_at(egui::vec2(800.0, 600.0), app_with_tools());
        let metrics = rows_metrics(&harness);
        assert!(
            metrics.content_size.y > metrics.viewport.height() + 0.5,
            "the rows must be taller than their viewport"
        );

        // Start on the second-to-last row so a real Tab press moves focus to
        // Document properties. The rail also has an AI Assistant entry, so take
        // the node inside the tools panel.
        harness
            .query_all_by_label("AI Assistant")
            .find(|node| node.rect().center().x >= metrics.panel.left())
            .expect("the tools panel has an AI Assistant row")
            .focus();
        harness.run_steps(2);
        assert!(
            harness
                .query_all_by_label("AI Assistant")
                .find(|node| node.rect().center().x >= metrics.panel.left())
                .expect("the tools panel row")
                .accesskit_node()
                .is_focused(),
            "the Tab starting point must have focus"
        );

        harness.key_press(egui::Key::Tab);
        harness.run_steps(3);

        let last = harness.get_by_label("Document properties");
        assert!(
            last.accesskit_node().is_focused(),
            "Tab must move focus to Document properties"
        );
        assert!(
            metrics.viewport.contains_rect(last.rect()),
            "a focused Document properties row must be scrolled into view: {:?} not inside {:?}",
            last.rect(),
            metrics.viewport
        );
    }

    /// BUG-085 (review finding 1): focus reveals a row once. It must not drag
    /// the row back when the user wheels it away while it still has focus.
    #[test]
    fn a_focused_row_is_not_pulled_back_after_the_user_scrolls_away() {
        let mut harness = harness_at(egui::vec2(800.0, 600.0), app_with_tools());
        let metrics = rows_metrics(&harness);
        assert!(metrics.content_size.y > metrics.viewport.height() + 0.5);

        harness.get_by_label("Document properties").focus();
        harness.run_steps(3);
        assert!(
            metrics
                .viewport
                .contains_rect(harness.get_by_label("Document properties").rect()),
            "the focus reveal must scroll the last row into view first"
        );

        let mut steps = 0;
        while metrics
            .viewport
            .contains_rect(harness.get_by_label("Document properties").rect())
            && steps < 200
        {
            wheel(&mut harness, metrics.viewport.center(), -1.0);
            // One frame per wheel: the old has_focus code never settles
            // (`Harness::run` would hit max_steps), so step explicitly.
            harness.run_steps(1);
            steps += 1;
        }
        let away = harness.get_by_label("Document properties").rect();
        assert!(
            !metrics.viewport.contains_rect(away),
            "the user must be able to wheel a focused row out of view: {away:?} still inside {:?}",
            metrics.viewport
        );

        // No input: the one-shot reveal must not fire again.
        harness.run_steps(6);
        let after = harness.get_by_label("Document properties").rect();
        assert!(
            !metrics.viewport.contains_rect(after),
            "a focused row must not fight the wheel: {after:?} came back inside {:?}",
            metrics.viewport
        );
    }

    /// BUG-085 (review findings 2/3): the Export card shares the scroll area
    /// with the rows, so its last line is reachable at 800x600, 1280x800 and
    /// the 800x400 minimum window with a realistic long error and path.
    #[test]
    fn the_export_card_scrolls_to_its_last_line_at_documented_sizes() {
        for (width, height) in [(800.0_f32, 600.0_f32), (1280.0, 800.0), (800.0, 400.0)] {
            let mut app = app_with_tools();
            worst_case_export(&mut app);
            let mut harness = harness_at(egui::vec2(width, height), app);
            let metrics = rows_metrics(&harness);
            assert!(
                metrics.content_size.y > metrics.viewport.height() + 0.5,
                "{width}x{height}: the content must overflow"
            );
            scroll_to_top(&mut harness, metrics.viewport);
            // The Copy path button is the card's last line; the short
            // last-export label sits directly above it.
            let label = "Copy path";
            let before = harness.get_by_label(label).rect();
            assert!(
                before.top() >= metrics.viewport.bottom() - 0.5,
                "{width}x{height}: the last card line must start below the viewport: {before:?} \
                 vs {:?}",
                metrics.viewport
            );
            let steps = scroll_until_vertically_visible(&mut harness, metrics.viewport, label);
            let after = harness.get_by_label(label).rect();
            let short = last_export_label();
            assert!(
                harness.get_by_label(&short).rect().width() > 0.0,
                "the short last-export label is drawn"
            );
            assert!(
                !short.contains("C:\\"),
                "the card must not show a drive-qualified path: {short}"
            );
            assert!(
                vertically_inside(metrics.viewport, after)
                    && after.left() >= metrics.viewport.left(),
                "{width}x{height}: the last card line must be scrolled into the viewport \
                 vertically: {after:?} vs {:?} after {steps} steps",
                metrics.viewport
            );
        }
    }

    /// BUG-085 (review findings 2/3): without a card the 800x400 minimum
    /// window must still show about three rows, not a sliver.
    #[test]
    fn a_short_window_without_a_card_keeps_at_least_three_rows() {
        let harness = harness_at(egui::vec2(800.0, 400.0), app_with_tools());
        let metrics = rows_metrics(&harness);
        // DESIGN.md 5.2/6.5: a tool row is 28 pt high with an 8 pt gap.
        let three_rows = 3.0 * (crate::design::metrics::TOOL_ROW + 8.0) - 8.0;
        assert!(
            metrics.viewport.height() >= three_rows,
            "800x400 without a card must keep at least three rows (~{three_rows} points), got {:?}",
            metrics.viewport
        );
    }

    /// BUG-085: keyboard focus on the card's Export button reveals it once.
    #[test]
    fn focusing_the_card_export_button_scrolls_it_into_view() {
        let mut app = app_with_tools();
        worst_case_export(&mut app);
        let mut harness = harness_at(egui::vec2(800.0, 600.0), app);
        let metrics = rows_metrics(&harness);
        scroll_to_top(&mut harness, metrics.viewport);
        let before = card_export_rect(&harness);
        assert!(
            before.top() >= metrics.viewport.bottom() - 0.5,
            "the card's Export button must start below the viewport: {before:?} vs {:?}",
            metrics.viewport
        );

        harness
            .query_all_by_role_and_label(egui::accesskit::Role::Button, "Export")
            .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
            .expect("the Export card has an Export button")
            .focus();
        harness.run_steps(4);

        let after = card_export_rect(&harness);
        assert!(
            metrics.viewport.contains_rect(after),
            "focusing the card's Export button must scroll it into view: {after:?} vs {:?}",
            metrics.viewport
        );
    }

    /// BUG-085 (review finding 2): in a tall window the rows fit, so the area
    /// shrinks to their content, no scrollbar is needed, and the Export card
    /// sits directly under the last row without a large blank gap.
    #[test]
    fn a_tall_window_fits_the_rows_and_keeps_the_card_directly_below() {
        let mut app = app_with_tools();
        app.export_ui.open = true;
        let harness = harness_at(egui::vec2(1280.0, 1440.0), app);
        let metrics = rows_metrics(&harness);
        assert!(
            metrics.content_size.y <= metrics.viewport.height() + 0.5,
            "all rows must fit in a tall window: content {:?}, viewport {:?}",
            metrics.content_size,
            metrics.viewport
        );
        assert!(
            metrics.viewport.height() < 800.0,
            "the rows area must shrink to its content, got {:?}",
            metrics.viewport
        );

        let last = harness.get_by_label("Document properties").rect();
        assert!(
            metrics.viewport.contains_rect(last),
            "the last row {last:?} must be visible in the tall viewport {:?}",
            metrics.viewport
        );
        // The card's own Export button is the last line of the default card.
        let last_line = card_export_rect(&harness);
        assert!(
            metrics.viewport.contains_rect(last_line),
            "the card's last line {last_line:?} must be visible in the tall viewport {:?}",
            metrics.viewport
        );
        assert!(
            metrics.viewport.bottom() - last_line.bottom() <= 16.0,
            "the panel must not leave a large blank gap under the card: {:?} vs {last_line:?}",
            metrics.viewport
        );

        // The card's own top is its "Export" heading, not the format label
        // below it.
        let card = harness
            .get_by_role_and_label(egui::accesskit::Role::Label, "Export")
            .rect();
        assert!(
            card.top() >= last.bottom() - 0.5,
            "the Export card {card:?} must sit below the last row {last:?}"
        );
        assert!(
            card.top() - last.bottom() <= 24.0,
            "the Export card {card:?} must sit directly under the last row {last:?}"
        );
        assert!(
            metrics.panel.contains_rect(card),
            "the Export card {card:?} must be inside the panel {:?}",
            metrics.panel
        );
    }

    /// BUG-092: the Export command must reveal the card even when the card is
    /// already open, the panel was scrolled to the top and then closed. The
    /// reveal must be a one-shot request carried by the command, not only the
    /// card's closed-to-open transition.
    #[test]
    fn export_reveals_the_open_card_after_the_panel_is_reopened() {
        use crate::ui::AppCommand;

        let mut app = app_with_tools();
        app.export_ui.open = true;
        let mut harness = harness_at(egui::vec2(800.0, 600.0), app);
        let metrics = rows_metrics(&harness);
        assert!(
            metrics.content_size.y > metrics.viewport.height() + 0.5,
            "the open card must overflow the viewport"
        );
        scroll_to_top(&mut harness, metrics.viewport);
        let combo_before = export_combo_rect(&harness);
        assert!(
            !metrics.viewport.contains_rect(combo_before),
            "the picker must start below the fold: {combo_before:?} vs {:?}",
            metrics.viewport
        );

        // Close the Tools panel the way the panel toggle does. The card stays
        // open in its state, which is exactly the reported path.
        harness.state_mut().tools_open = false;
        harness.run_steps(2);

        // Press Export again. Only the command's one-shot reveal can bring the
        // already-open card back into view.
        let ctx = harness.ctx.clone();
        harness.state_mut().dispatch(AppCommand::Export, Some(&ctx));
        harness.run_steps(3);

        let metrics = rows_metrics(&harness);
        // BUG-098: the picker can be inside the viewport while the card's top
        // (its "Export" heading) is still above the fold. The reveal must bring
        // the card's top back, not only the picker.
        let card = harness
            .get_by_role_and_label(egui::accesskit::Role::Label, "Export")
            .rect();
        assert!(
            card.top() >= metrics.viewport.top() - 1.0 && card.top() <= metrics.viewport.bottom(),
            "Export must reveal the open card's top: {card:?} vs {:?}",
            metrics.viewport
        );
        let combo = export_combo_rect(&harness);
        assert!(
            metrics.viewport.contains_rect(combo),
            "Export must reveal the open card's format picker: {combo:?} vs {:?}",
            metrics.viewport
        );
    }

    /// BUG-092: re-clicking Export with the panel open and the card scrolled
    /// away reveals it once. Later frames must not pull it back and fight the
    /// wheel.
    #[test]
    fn export_reveal_while_open_is_one_shot_and_does_not_fight_the_wheel() {
        use crate::ui::AppCommand;

        let mut app = app_with_tools();
        app.export_ui.open = true;
        let mut harness = harness_at(egui::vec2(800.0, 600.0), app);
        let metrics = rows_metrics(&harness);
        scroll_to_top(&mut harness, metrics.viewport);

        let ctx = harness.ctx.clone();
        harness.state_mut().dispatch(AppCommand::Export, Some(&ctx));
        harness.run_steps(3);
        let revealed = rows_metrics(&harness);
        let revealed_combo = export_combo_rect(&harness);
        assert!(
            revealed.viewport.contains_rect(revealed_combo),
            "the re-click reveal must put the picker inside the viewport first: {revealed_combo:?} \
             vs {:?}",
            revealed.viewport
        );

        // The reveal is one request, not an animation that keeps moving the
        // card for later frames.
        harness.run_steps(8);
        let settled = export_combo_rect(&harness);
        assert!(
            (settled.top() - revealed_combo.top()).abs() <= 0.5,
            "the reveal must settle at once: {revealed_combo:?} -> {settled:?}"
        );

        let mut steps = 0;
        while revealed.viewport.contains_rect(export_combo_rect(&harness)) && steps < 200 {
            wheel(&mut harness, revealed.viewport.center(), -1.0);
            harness.run_steps(1);
            steps += 1;
        }
        // One wheel step may still be settling; let the scroll position rest
        // before recording where the user left the card.
        harness.run_steps(2);
        let left = export_combo_rect(&harness);
        assert!(
            !revealed.viewport.contains_rect(left),
            "the user must be able to wheel the card away: {left:?} still inside {:?}",
            revealed.viewport
        );

        // No input: the one-shot reveal must not fire again.
        harness.run_steps(8);
        let after = export_combo_rect(&harness);
        assert!(
            (after.top() - left.top()).abs() <= 0.5,
            "the reveal must not fight the wheel: {left:?} -> {after:?}"
        );
    }

    /// BUG-098: a reveal queued before presentation starts must not fire on the
    /// first panel open after the presentation. `apply_launch_presentation`
    /// hides the panel and returns before `frame_ui`, so it must drop the
    /// request itself.
    #[test]
    fn a_pending_reveal_is_cleared_when_presentation_starts() {
        use crate::ui::AppCommand;

        let mut app = app_with_tools();
        app.export_ui.open = true;
        let mut harness = harness_at(egui::vec2(800.0, 600.0), app);
        let metrics = rows_metrics(&harness);
        scroll_to_top(&mut harness, metrics.viewport);
        let before = export_combo_rect(&harness);
        assert!(
            !metrics.viewport.contains_rect(before),
            "the picker must start below the fold: {before:?} vs {:?}",
            metrics.viewport
        );

        // Queue a reveal, then start presentation before the panel can draw.
        let ctx = harness.ctx.clone();
        harness.state_mut().dispatch(AppCommand::Export, Some(&ctx));
        assert!(
            harness.state().export_ui.reveal,
            "the command queues a reveal"
        );
        harness.state_mut().apply_launch_presentation(true);
        assert!(
            !harness.state().export_ui.reveal,
            "starting presentation must clear the pending reveal"
        );

        harness.state_mut().exit_presentation(&ctx);
        // Presentation leaves the panel closed; open it again and draw.
        harness.state_mut().tools_open = true;
        harness.run_steps(3);

        let metrics = rows_metrics(&harness);
        let after = export_combo_rect(&harness);
        assert!(
            !metrics.viewport.contains_rect(after),
            "no reveal may fire on the first panel open after presentation: {after:?} vs {:?}",
            metrics.viewport
        );
    }

    /// BUG-098: a reveal queued just before the Tools panel closes must not fire
    /// on the next open. `toggle_tools` clears it at the close.
    #[test]
    fn a_pending_reveal_is_cleared_when_the_tools_panel_closes() {
        use crate::ui::AppCommand;

        let mut app = app_with_tools();
        app.export_ui.open = true;
        let mut harness = harness_at(egui::vec2(800.0, 600.0), app);
        let metrics = rows_metrics(&harness);
        scroll_to_top(&mut harness, metrics.viewport);
        let before = export_combo_rect(&harness);
        assert!(
            !metrics.viewport.contains_rect(before),
            "the picker must start below the fold: {before:?} vs {:?}",
            metrics.viewport
        );

        let ctx = harness.ctx.clone();
        harness.state_mut().dispatch(AppCommand::Export, Some(&ctx));
        assert!(
            harness.state().export_ui.reveal,
            "the command queues a reveal"
        );
        harness.state_mut().toggle_tools();
        assert!(!harness.state().tools_open, "the panel closes");
        assert!(
            !harness.state().export_ui.reveal,
            "closing the panel must clear the pending reveal"
        );

        harness.state_mut().toggle_tools();
        harness.run_steps(3);
        let metrics = rows_metrics(&harness);
        let after = export_combo_rect(&harness);
        assert!(
            !metrics.viewport.contains_rect(after),
            "no reveal may fire on the next open after a close: {after:?} vs {:?}",
            metrics.viewport
        );
    }

    /// Offscreen pictures for this task.
    ///
    /// This mirrors the software rasterizer in `shell/shots.rs`. That tool
    /// fixes a window size per screen name, has no tall screen, and its module
    /// is owned by another task, so this test keeps a local copy. It is
    /// test-only, uses no window and no pointer input.
    #[cfg(feature = "pdfium")]
    mod pictures {
        use crate::settings::ThemePreference;
        use crate::ui::PdfxiApp;
        use crate::ui::shell::export_card::ExportChoice;
        use egui::{Color32, ColorImage, TextureId, pos2, vec2};
        use std::collections::HashMap;
        use std::path::{Path, PathBuf};

        /// Physical pixels per UI point, matching the review desktop.
        const SCALE: f32 = 1.5;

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

        /// Run the real frame until it settles and draw it. With
        /// `scroll_to_end`, wheel events over the Tools panel run after the
        /// first frames so the picture shows the card's last line.
        fn draw(app: &mut PdfxiApp, size: egui::Vec2, scroll_to_end: bool) -> Frame {
            let ctx = egui::Context::default();
            let mut textures = HashMap::new();
            let mut output = None;
            for step in 0..20 {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
                    time: Some(f64::from(step) * 0.5),
                    focused: true,
                    ..Default::default()
                };
                if scroll_to_end && step >= 4 {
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

        fn with_document() -> PdfxiApp {
            let mut app = PdfxiApp::new();
            let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
            app.open_document(&fixture);
            app
        }

        /// Write both themes for one window size, optionally with the worst-case
        /// Export card open (long wrapped error and long last-export path).
        fn write_pictures(size: egui::Vec2, suffix: &str, export: bool, scroll: bool) {
            let Some(dir) = std::env::var_os("PDFXI_TOOLS_SHOTS")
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
                let mut app = with_document();
                app.tools_open = true;
                if export {
                    app.export_ui.open = true;
                    app.export_ui.format = ExportChoice::Jpeg;
                    app.export_ui.error = Some(super::LONG_ERROR.to_owned());
                    app.export_ui.last_path = Some(PathBuf::from(super::LONG_EXPORT_PATH));
                }
                app.set_theme_for_picture(theme);
                let frame = draw(&mut app, size, scroll);
                write_bmp(&dir.join(format!("{name}-{suffix}.bmp")), &frame);
            }
        }

        /// 800x600 scrolled to the card's last line with the long error.
        #[test]
        fn tools_panel_800x600_card_review_pictures() {
            write_pictures(vec2(800.0, 600.0), "800x600-card-scrolled", true, true);
        }

        /// 800x400 minimum window, no card: at least three rows.
        #[test]
        fn tools_panel_800x400_minimum_review_pictures() {
            write_pictures(vec2(800.0, 400.0), "800x400-minimum", false, false);
        }

        /// 1280x800 with the worst-case card open.
        #[test]
        fn tools_panel_1280x800_card_review_pictures() {
            write_pictures(vec2(1280.0, 800.0), "1280x800-card", true, true);
        }
    }
}
