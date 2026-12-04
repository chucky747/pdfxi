//! The in-document find bar.

use crate::ui::{AppCommand, PdfxiApp};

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
    pub(crate) fn find_ui(&mut self, ui: &mut egui::Ui) {
        #[cfg(test)]
        {
            self.find_bar_rect = Some(ui.max_rect());
        }
        ui.horizontal_centered(|ui| {
            // `scripts/ui-smoke.ps1` waits for this exact text.
            ui.label("Find:");
            let response =
                ui.add(super::widgets::text_box(&mut self.find_query).desired_width(260.0));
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
            if ui.checkbox(&mut self.find_case, "Match case").changed() {
                self.dispatch(
                    AppCommand::SetFindOptions {
                        case_sensitive: self.find_case,
                        whole_word: self.find_word,
                    },
                    Some(ui.ctx()),
                );
            }
            if ui.checkbox(&mut self.find_word, "Whole word").changed() {
                self.dispatch(
                    AppCommand::SetFindOptions {
                        case_sensitive: self.find_case,
                        whole_word: self.find_word,
                    },
                    Some(ui.ctx()),
                );
            }
            if ui.button("Previous").clicked() {
                self.dispatch(AppCommand::FindPrevious, Some(ui.ctx()));
            }
            if ui.button("Next").clicked() {
                self.dispatch(AppCommand::FindNext, Some(ui.ctx()));
            }
            ui.label(self.find.match_summary());
            let close = ui.button("Close");
            // Several windows and the tab strip also offer a "Close", so the
            // find bar's one names itself for assistive technology.
            close.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Close find")
            });
            if close.clicked() {
                self.dispatch(AppCommand::CloseFind, Some(ui.ctx()));
            }
        });
    }
}
