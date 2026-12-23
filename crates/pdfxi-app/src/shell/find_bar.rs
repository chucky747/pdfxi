//! The in-document find bar.

use crate::design::{ButtonKind, Icon, Palette, metrics};
use crate::ui::{AppCommand, PdfxiApp};

use super::widgets::{
    shell_button, shell_button_named, shell_checkbox, shell_icon_button, shell_tooltip,
};

/// Bar width from which every control keeps its written label, in points.
const FULL_LABELS_WIDTH: f32 = 900.0;
/// Width of the search box, in points: with room, and at least.
const QUERY_WIDTH: egui::Rangef = egui::Rangef {
    min: 90.0,
    max: 240.0,
};
/// What the other controls and a result like "1 of 26, searching" need in a
/// narrow bar, in points.
const NARROW_CONTROLS_WIDTH: f32 = 500.0;

/// An option of the bar. A narrow bar shows `short`; the tooltip and the
/// accessible name always say `name`.
fn option_box(
    ui: &mut egui::Ui,
    palette: Palette,
    narrow: bool,
    checked: bool,
    name: &str,
    short: &str,
) -> egui::Response {
    if !narrow {
        return shell_checkbox(ui, palette, checked, name);
    }
    let response = shell_checkbox(ui, palette, checked, short);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), checked, name)
    });
    shell_tooltip(response, ui, name)
}

/// A button of the bar: `text`, or `icon` in a narrow bar.
fn bar_button(
    ui: &mut egui::Ui,
    palette: Palette,
    narrow: bool,
    text: &str,
    name: &str,
    icon: Icon,
) -> egui::Response {
    if narrow {
        shell_tooltip(
            shell_icon_button(ui, palette, icon, metrics::CONTROL, name),
            ui,
            name,
        )
    } else if text == name {
        shell_button(ui, palette, text, ButtonKind::Normal)
    } else {
        shell_button_named(ui, palette, text, name, ButtonKind::Normal)
    }
}

/// Select all of `text` in the text edit behind `response`.
///
/// Ctrl+F has to leave the query selected, not merely focused: the reported
/// bug appended the new query to the old one ("orchestralantern"), because the
/// caret sat at the end of the previous search. The character range is stored
/// in the widget's own [`egui::widgets::text_edit::TextEditState`], which the
/// editor loads on its next frame, so the selection survives the frame that
/// requested focus.
fn select_all_text(ctx: &egui::Context, response: &egui::Response, text: &str) {
    let chars = text.chars().count();
    if chars == 0 {
        return;
    }
    let mut state =
        egui::widgets::text_edit::TextEditState::load(ctx, response.id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(chars),
        )));
    state.store(ctx, response.id);
}

impl PdfxiApp {
    /// Render the in-document find bar.
    ///
    /// The query field mirrors into [`crate::FindState`] on change; the two
    /// toggles rebuild the search with new options; Next/Previous navigate with
    /// wrap-around and request a scroll to the current match.
    ///
    /// A narrow window gets a shorter box, short option labels and icons, so
    /// the result and Close stay in view (BUG-208).
    pub(crate) fn find_ui(&mut self, ui: &mut egui::Ui) {
        #[cfg(test)]
        {
            self.find_bar_rect = Some(ui.max_rect());
        }
        let palette = Palette::for_mode(self.theme);
        ui.horizontal_centered(|ui| {
            let room = ui.available_width();
            let narrow = room < FULL_LABELS_WIDTH;
            let query_width = if narrow {
                QUERY_WIDTH.clamp(room - NARROW_CONTROLS_WIDTH)
            } else {
                QUERY_WIDTH.max
            };
            // `scripts/ui-smoke.ps1` waits for this exact text.
            ui.label("Find:");
            let response =
                ui.add(super::widgets::text_box(&mut self.find_query).desired_width(query_width));
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Find text")
            });
            // Ctrl+F opens the bar on a keyboard path: the query field must
            // own the keyboard immediately and select the existing query, so
            // typing replaces it instead of appending to it (BUG-043).
            if std::mem::take(&mut self.find_focus) {
                response.request_focus();
                select_all_text(ui.ctx(), &response, &self.find_query);
            }
            if response.changed() {
                let query = self.find_query.clone();
                self.dispatch(AppCommand::SetFindQuery(query), Some(ui.ctx()));
            }
            // BUG-114: Enter in the focused box advances like Next, and
            // Shift+Enter goes back like Previous. A single-line text edit
            // surrenders focus on Enter, so the press is seen on the
            // `lost_focus` frame (the same pattern the password box and the
            // page-number box use); a press that keeps focus is seen through
            // `has_focus`. Either way the press only counts while this box
            // held the keyboard, so Enter keeps its meaning in every other
            // focused control, and dispatching goes through the same
            // commands the buttons use.
            let enter = (response.lost_focus() || response.has_focus())
                .then(|| {
                    ui.input(|input| crate::ui::keyboard::presses(input, egui::Key::Enter).next())
                })
                .flatten();
            if let Some(modifiers) = enter
                && !self.find_query.is_empty()
                && !modifiers.ctrl
                && !modifiers.command
                && !modifiers.alt
            {
                self.dispatch(
                    if modifiers.shift {
                        AppCommand::FindPrevious
                    } else {
                        AppCommand::FindNext
                    },
                    Some(ui.ctx()),
                );
                // The text edit gave focus up for Enter; take it back so
                // the next Enter can advance again.
                response.request_focus();
            }
            if option_box(ui, palette, narrow, self.find_case, "Match case", "Case").clicked() {
                self.find_case = !self.find_case;
                self.dispatch(
                    AppCommand::SetFindOptions {
                        case_sensitive: self.find_case,
                        whole_word: self.find_word,
                    },
                    Some(ui.ctx()),
                );
            }
            if option_box(ui, palette, narrow, self.find_word, "Whole word", "Word").clicked() {
                self.find_word = !self.find_word;
                self.dispatch(
                    AppCommand::SetFindOptions {
                        case_sensitive: self.find_case,
                        whole_word: self.find_word,
                    },
                    Some(ui.ctx()),
                );
            }
            let previous = Icon::ChevronLeft;
            if bar_button(ui, palette, narrow, "Previous", "Previous", previous).clicked() {
                self.dispatch(AppCommand::FindPrevious, Some(ui.ctx()));
            }
            if bar_button(ui, palette, narrow, "Next", "Next", Icon::ChevronRight).clicked() {
                self.dispatch(AppCommand::FindNext, Some(ui.ctx()));
            }
            // The result gives way to Close; a cut one has its full text in a
            // tooltip.
            let summary = self.find.match_summary();
            ui.scope(|ui| {
                let close = if narrow { metrics::CONTROL } else { 80.0 };
                let rest = ui.available_width() - close - ui.spacing().item_spacing.x;
                ui.set_max_width(rest.max(0.0));
                ui.add(egui::Label::new(summary).truncate());
            });
            // Several windows and the tab strip also offer a "Close", so the
            // find bar's one names itself for assistive technology.
            if bar_button(ui, palette, narrow, "Close", "Close find", Icon::Close).clicked() {
                self.dispatch(AppCommand::CloseFind, Some(ui.ctx()));
            }
        });
    }
}

#[cfg(all(test, feature = "pdfium"))]
mod progress_tests;

#[cfg(all(test, feature = "pdfium"))]
mod tests {
    use super::*;
    use crate::OpenOutcome;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use std::path::PathBuf;

    /// BUG-114: Enter in the focused Find box advances to the next match and
    /// Shift+Enter goes back, exactly like the Next/Previous buttons, and the
    /// box keeps the keyboard so Enter can be pressed repeatedly.
    #[test]
    fn enter_in_the_find_box_advances_and_shift_enter_goes_back() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let mut app = PdfxiApp::new();
        assert!(
            matches!(app.open_document(&path), OpenOutcome::Opened { .. }),
            "precondition: the fixture document opens"
        );
        assert!(
            !app.text_pages.is_empty(),
            "precondition: the fixture's text is extracted"
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1600.0, 1000.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);

        // Open Find on the real keyboard path; the query box takes focus.
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::F);
        harness.run_steps(3);
        assert!(harness.state().is_find_open(), "Ctrl+F opens the find bar");
        let find_box = harness.get_by_label("Find text");
        assert!(
            find_box.accesskit_node().is_focused(),
            "precondition: the Find box owns the keyboard"
        );
        find_box.type_text("the");
        harness.run_steps(3);

        let total = harness.state().find_state().match_count();
        assert!(
            total >= 2,
            "precondition: at least two matches, got {total}"
        );
        assert_eq!(
            harness.state().find_state().match_summary(),
            format!("1 of {total}")
        );
        assert_eq!(harness.state().find_state().current_index(), Some(0));

        // Enter advances like Next.
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert_eq!(
            harness.state().find_state().match_summary(),
            format!("2 of {total}"),
            "Enter in the Find box must advance to the next match"
        );
        assert_eq!(harness.state().find_state().current_index(), Some(1));
        assert_eq!(
            harness.state().find_query,
            "the",
            "Enter must not insert text into the query"
        );
        assert!(
            harness
                .get_by_label("Find text")
                .accesskit_node()
                .is_focused(),
            "the Find box keeps the keyboard after Enter"
        );

        // Enter again advances again.
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert_eq!(
            harness.state().find_state().match_summary(),
            format!("3 of {total}"),
            "a second Enter advances again"
        );

        // Shift+Enter goes back like Previous.
        harness.key_press_modifiers(
            egui::Modifiers {
                shift: true,
                ..egui::Modifiers::NONE
            },
            egui::Key::Enter,
        );
        harness.run_steps(3);
        assert_eq!(
            harness.state().find_state().match_summary(),
            format!("2 of {total}"),
            "Shift+Enter in the Find box must go to the previous match"
        );
        assert_eq!(harness.state().find_state().current_index(), Some(1));
        assert!(
            harness
                .get_by_label("Find text")
                .accesskit_node()
                .is_focused(),
            "the Find box keeps the keyboard after Shift+Enter"
        );
    }
}
