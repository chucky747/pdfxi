//! Redact and sanitize card (O-06 / A-30 redact half).
//!
//! Redaction applies the current text selection as real content removal on a
//! cloned session document, verifies the saved bytes against the selected
//! secret, writes a full-rewrite `<stem>-redacted.pdf` beside the source (never
//! over it), and opens the result. Sanitization uses the security crate's
//! verified full rewrite and reports the removed categories.

use std::path::{Path, PathBuf};

use pdfxi_edit::Rect;
use pdfxi_edit::redact_document::{
    PageLetters, RedactionMark, RedactionReport, RedactionRequest, Survivor, SurvivorKind,
    apply_redaction, verify_redaction,
};
use pdfxi_security::sanitize_verified::{
    SanitizeCategory, SanitizeRequest, sanitize_document_full,
};

use crate::design::typography::TypeRole;
use crate::design::{ButtonKind, Palette};
use crate::selection::SelectedLetters;
use crate::ui::PdfxiApp;
use crate::ui::shell::widgets::shell_button_named;

/// State of the Redact and sanitize window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RedactUiState {
    /// Whether the window is visible.
    pub(crate) open: bool,
    /// Keep images instead of redacting intersecting pixels.
    pub(crate) keep_images: bool,
    /// Remove annotations that intersect a mark.
    pub(crate) remove_annotations: bool,
    /// Remove links that intersect a mark.
    pub(crate) remove_links: bool,
    /// Remove form fields that intersect a mark.
    pub(crate) remove_form_fields: bool,
    /// Remove `/Info` metadata during redaction.
    pub(crate) remove_metadata: bool,
    /// Typed error from the last operation.
    pub(crate) error: Option<String>,
    /// Status line for the card.
    pub(crate) result: Option<String>,
    /// Verification summary of the last redaction.
    pub(crate) verified: Option<String>,
    /// Scroll the messages of the last action into view once.
    pub(crate) reveal: bool,
}

impl Default for RedactUiState {
    fn default() -> Self {
        let defaults = RedactionRequest::default();
        Self {
            open: false,
            keep_images: defaults.keep_images,
            remove_annotations: defaults.remove_annotations,
            remove_links: defaults.remove_links,
            remove_form_fields: defaults.remove_form_fields,
            remove_metadata: defaults.remove_metadata,
            error: None,
            result: None,
            verified: None,
            reveal: false,
        }
    }
}

/// Why a copy that still holds the selected text was not written.
///
/// The text itself is never repeated: this message is also shown in the status
/// line and written to the app log.
fn refused_copy_message(survivors: &[Survivor]) -> String {
    let mut pages = std::collections::BTreeSet::new();
    let mut places: Vec<String> = Vec::new();
    let mut other = std::collections::BTreeSet::new();
    for survivor in survivors {
        match (survivor.kind, survivor.page) {
            (SurvivorKind::ExtractedText, Some(page)) => {
                pages.insert(page + 1);
            }
            (SurvivorKind::ExtractedText, None) => {
                other.insert("in a bookmark");
            }
            (SurvivorKind::Annotation, _) => {
                other.insert("under a comment or link");
            }
            (SurvivorKind::FormField, _) => {
                other.insert("in a form field");
            }
            (SurvivorKind::HiddenText, _) => {
                other.insert("in hidden text for screen readers");
            }
            (SurvivorKind::UnreadableStream, _) => {
                other.insert("possibly in a part of the file that cannot be read");
            }
            (SurvivorKind::RawStream, _) => {}
        }
    }
    if !pages.is_empty() {
        let shown: Vec<String> = pages.iter().take(5).map(usize::to_string).collect();
        let more = if pages.len() > 5 { " and more" } else { "" };
        let word = if pages.len() == 1 { "page" } else { "pages" };
        places.push(format!("on {word} {}{more}", shown.join(", ")));
    }
    places.extend(other.into_iter().map(str::to_owned));
    if places.is_empty() {
        places.push("in the data of the file".to_owned());
    }
    format!(
        "The same text is still in this document ({}), so the copy would not be clean. No file \
         was written. If it is a common word, select more of the text around it.",
        places.join(", ")
    )
}

/// Refuse a redacted copy that still has text where the words were selected.
///
/// The search for the selected words can be fooled by a different line break or
/// letter code. This check asks about the place instead, with the same PDF
/// engine that drew the page and found the selection (BUG-225).
fn check_marked_areas(
    bytes: &[u8],
    pages: &[usize],
    report: &RedactionReport,
) -> Result<(), String> {
    for page in pages {
        if !report.removed_runs.iter().any(|run| run.page == *page) {
            return Err(format!(
                "The selected words could not be removed from page {}. No file was written.",
                page + 1
            ));
        }
    }
    #[cfg(feature = "pdfium")]
    {
        let renderer =
            pdfxi_render::PdfiumRenderer::from_bytes(bytes.to_vec()).map_err(|error| {
                format!("The copy could not be checked: {error}. No file was written.")
            })?;
        for page in pages {
            let areas: Vec<[f32; 4]> = report
                .marks
                .iter()
                .filter(|mark| mark.page == *page)
                .map(|mark| {
                    [
                        mark.rect.x0(),
                        mark.rect.y0(),
                        mark.rect.x1(),
                        mark.rect.y1(),
                    ]
                })
                .collect();
            let left = renderer.text_inside(*page, &areas).map_err(|error| {
                format!("The copy could not be checked: {error}. No file was written.")
            })?;
            if !left.is_empty() {
                return Err(format!(
                    "Page {} still has {} character(s) where the words were selected. No file \
                     was written.",
                    page + 1,
                    left.chars().count()
                ));
            }
        }
    }
    #[cfg(not(feature = "pdfium"))]
    let _ = bytes;
    Ok(())
}

/// Compare the copy with the original letter by letter, and count the other
/// letters that went with the selected ones.
///
/// Both are read with the engine that found the selection. Every letter of the
/// copy has to be one that was not selected, at its own place. A selected
/// letter that is left, or any letter that moved, means that this file places
/// its letters in a way the redaction did not follow, so nothing is written.
fn check_letters(
    bytes: &[u8],
    letters: &[SelectedLetters],
    places: &[PageLetters],
) -> Result<usize, String> {
    let mut lost = 0usize;
    #[cfg(feature = "pdfium")]
    if !letters.is_empty() {
        let visible = |(char, _): &&(char, [f32; 2])| !char.is_whitespace();
        if !letters
            .iter()
            .any(|found| found.selected.iter().any(|item| visible(&item)))
        {
            return Err("The selected words could not be located. No file was written.".into());
        }
        // The engine reports a hyphen at the end of a line in its own way.
        let same = |char: char| match char {
            '\u{2}' | '\u{ad}' | '\u{fffe}' => '-',
            other => other,
        };
        let unchecked =
            |error: String| format!("The copy could not be checked: {error}. No file was written.");
        let renderer = pdfxi_render::PdfiumRenderer::from_bytes(bytes.to_vec())
            .map_err(|error| unchecked(error.to_string()))?;
        for (found, places) in letters.iter().zip(places) {
            // The engine cuts letter widths to whole units, a small step for
            // each removed letter.
            let step = found.extent * 0.002 * found.selected.len() as f32;
            let reach = 0.1 + step.min(found.extent * 0.1);
            let mut expected: Vec<(char, [f32; 2])> = found
                .kept
                .iter()
                .filter(visible)
                .filter(|(_, [x, y])| {
                    let stays = !places.takes(f64::from(*x), f64::from(*y));
                    lost += usize::from(!stays);
                    stays
                })
                .copied()
                .collect();
            let copy = renderer
                .letter_origins(found.page)
                .map_err(|error| unchecked(error.to_string()))?;
            for (char, [x, y]) in copy {
                let near = expected
                    .iter()
                    .enumerate()
                    .filter(|(_, (other, _))| same(*other) == same(char))
                    .map(|(index, (_, [at_x, at_y]))| (index, (at_x - x).hypot(at_y - y)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .filter(|(_, distance)| *distance <= reach);
                let Some((index, _)) = near else {
                    return Err(format!(
                        "Page {} stores its text in a way that PDFXI cannot redact safely: the \
                         copy did not match the page without the selected words. No file was \
                         written.",
                        found.page + 1
                    ));
                };
                expected.swap_remove(index);
            }
            lost += expected.len();
        }
    }
    #[cfg(not(feature = "pdfium"))]
    let _ = (bytes, letters, places);
    Ok(lost)
}

impl PdfxiApp {
    /// Handle [`AppCommand::Redact`]: explain the missing document or open the
    /// Redact and sanitize window.
    pub(crate) fn handle_redact_command(&mut self) {
        if self.state.active_tab_id().is_none() {
            self.status = "Open a document to redact".to_owned();
            return;
        }
        self.redact.open = true;
        self.redact.error = None;
        self.redact.result = None;
        self.status = "Redact: select text, then redact the selection".to_owned();
    }

    /// Whether the Redact window is open (harness accessor).
    #[must_use]
    pub fn redact_card_open(&self) -> bool {
        self.redact.open
    }

    /// Close the Redact card and drop messages that name the old document.
    ///
    /// The selection is cleared by the canvas reload when the document changes.
    /// The cleanup checkboxes are preferences, not document facts, so they stay
    /// as the user left them; only the per-document result, verification and
    /// error are dropped.
    pub(crate) fn reset_redact_card_for_document_change(&mut self) {
        self.redact.open = false;
        self.redact.error = None;
        self.redact.result = None;
        self.redact.verified = None;
    }

    /// Draw the Redact and sanitize window.
    pub(crate) fn redact_card_ui(&mut self, ctx: &egui::Context) {
        if !self.redact.open {
            return;
        }
        let has_selection = !self.selection_quads().is_empty();
        let mut open = true;
        let mut redact = false;
        let mut sanitize = false;
        let palette = Palette::for_mode(self.theme);

        // BUG-071: bound the card to the page and scroll its body.
        let page = super::widgets::page_card_area(ctx);
        let narrow = page.width() < 240.0;
        let window = egui::Window::new(if narrow {
            "Redact"
        } else {
            "Redact and sanitize"
        })
        .id(egui::Id::new("Redact and sanitize"))
        .open(&mut open)
        .resizable(true)
        .default_pos(page.min)
        .default_width(400.0_f32.min(super::widgets::card_window_width(page)))
        .max_width(super::widgets::card_window_width(page))
        .max_height(page.height())
        .constrain_to(page)
        .show(ctx, |ui| {
            ui.set_max_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            super::widgets::card_scroll(
                "redact-card-body",
                super::widgets::card_body_height(page, 130.0),
            )
            .show(ui, |ui| {
                ui.heading("Redact selection");
                ui.label(
                    egui::RichText::new(
                        "Select the text to remove on the page first. The redacted copy is \
                         written beside the source; the original is never overwritten.",
                    )
                    .font(TypeRole::Caption.font_id_in(ui))
                    .weak(),
                );
                ui.label("Cleanup");
                if super::widgets::shell_checkbox(
                    ui,
                    palette,
                    self.redact.keep_images,
                    "Keep images",
                )
                .clicked()
                {
                    self.redact.keep_images = !self.redact.keep_images;
                }
                let remove_annotations = super::widgets::shell_checkbox(
                    ui,
                    palette,
                    self.redact.remove_annotations,
                    if narrow {
                        "Remove annotations"
                    } else {
                        "Remove intersecting annotations"
                    },
                );
                if remove_annotations.clicked() {
                    self.redact.remove_annotations = !self.redact.remove_annotations;
                }
                if narrow {
                    super::widgets::accessible_name_as(
                        &remove_annotations,
                        egui::WidgetType::Checkbox,
                        "Remove intersecting annotations",
                    );
                }
                let remove_links = super::widgets::shell_checkbox(
                    ui,
                    palette,
                    self.redact.remove_links,
                    if narrow {
                        "Remove links"
                    } else {
                        "Remove intersecting links"
                    },
                );
                if remove_links.clicked() {
                    self.redact.remove_links = !self.redact.remove_links;
                }
                if narrow {
                    super::widgets::accessible_name_as(
                        &remove_links,
                        egui::WidgetType::Checkbox,
                        "Remove intersecting links",
                    );
                }
                let remove_form_fields = super::widgets::shell_checkbox(
                    ui,
                    palette,
                    self.redact.remove_form_fields,
                    if narrow {
                        "Remove form fields"
                    } else {
                        "Remove intersecting form fields"
                    },
                );
                if remove_form_fields.clicked() {
                    self.redact.remove_form_fields = !self.redact.remove_form_fields;
                }
                if narrow {
                    super::widgets::accessible_name_as(
                        &remove_form_fields,
                        egui::WidgetType::Checkbox,
                        "Remove intersecting form fields",
                    );
                }
                let remove_metadata = super::widgets::shell_checkbox(
                    ui,
                    palette,
                    self.redact.remove_metadata,
                    if narrow {
                        "Remove metadata"
                    } else {
                        "Remove /Info metadata"
                    },
                );
                if remove_metadata.clicked() {
                    self.redact.remove_metadata = !self.redact.remove_metadata;
                }
                if narrow {
                    super::widgets::accessible_name_as(
                        &remove_metadata,
                        egui::WidgetType::Checkbox,
                        "Remove /Info metadata",
                    );
                }

                ui.separator();
                ui.heading("Sanitize");
                ui.label(
                    egui::RichText::new(
                        "Removes metadata, XMP, attachments, JavaScript, optional content \
                         and thumbnails in a verified rewrite.",
                    )
                    .font(TypeRole::Caption.font_id_in(ui))
                    .weak(),
                );
                let messages = ui.scope(|ui| {
                    // Clear of the scroll bar.
                    ui.set_max_width((ui.available_width() - 12.0).max(24.0));
                    if let Some(verified) = &self.redact.verified {
                        ui.label(verified);
                    }
                    if let Some(result) = &self.redact.result {
                        ui.label(result);
                    }
                    if let Some(error) = &self.redact.error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                });
                // BUG-238: the card is often too short to show them.
                if std::mem::take(&mut self.redact.reveal) {
                    messages.response.scroll_to_me(Some(egui::Align::Min));
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let redact_label = if narrow {
                    "Redact"
                } else {
                    "Redact current selection"
                };
                let redact_button = ui
                    .add_enabled_ui(has_selection, |ui| {
                        shell_button_named(
                            ui,
                            palette,
                            redact_label,
                            "Redact current selection",
                            ButtonKind::Main,
                        )
                    })
                    .inner
                    .on_disabled_hover_text(crate::ui::shell::widgets::tooltip_text(
                        ui,
                        "Select text on the page first",
                    ));
                if redact_button.clicked() {
                    redact = true;
                }
                let sanitize_label = if narrow {
                    "Sanitize"
                } else {
                    "Sanitize and save as..."
                };
                if shell_button_named(
                    ui,
                    palette,
                    sanitize_label,
                    "Sanitize and save as...",
                    ButtonKind::Normal,
                )
                .clicked()
                {
                    sanitize = true;
                }
            });
        });
        if narrow && let Some(window) = &window {
            super::widgets::accessible_window_name(&window.response, "Redact and sanitize");
        }

        if redact {
            if let Some(path) = self.redacted_output_path() {
                let _ = self.redact_selection_to_path(&path);
            } else {
                self.no_free_copy_name();
            }
        }
        if sanitize {
            if let Some(path) = self.sanitized_output_path() {
                let _ = self.sanitize_to_path(&path);
            } else {
                self.no_free_copy_name();
            }
        }
        if redact || sanitize {
            self.redact.reveal = true;
            ctx.request_repaint();
        }
        if !self.redact.open {
            return;
        }
        if !open {
            self.redact.open = false;
        }
    }

    fn no_free_copy_name(&mut self) {
        self.redact.verified = None;
        self.redact.result = None;
        self.redact.error = Some("Could not find a free name beside the source PDF.".into());
    }

    /// Prefer `<stem>-redacted.pdf`, never a previous copy.
    pub(crate) fn redacted_output_path(&self) -> Option<PathBuf> {
        self.copy_output_path("-redacted.pdf")
    }

    /// Prefer `<stem>-sanitized.pdf`, never a previous copy.
    pub(crate) fn sanitized_output_path(&self) -> Option<PathBuf> {
        self.copy_output_path("-sanitized.pdf")
    }

    fn copy_output_path(&self, suffix: &str) -> Option<PathBuf> {
        let path = self.active_document_path()?;
        let mut name = path.file_stem()?.to_owned();
        name.push(suffix);
        self.suggest_new_pdf(&path.with_file_name(name))
    }

    fn publish_verified_copy(&mut self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        // Unlike Convert, this card picks a fresh name on each attempt.
        if path.symlink_metadata().is_ok() {
            return Err("Copy name taken. Try again to use a new name.".into());
        }
        self.write_new_pdf(path, bytes)?;
        self.open_verified_copy(path, bytes)
    }

    fn open_verified_copy(&mut self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        // Focusing an existing tab is not proof that it displays the new bytes.
        let opened = self.open_document(path);
        self.redact.open = true;
        if let crate::OpenOutcome::Opened { id } = opened
            && self.state.active_tab_id() == Some(id)
            && self
                .sessions
                .get(&id)
                .is_some_and(|session| session.bytes() == bytes)
        {
            return Ok(());
        }
        Err(format!(
            "Copy saved to {}, but the viewer could not confirm its contents.",
            path.display()
        ))
    }

    /// Redact exactly the selected letters, verify, and write `path`.
    pub(crate) fn redact_selection_to_path(
        &mut self,
        path: &Path,
    ) -> Result<RedactionReport, String> {
        let marks: Vec<(usize, Vec<Rect>)> = self
            .selection
            .covering_areas(&self.text_pages)
            .into_iter()
            .map(|(page, areas)| {
                let rects = areas
                    .into_iter()
                    .filter_map(|area| self.page_local_rect_to_pdf(page, area))
                    .collect();
                (page, rects)
            })
            .collect();
        let letters = self.selection.selected_letters(&self.text_pages);
        let secret = self.selected_text();
        self.redact_marks_to_path(&marks, &letters, &[secret.as_str()], path)
    }

    /// Redact everything `quads` touch. Only tests know rectangles alone.
    #[cfg(test)]
    pub(crate) fn redact_quads_to_path(
        &mut self,
        quads: &[(usize, Vec<Rect>)],
        secrets: &[&str],
        path: &Path,
    ) -> Result<RedactionReport, String> {
        self.redact_marks_to_path(quads, &[], secrets, path)
    }

    /// Redact on a clone, verify with `secrets`, and write `path`.
    ///
    /// An empty mark list is a typed error and writes nothing. The source tab is
    /// untouched; the redacted copy is a full rewrite opened as a new tab.
    fn redact_marks_to_path(
        &mut self,
        quads: &[(usize, Vec<Rect>)],
        letters: &[SelectedLetters],
        secrets: &[&str],
        path: &Path,
    ) -> Result<RedactionReport, String> {
        let result = self.write_redacted(quads, letters, secrets, path);
        match result {
            Ok(report) => {
                self.redact.error = None;
                self.redact.result = Some(format!("Redacted copy saved to {}", path.display()));
                self.status = self
                    .redact
                    .verified
                    .clone()
                    .unwrap_or_else(|| "Redaction complete".to_owned());
                self.notify_real_event(
                    "Selection redacted",
                    &path.file_name().map_or_else(
                        || path.display().to_string(),
                        |name| name.to_string_lossy().into_owned(),
                    ),
                );
                Ok(report)
            }
            Err(error) => {
                self.redact.error = Some(error.clone());
                self.redact.result = None;
                self.redact.verified = None;
                self.fail(format!("Redaction failed: {error}"));
                Err(error)
            }
        }
    }

    /// Apply, verify and write the redacted copy.
    fn write_redacted(
        &mut self,
        quads: &[(usize, Vec<Rect>)],
        letters: &[SelectedLetters],
        secrets: &[&str],
        path: &Path,
    ) -> Result<RedactionReport, String> {
        let marks: Vec<RedactionMark> = quads
            .iter()
            .flat_map(|(page, rects)| {
                rects
                    .iter()
                    .map(move |rect| RedactionMark::new(*page, *rect))
            })
            .collect();
        if marks.is_empty() {
            return Err("Select text to redact".to_owned());
        }
        // A mark list with no words to verify cannot prove anything: the
        // verifier would report a meaningless "clean" result even when the
        // marks were placed somewhere else entirely. Refuse instead.
        if secrets.iter().all(|secret| secret.trim().is_empty()) {
            return Err(
                "The selected words could not be read from the page, so the redaction \
                 cannot be verified. No file was written."
                    .to_owned(),
            );
        }
        // Every mark has to land on the visible page. A mark from a raw PDF
        // rectangle treated as page-local (the pre-T-0453 mapping) falls off a
        // cropped page, and removing nothing while reporting success would be
        // a false clean result.
        for mark in &marks {
            let Some(crop) = self.page_crop_rect(mark.page) else {
                return Err(format!(
                    "Page {} has no readable page box, so the selected words cannot be \
                     located. No file was written.",
                    mark.page + 1
                ));
            };
            if crop
                .intersection(&mark.rect)
                .is_none_or(|overlap| overlap.is_empty())
            {
                return Err(format!(
                    "The selected words could not be located on page {} (the mark lies \
                     outside the visible page). No file was written.",
                    mark.page + 1
                ));
            }
        }
        let Some(id) = self.state.active_tab_id() else {
            return Err("Open a document to redact".to_owned());
        };
        let session = self
            .sessions
            .get(&id)
            .ok_or_else(|| "The document has no open session".to_owned())?;
        if session.decryption_report().is_some() {
            return Err(
                "Redacting a password-protected document is not supported: the redacted copy \
                 would be saved without encryption. Remove protection first and redact the copy."
                    .to_owned(),
            );
        }
        let source = session.document().clone();
        let mut request = RedactionRequest {
            marks,
            letters: letters
                .iter()
                .map(|found| PageLetters {
                    page: found.page,
                    selected: found.selected.iter().map(|(_, origin)| *origin).collect(),
                    kept: found.kept.iter().map(|(_, origin)| *origin).collect(),
                })
                .collect(),
            whole_runs: false,
            keep_images: self.redact.keep_images,
            remove_annotations: self.redact.remove_annotations,
            remove_links: self.redact.remove_links,
            remove_form_fields: self.redact.remove_form_fields,
            remove_metadata: self.redact.remove_metadata,
        };
        // Remove exactly the selected letters. When the copy shows that this
        // file does not allow it, remove the whole pieces of text around them.
        let (candidate, report, bytes, also_removed) = loop {
            let mut candidate = source.clone();
            let report =
                apply_redaction(&mut candidate, &request).map_err(|error| error.to_string())?;
            let bytes = candidate.save().map_err(|error| error.to_string())?;
            match check_letters(&bytes, letters, &request.letters) {
                Ok(also_removed) => break (candidate, report, bytes, also_removed),
                Err(_) if !request.whole_runs => request.whole_runs = true,
                Err(error) => return Err(error),
            }
        };
        let verification =
            verify_redaction(&candidate, secrets, &report).map_err(|error| error.to_string())?;
        if !verification.clean {
            // Fail closed: a file that still contains the removed content must
            // never be written and presented as a finished redaction.
            return Err(refused_copy_message(&verification.survivors));
        }
        let mut pages: Vec<usize> = report.marks.iter().map(|mark| mark.page).collect();
        pages.sort_unstable();
        pages.dedup();
        // Pages with known letters were checked letter by letter.
        let by_area: Vec<usize> = pages
            .iter()
            .copied()
            .filter(|page| !letters.iter().any(|found| found.page == *page))
            .collect();
        check_marked_areas(&bytes, &by_area, &report)?;
        self.publish_verified_copy(path, &bytes)?;

        let mut verified = format!(
            "Redacted {} area(s) on {} page(s); verification: clean",
            report.marks.len(),
            pages.len()
        );
        if also_removed > 0 {
            verified.push_str(&format!(
                ". {also_removed} more letter(s) were removed, because the PDF does not \
                 let them be separated from the selected ones"
            ));
        }
        if !report.other_pages.is_empty() {
            let shown: Vec<String> = report
                .other_pages
                .iter()
                .take(5)
                .map(|page| (page + 1).to_string())
                .collect();
            let more = if report.other_pages.len() > 5 {
                " and more"
            } else {
                ""
            };
            verified.push_str(&format!(
                ". Page(s) {}{more} may have changed too, because they use the same picture or text block",
                shown.join(", ")
            ));
        }
        if report.changed_images > 0 {
            verified.push_str(
                ". A picture under the words was blacked out: look at the copy to check that the \
                 words are fully covered",
            );
        }
        self.redact.verified = Some(verified);
        Ok(report)
    }

    /// Sanitize the active document with all categories and write `path`.
    ///
    /// Returns the number of removed report items.
    pub(crate) fn sanitize_to_path(&mut self, path: &Path) -> Result<usize, String> {
        let result = self.write_sanitized(path);
        match result {
            Ok(removed) => {
                self.redact.error = None;
                self.redact.result = Some(format!("Sanitized copy saved to {}", path.display()));
                self.status = self
                    .redact
                    .result
                    .clone()
                    .unwrap_or_else(|| "Sanitized".to_owned());
                self.notify_real_event(
                    "PDF sanitized",
                    &path.file_name().map_or_else(
                        || path.display().to_string(),
                        |name| name.to_string_lossy().into_owned(),
                    ),
                );
                Ok(removed)
            }
            Err(error) => {
                self.redact.error = Some(error.clone());
                self.redact.result = None;
                self.redact.verified = None;
                self.fail(format!("Sanitize failed: {error}"));
                Err(error)
            }
        }
    }

    /// Run the sanitizer and write its bytes.
    fn write_sanitized(&mut self, path: &Path) -> Result<usize, String> {
        let Some(id) = self.state.active_tab_id() else {
            return Err("Open a document to sanitize".to_owned());
        };
        let session = self
            .sessions
            .get(&id)
            .ok_or_else(|| "The document has no open session".to_owned())?;
        if session.decryption_report().is_some() {
            return Err(
                "Sanitizing a password-protected document is not supported: the sanitized copy \
                 would be saved without encryption. Remove protection first and sanitize the copy."
                    .to_owned(),
            );
        }
        let sanitized = sanitize_document_full(session.document(), &SanitizeRequest::all())
            .map_err(|error| error.to_string())?;
        self.publish_verified_copy(path, sanitized.bytes())?;
        let report = sanitized.report();
        let mut categories: Vec<SanitizeCategory> =
            report.removed.iter().map(|item| item.category()).collect();
        categories.sort_unstable();
        categories.dedup();
        let removed = report.removed.len();
        self.redact.verified = Some(if categories.is_empty() {
            "Sanitized; no selected item was present".to_owned()
        } else {
            format!(
                "Sanitized; removed {} item(s) [{}]",
                removed,
                categories
                    .iter()
                    .map(|category| category.as_id())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        });
        Ok(removed)
    }

    /// Path of the active session document.
    fn active_document_path(&self) -> Option<PathBuf> {
        let id = self.state.active_tab_id()?;
        self.sessions
            .get(&id)
            .and_then(|session| session.path())
            .map(Path::to_path_buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfxi_core::{Document, DocumentInfo};
    use std::sync::atomic::{AtomicU64, Ordering};

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
    }

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/redact-card")
            .join(format!("{}-{unique}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create the redact directory");
        dir
    }

    #[test]
    fn unconfirmed_copy_cannot_receive_a_verification_message() {
        let dir = temp_dir("unconfirmed");
        let path = dir.join("output.pdf");
        let bytes = std::fs::read(fixture()).expect("valid PDF");
        let mut app = PdfxiApp::new();
        assert!(
            app.open_verified_copy(&dir.join("gone.pdf"), &bytes)
                .is_err()
        );

        // A file that really opens as a new tab, but with other contents.
        std::fs::write(&path, &bytes).expect("file at the saved name");
        let before = app.state.active_tab_id();
        assert!(app.open_verified_copy(&path, b"different bytes").is_err());
        let opened = app.state.active_tab_id().expect("a new tab");
        assert_ne!(Some(opened), before, "this case must not merely focus");
        assert_eq!(app.sessions[&opened].bytes(), bytes);

        // Matching bytes alone are not enough if the viewer just focused a tab.
        assert!(app.open_verified_copy(&path, &bytes).is_err());
        assert_eq!(app.state.active_tab_id(), Some(opened));
        drop(app);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// A failure must not leave an earlier success message on the card.
    #[test]
    fn a_failure_clears_the_earlier_verification() {
        let dir = temp_dir("stale-summary");
        let taken = dir.join("taken.pdf");
        std::fs::write(&taken, b"earlier").expect("occupied name");
        let mut app = PdfxiApp::new();
        app.open_document(&fixture());
        for (attempt, redact) in [("a.pdf", true), ("b.pdf", false)] {
            app.sanitize_to_path(&dir.join(attempt)).expect("success");
            assert!(app.redact.verified.is_some() && app.redact.result.is_some());
            if redact {
                app.redact_quads_to_path(&[], &[], &taken)
                    .expect_err("nothing selected");
            } else {
                app.sanitize_to_path(&taken).expect_err("name taken");
            }
            assert_eq!(app.redact.verified, None, "{attempt}");
            assert_eq!(app.redact.result, None, "{attempt}");
            assert!(app.redact.error.is_some());
        }
        assert_eq!(std::fs::read(&taken).expect("kept"), b"earlier");
        drop(app);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn redacting_the_whole_page_removes_the_secret_text() {
        let dir = temp_dir("redact");
        let output = dir.join("redacted.pdf");
        let mut app = PdfxiApp::new();
        app.open_document(&fixture());
        let id = app.state.active_tab_id().expect("the fixture opens");
        let document = app.sessions.get(&id).expect("session").document();
        let text = document.page_text(0).expect("page text");
        // Pick the longest page word; short header words such as "PDFXI" also
        // occur in metadata/XMP, where the verifier would honestly report a
        // survivor even though the page text is gone.
        let secret = text
            .split_whitespace()
            .map(|word| word.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
            .filter(|word| word.len() >= 6)
            .max_by_key(|word| word.len())
            .expect("a distinctive page word")
            .to_owned();
        let page = document.page(0).expect("page 0");
        let rect = Rect::new(0.0, 0.0, page.width() as f32, page.height() as f32)
            .expect("a full-page rect");

        let report = app
            .redact_quads_to_path(&[(0, vec![rect])], &[secret.as_str()], &output)
            .expect("redact the page");
        assert_eq!(report.marks.len(), 1);
        assert!(
            app.redact
                .verified
                .as_deref()
                .is_some_and(|summary| summary.contains("verification: clean")),
            "unexpected verification: {:?}",
            app.redact.verified
        );
        assert!(output.is_file());

        let bytes = std::fs::read(&output).expect("read the redacted file");
        let reopened = Document::from_bytes(bytes).expect("reopen the redacted file");
        assert_eq!(reopened.page_count().expect("page count"), 2);
        let redacted_text = reopened.page_text(0).expect("redacted page text");
        assert!(
            !redacted_text.contains(&secret),
            "the secret survived redaction: {secret:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-225: the check looks at the place, not only for the words.
    #[test]
    #[cfg(feature = "pdfium")]
    fn a_copy_with_text_left_in_the_marked_area_is_refused() {
        let bytes = cropped_probe_bytes();
        let mut document = Document::from_bytes(bytes.clone()).expect("the page parses");
        let words = Rect::new(70.0, 715.0, 600.0, 740.0).expect("a mark");
        let request = RedactionRequest {
            marks: vec![RedactionMark::new(0, words)],
            ..RedactionRequest::default()
        };
        let report = apply_redaction(&mut document, &request).expect("redaction runs");
        let error = check_marked_areas(&bytes, &[0], &report)
            .expect_err("the untouched page still shows the words");
        assert!(error.contains("still has 16 character(s)"), "{error}");
        let clean = document.save().expect("it saves");
        check_marked_areas(&clean, &[0], &report).expect("the words are gone");

        let mut nothing = report.clone();
        nothing.removed_runs.clear();
        let error = check_marked_areas(&clean, &[0], &nothing).expect_err("nothing was removed");
        assert!(error.contains("could not be removed"), "{error}");
    }

    #[test]
    fn empty_selection_is_typed_and_writes_nothing() {
        let dir = temp_dir("empty");
        let output = dir.join("empty-redacted.pdf");
        let mut app = PdfxiApp::new();
        app.open_document(&fixture());
        let error = app
            .redact_quads_to_path(&[], &[], &output)
            .expect_err("an empty mark list must fail");
        assert_eq!(error, "Select text to redact");
        assert!(!output.exists());
        assert!(app.status().starts_with("Redaction failed:"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_verification_writes_no_file() {
        let dir = temp_dir("survivor");
        let output = dir.join("must-not-exist.pdf");
        let mut app = PdfxiApp::new();
        app.open_document(&fixture());
        let id = app.state.active_tab_id().expect("the fixture opens");
        let document = app.sessions.get(&id).expect("session").document();
        let secret = document
            .page_text(0)
            .expect("page text")
            .split_whitespace()
            .map(|word| word.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
            .filter(|word| word.len() >= 6)
            .max_by_key(|word| word.len())
            .expect("a distinctive page word")
            .to_owned();
        // A tiny mark in an empty corner removes nothing, so the verifier must
        // still find the secret and the card must refuse to write a file.
        let corner = Rect::new(0.0, 0.0, 2.0, 2.0).expect("a tiny rect");
        let error = app
            .redact_quads_to_path(&[(0, vec![corner])], &[secret.as_str()], &output)
            .expect_err("a surviving secret must fail closed");
        assert!(
            error.contains("No file was written"),
            "unexpected error: {error}"
        );
        assert!(!output.exists(), "a failed redaction must not write output");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitizing_removes_info_metadata_and_keeps_the_pages() {
        let dir = temp_dir("sanitize");
        let input = dir.join("with-title.pdf");
        let output = dir.join("sanitized.pdf");
        let source = std::fs::read(fixture()).expect("fixture bytes");
        let mut document = Document::from_bytes(source).expect("fixture parses");
        document
            .set_info(&DocumentInfo {
                title: Some("Confidential Title".to_owned()),
                author: Some("Confidential Author".to_owned()),
                ..DocumentInfo::default()
            })
            .expect("write Info");
        std::fs::write(&input, document.save().expect("save")).expect("write the input");

        let mut app = PdfxiApp::new();
        app.open_document(&input);
        let removed = app.sanitize_to_path(&output).expect("sanitize");
        assert!(
            removed >= 2,
            "two Info fields should be removed, got {removed}"
        );
        assert!(
            app.redact
                .verified
                .as_deref()
                .is_some_and(|summary| summary.contains("document_info")),
            "unexpected sanitize summary: {:?}",
            app.redact.verified
        );

        let bytes = std::fs::read(&output).expect("read the sanitized file");
        let reopened = Document::from_bytes(bytes).expect("reopen sanitized");
        assert_eq!(reopened.page_count().expect("page count"), 2);
        let info = reopened.info().expect("Info read").unwrap_or_default();
        assert_eq!(info.title, None, "the Title survived sanitization");
        assert_eq!(info.author, None, "the Author survived sanitization");
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// A minimal one-page PDF whose visible CropBox is inset from its MediaBox
    /// and whose font carries `/Widths`.
    ///
    /// The committed `authoring-page-boxes.pdf` proves absolute PDF user space,
    /// but it declares no `/Widths`; `pdfxi_edit`'s glyph analysis then advances
    /// zero points per glyph, so no mark can intersect a text run and the
    /// redaction library cannot remove that page's words. This fixture keeps the
    /// same CropBox geometry and adds widths so the app's mapping is what the
    /// test measures.
    #[cfg(feature = "pdfium")]
    fn cropped_probe_bytes() -> Vec<u8> {
        probe_with_text("BT /F1 18 Tf 72 720 Td (All five page boxes) Tj ET")
    }

    #[cfg(feature = "pdfium")]
    fn probe_with_text(content: &str) -> Vec<u8> {
        let widths = vec!["600"; 95].join(" ");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /CropBox [10 10 602 782] /Resources << /Font << /F1 5 0 R >> >> \
             /Contents 4 0 R >>"
                .to_owned(),
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
            format!(
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
                 /FirstChar 32 /LastChar 126 /Widths [{widths}] >>"
            ),
        ];
        let mut out = String::from("%PDF-1.4\n%PDFXI cropped redaction probe\n");
        let mut offsets = Vec::new();
        for (index, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{}\nendobj\n", index + 1, body));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
        out.push_str("0000000000 65535 f \n");
        for offset in offsets {
            out.push_str(&format!("{offset:010} 00000 n \n"));
        }
        out.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        ));
        out.into_bytes()
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn verified_copy_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_COPY_SHOTS").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for width in [1200, 640] {
                for state in ["redacted", "sanitized", "occupied"] {
                    let dir = temp_dir("copy-pictures");
                    let source = dir.join("report.pdf");
                    std::fs::write(
                        &source,
                        probe_with_text("BT /F1 18 Tf 72 720 Td (Amber) Tj ET"),
                    )
                    .expect("fixture");
                    let mut app = PdfxiApp::new();
                    app.set_theme_for_picture(theme);
                    app.open_document(&source);
                    app.handle_redact_command();
                    let existing = dir.join(if state == "redacted" {
                        "report-redacted.pdf"
                    } else {
                        "report-sanitized.pdf"
                    });
                    std::fs::write(&existing, b"existing copy").expect("prior");
                    match state {
                        "occupied" => {
                            // The error must replace this earlier success.
                            let first = app.sanitized_output_path().expect("available");
                            app.sanitize_to_path(&first).expect("sanitize");
                            app.sanitize_to_path(&existing).expect_err("occupied");
                        }
                        "redacted" => {
                            let output = app.redacted_output_path().expect("available");
                            let mark = Rect::new(40.0, 700.0, 300.0, 760.0).expect("mark");
                            app.redact_quads_to_path(&[(0, vec![mark])], &["Amber"], &output)
                                .expect("redact");
                        }
                        _ => {
                            let output = app.sanitized_output_path().expect("available");
                            app.sanitize_to_path(&output).expect("sanitize");
                        }
                    }
                    let prefix = dir.display().to_string();
                    app.status = app.status.replace(&prefix, "Reports");
                    if let Some(result) = &mut app.redact.result {
                        *result = result.replace(&prefix, "Reports");
                    }
                    let frame = draw_with_scale(
                        &mut app,
                        egui::vec2(width as f32, 760.0),
                        Some(egui::pos2(if width == 640 { 484.0 } else { 708.0 }, 230.0)),
                        1.0,
                        &mut |app, ctx| {
                            // Scroll within the card, not the PDF behind it.
                            if ctx.input(|i| i.pointer.hover_pos().is_some()) {
                                ctx.input_mut(|i| i.smooth_scroll_delta.y = -480.0);
                            }
                            app.frame_ui(ctx);
                        },
                    );
                    write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
                    drop(app);
                    std::fs::remove_dir_all(dir).expect("cleanup");
                }
            }
        }
    }

    #[cfg(feature = "pdfium")]
    #[test]
    fn repeated_verified_copies_preserve_dirty_tabs_and_match_disk() {
        let dir = temp_dir("repeat");
        let source = dir.join("source.pdf");
        let bytes = probe_with_text(
            "BT /F1 18 Tf 72 720 Td (Amber) Tj ET\nBT /F1 18 Tf 72 520 Td (Indigo) Tj ET",
        );
        std::fs::write(&source, &bytes).expect("two passages");
        let mut app = PdfxiApp::new();
        app.open_document(&source);
        let original = app.state.active_tab_id().expect("source");
        for sanitize in [false, true] {
            let mut prior: Option<(PathBuf, crate::TabId, Vec<u8>, Vec<u8>)> = None;
            for (y, secret, retained) in [(720.0, "Amber", "Indigo"), (520.0, "Indigo", "Amber")] {
                app.activate_tab(original);
                let output = if sanitize {
                    app.sanitized_output_path()
                } else {
                    app.redacted_output_path()
                }
                .expect("available output");
                let mark = Rect::new(40.0, y - 20.0, 300.0, y + 40.0).expect("mark");
                let mut save = |path: &Path| {
                    if sanitize {
                        app.sanitize_to_path(path).map(|_| ())
                    } else {
                        app.redact_quads_to_path(&[(0, vec![mark])], &[secret], path)
                            .map(|_| ())
                    }
                };
                if let Some((ref path, _, _, _)) = prior {
                    assert_ne!(path, &output);
                    assert!(save(path).is_err());
                }
                save(&output).expect("new copy");
                let id = app.state.active_tab_id().expect("copy tab");
                let disk = std::fs::read(&output).expect("copy");
                assert_eq!(app.sessions[&id].bytes(), disk);
                assert!(app.redact.verified.is_some());
                let text = app.sessions[&id].document().page_text(0).expect("text");
                assert!(text.contains(retained));
                assert_eq!(text.contains(secret), sanitize);
                if let Some((path, tab, saved, edited)) = prior {
                    assert_eq!(std::fs::read(path).expect("first copy"), saved);
                    assert_eq!(app.sessions[&tab].bytes(), edited);
                    assert!(app.state.tab(tab).expect("first tab").is_dirty());
                    prior = None;
                } else {
                    app.set_active_document_title("Unsaved title")
                        .expect("edit");
                    prior = Some((output, id, disk, app.sessions[&id].bytes().to_vec()));
                }
            }
        }
        assert_eq!(std::fs::read(source).expect("original"), bytes);
        drop(app);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    /// T-0453 item 3: on a cropped page the selection must be converted with the
    /// CropBox frame before it becomes a redaction mark. The pre-fix code treated
    /// a page-local span as a PDF rectangle, which on a page with `/CropBox
    /// [10 10 602 782]` marks the bottom of the page instead of the drawn line.
    /// The correct conversion removes the words; the wrong one must never write
    /// a "clean" file.
    #[test]
    #[cfg(feature = "pdfium")]
    fn cropped_page_selection_redacts_the_drawn_words_not_a_raw_rectangle() {
        let dir = temp_dir("cropped");
        let source = dir.join("cropped-source.pdf");
        std::fs::write(&source, cropped_probe_bytes()).expect("write the cropped fixture");
        let mut app = PdfxiApp::new();
        app.open_document(&source);
        assert_eq!(app.text_pages.len(), 1, "the fixture text extracts");
        let chars: usize = app.text_pages[0]
            .spans()
            .iter()
            .map(|span| span.text.chars().count())
            .sum();
        assert!(chars > 0, "the fixture has text");
        app.selection.drag(
            crate::TextAnchor::new(0, 0),
            crate::TextAnchor::new(0, chars),
        );
        let secret = app.selected_text();
        assert!(
            secret.contains("page boxes"),
            "unexpected selection: {secret:?}"
        );

        let quads = app.selection_quads();
        assert_eq!(quads.len(), 1, "one page of quads");
        let correct = quads[0].1[0];
        assert!(
            correct.y0() > 700.0,
            "the converted mark must sit on the drawn line near PDF y=720: {correct:?}"
        );

        // The raw mapping the old code produced: page-local values used as PDF.
        let span = app.text_pages[0]
            .spans()
            .first()
            .expect("the fixture has a span");
        let raw = Rect::new(span.x, span.y, span.x + span.width, span.y + span.height)
            .expect("a raw rect");
        assert!(
            (raw.y1() - correct.y0()).abs() > 500.0,
            "the raw mapping must land far from the drawn line: raw={raw:?} correct={correct:?}"
        );

        let bad = dir.join("bad-redacted.pdf");
        let error = app
            .redact_quads_to_path(&[(0, vec![raw])], &[secret.as_str()], &bad)
            .expect_err("a wrong mapping must not report a clean redaction");
        assert!(!bad.exists(), "a refused redaction must write nothing");
        assert!(
            error.contains("No file was written") || error.contains("could not be located"),
            "unexpected error: {error}"
        );

        // Run the correct conversion last: `redact_quads_to_path` opens the
        // redacted copy as the active tab, so a later check must not inherit it.
        let good = dir.join("good-redacted.pdf");
        app.redact_quads_to_path(&quads, &[secret.as_str()], &good)
            .expect("the correct conversion redacts the words");
        let reopened = Document::from_bytes(std::fs::read(&good).expect("read the redacted file"))
            .expect("reopen the redacted file");
        assert!(
            !reopened
                .page_text(0)
                .expect("redacted page text")
                .contains("page boxes"),
            "the selected words must be gone"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BUG-237: a copy with a selected letter that is left or moved, or with
    /// another letter that moved, is never accepted.
    #[test]
    #[cfg(feature = "pdfium")]
    fn a_copy_must_match_the_page_without_the_selected_letters() {
        let page = |content: &str| crate::ui::widget_tests::turned_page_bytes(content, 0);
        let read = |content: &str| {
            pdfxi_render::PdfiumRenderer::from_bytes(page(content))
                .expect("opens")
                .letter_origins(0)
                .expect("letters")
        };
        let source = read("BT /F1 12 Tf 40 300 Td (AB) Tj 60 0 Td (CD) Tj ET");
        let letters = SelectedLetters {
            page: 0,
            selected: source[..2].to_vec(),
            kept: source[2..].to_vec(),
            extent: 12.0,
        };
        let places = PageLetters {
            page: 0,
            selected: letters.selected.iter().map(|found| found.1).collect(),
            kept: letters.kept.iter().map(|found| found.1).collect(),
        };
        let check = |content: &str| {
            check_letters(
                &page(content),
                std::slice::from_ref(&letters),
                std::slice::from_ref(&places),
            )
        };
        assert_eq!(check("BT /F1 12 Tf 100 300 Td (CD) Tj ET"), Ok(0));
        assert_eq!(check("BT /F1 12 Tf 100 300 Td (C) Tj ET"), Ok(1));
        for wrong in [
            "BT /F1 12 Tf 40 300 Td (AB) Tj 60 0 Td (CD) Tj ET",
            "BT /F1 12 Tf 48 300 Td (B) Tj 52 0 Td (CD) Tj ET",
            // The selected B at the place of the unselected C.
            "BT /F1 12 Tf 100 300 Td (B) Tj 8.67 0 Td (D) Tj ET",
            "BT /F1 12 Tf 103 300 Td (CD) Tj ET",
        ] {
            let error = check(wrong).expect_err(wrong);
            assert!(error.contains("cannot redact safely"), "{error}");
        }
    }

    /// `PDFXI_WORD_SHOTS=<folder>` writes pictures of a selected and a highlighted
    /// word, on an upright and on a turned page (BUG-237).
    #[test]
    #[cfg(feature = "pdfium")]
    fn selected_word_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_WORD_SHOTS").map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("picture folder");
        let dir = crate::test_scratch::folder("bug237-pictures");
        let content = "BT /F1 14 Tf 20 TL 40 300 Td (The gymnast will fly to Willow) Tj T* \
                       (Millimetre WAVY gymnast illicit) Tj ET";
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for rotate in [0, 90] {
                for state in ["selected", "highlighted", "redacted"] {
                    if state == "redacted" && rotate != 0 {
                        continue;
                    }
                    let path = dir.join("Report.pdf");
                    // Only the redacted page has a picture under the words.
                    let picture = if state == "redacted" {
                        "q 100 0 0 20 100 270 cm BI /W 2 /H 1 /BPC 8 /CS /G ID UU EI Q "
                    } else {
                        ""
                    };
                    let drawn = format!("{picture}{content}");
                    std::fs::write(
                        &path,
                        crate::ui::widget_tests::turned_page_bytes(&drawn, rotate),
                    )
                    .expect("fixture");
                    let mut app = PdfxiApp::new();
                    app.set_theme_for_picture(theme);
                    app.open_document(&path);
                    let text: String = app.text_pages[0]
                        .spans()
                        .iter()
                        .map(|span| span.text.as_str())
                        .collect();
                    for word in ["gymnast", "WAVY"] {
                        let start = text[..text.find(word).expect("a word")].chars().count();
                        app.selection.drag(
                            crate::TextAnchor::new(0, start),
                            crate::TextAnchor::new(0, start + word.len()),
                        );
                        if state == "highlighted" {
                            app.highlight_selection();
                        }
                    }
                    // Upright, the card would hide the word.
                    app.redact.open = state == "selected" && rotate == 90;
                    if state == "redacted" {
                        let copy = dir.join(format!("{label}-redacted.pdf"));
                        app.redact_selection_to_path(&copy).expect("redacted");
                    }
                    let size = if state == "redacted" {
                        egui::vec2(1280.0, 1000.0)
                    } else {
                        egui::vec2(1280.0, 800.0)
                    };
                    let frame = draw_with_scale(&mut app, size, None, 1.0, &mut |app, ctx| {
                        app.frame_ui(ctx)
                    });
                    write_bmp(
                        &folder.join(format!("{label}-{rotate}-{state}.bmp")),
                        &frame,
                    );
                }
            }
        }
    }

    /// `PDFXI_REFUSED_SHOTS=<folder>` writes pictures of the card after a word
    /// that also stands elsewhere was refused (BUG-238).
    #[test]
    #[cfg(feature = "pdfium")]
    fn refused_word_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale_frames, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_REFUSED_SHOTS").map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("picture folder");
        let dir = crate::test_scratch::folder("bug238-pictures");
        let path = dir.join("Report.pdf");
        let content =
            "BT /F1 14 Tf 20 TL 40 300 Td (The Zebulon file) Tj T* (Call Zebulon now) Tj ET";
        std::fs::write(
            &path,
            crate::ui::widget_tests::turned_page_bytes(content, 0),
        )
        .expect("fixture");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for (width, height) in [(1280.0, 800.0), (800.0, 512.0)] {
                let mut app = PdfxiApp::new();
                app.set_theme_for_picture(theme);
                app.open_document(&path);
                app.selection
                    .drag(crate::TextAnchor::new(0, 4), crate::TextAnchor::new(0, 11));
                app.redact.open = true;
                app.redact_selection_to_path(&dir.join("copy.pdf"))
                    .expect_err("the word stands there twice");
                app.redact.reveal = true;
                let size = egui::vec2(width, height);
                let frame =
                    draw_with_scale_frames(&mut app, size, None, 1.0, 12, &mut |app, ctx| {
                        app.frame_ui(ctx);
                    });
                write_bmp(&folder.join(format!("{label}-{width}.bmp")), &frame);
            }
        }
    }
}
