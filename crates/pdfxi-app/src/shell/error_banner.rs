//! The dismissible error banner: one plain sentence, details, copy, dismiss.
//!
//! The banner is the single place an action-level failure is shown. It never
//! repeats a raw error string: [`UserError`] maps the failure to a plain
//! sentence and keeps the sanitized technical text behind **Details**. Every
//! control is an [`AppCommand`], so the no-dead-controls gate covers the banner
//! and a screen reader gets a named control.
//!
//! # Diagnose with AI
//!
//! The first action in the row below the summary is **Diagnose** (AccessKit
//! name "Diagnose with AI"). It reads [`PdfxiApp::error_banner_error`] for the
//! typed kind, area, summary and structured details and opens the preview in
//! `shell::diagnose`; nothing is sent until the person presses Send.

use super::user_error::{ErrorKind, UserError};
use crate::design::{Palette, metrics};
use crate::ui::{AppCommand, PdfxiApp};

/// Largest height the expanded technical text may take before it scrolls.
///
/// The banner must never fill the window: at 800x400 a 500-character detail
/// line would otherwise hide the document. The text scrolls inside this cap.
const MAX_DETAILS_HEIGHT: f32 = 160.0;

/// Vertical padding inside the banner.
const BANNER_PADDING: f32 = 8.0;

/// Width reserved for each banner action, so long translations do not jitter.
const ACTION_WIDTH: f32 = 96.0;

/// Narrowest an action may become when the row has to fit a small window.
const MIN_ACTION_WIDTH: f32 = 64.0;

/// The banner surface (DESIGN.md 6.10): `accent_soft` fill, a danger left rule
/// painted by the caller and the 14 pt inset the action row is measured against.
fn banner_frame(palette: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.accent_soft)
        .inner_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 0,
            bottom: 0,
        })
}

/// Buttons in the action row: Diagnose, Details, Copy, Dismiss.
///
/// At a 400-point window the fourth action gets about 87 points, which fits the
/// visible label **Diagnose** but not the full phrase "Diagnose with AI"; the
/// short visible label is used and the full phrase is the AccessKit name. The
/// rendered four-action test covers that layout.
const BANNER_ACTION_COUNT: usize = 4;

/// The width the action row wants for `count` buttons.
fn action_row_width(count: usize, spacing: f32) -> f32 {
    let count = count.max(1) as f32;
    count * ACTION_WIDTH + (count - 1.0) * spacing
}

/// The width one action gets in `available` points.
///
/// Three buttons keep their full width. A fourth at a narrow 400-point window
/// and 2.0 scale shrinks just enough to stay inside the row instead of running
/// past the panel edge.
fn action_width(count: usize, available: f32, spacing: f32) -> f32 {
    if action_row_width(count, spacing) <= available {
        return ACTION_WIDTH;
    }
    let count = count.max(1) as f32;
    ((available - (count - 1.0) * spacing) / count).clamp(MIN_ACTION_WIDTH, ACTION_WIDTH)
}

/// The banner's stored state: the typed error and whether details are open.
///
/// A new error always starts collapsed so the person sees the plain sentence
/// first. The type stays small and `Default`-friendly because [`PdfxiApp`]
/// derives `Default`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ErrorBannerState {
    error: Option<UserError>,
    details_open: bool,
}

impl ErrorBannerState {
    /// A banner shown for `error`, with details collapsed.
    pub(crate) fn new(error: UserError) -> Self {
        Self {
            error: Some(error),
            details_open: false,
        }
    }

    /// Expand or collapse the technical text.
    pub(crate) fn toggle_details(&mut self) {
        if self.error.is_some() {
            self.details_open = !self.details_open;
        }
    }

    /// The plain sentence, when an error is visible.
    pub(crate) fn summary(&self) -> Option<&str> {
        self.error.as_ref().map(UserError::summary)
    }

    /// The typed error, when one is visible.
    pub(crate) fn error(&self) -> Option<&UserError> {
        self.error.as_ref()
    }

    /// Whether the technical text is expanded.
    pub(crate) fn details_open(&self) -> bool {
        self.error.is_some() && self.details_open
    }

    /// The clipboard text for the current error, when one is visible.
    pub(crate) fn copy_text(&self) -> Option<String> {
        self.error.as_ref().map(UserError::copy_text)
    }
}

impl PdfxiApp {
    /// Show a typed error in the banner through the one mapping helper.
    ///
    /// Every setter in the shell calls this; a caller never stores a raw error
    /// string in the banner. The status line receives the same plain sentence;
    /// a later success line must not overwrite it while the banner is visible
    /// (see `session.rs`, which guards its "Opened" line).
    pub(crate) fn show_error(&mut self, kind: ErrorKind, raw: impl AsRef<str>) {
        let error = UserError::from_raw(kind, raw.as_ref());
        self.status = error.summary().to_owned();
        self.open_error_banner = Some(ErrorBannerState::new(error));
    }

    /// The typed error currently in the banner, for tests and the future
    /// "Diagnose with AI" action (T-0503).
    #[must_use]
    pub fn error_banner_error(&self) -> Option<&UserError> {
        self.open_error_banner
            .as_ref()
            .and_then(ErrorBannerState::error)
    }

    /// The plain sentence currently in the banner, if any.
    #[must_use]
    pub fn error_banner_summary(&self) -> Option<&str> {
        self.open_error_banner
            .as_ref()
            .and_then(ErrorBannerState::summary)
    }

    /// The sanitized technical text currently in the banner, if any.
    #[must_use]
    pub fn error_banner_details(&self) -> Option<&str> {
        self.open_error_banner
            .as_ref()
            .and_then(ErrorBannerState::error)
            .map(UserError::details)
    }

    /// Whether the banner's technical text is expanded.
    #[must_use]
    pub fn error_banner_details_open(&self) -> bool {
        self.open_error_banner
            .as_ref()
            .is_some_and(ErrorBannerState::details_open)
    }

    /// Expand or collapse the banner's technical text.
    pub(crate) fn toggle_error_details(&mut self) {
        if let Some(banner) = &mut self.open_error_banner {
            banner.toggle_details();
        }
    }

    /// Copy the safe error text to the clipboard.
    ///
    /// The text is the version, area, kind, summary and sanitized details: no
    /// path, user name or document text. A headless dispatch still reports the
    /// action in the status line, so the command has an observable effect.
    pub(crate) fn copy_error_details(&mut self, ctx: Option<&egui::Context>) {
        let Some(text) = self
            .open_error_banner
            .as_ref()
            .and_then(ErrorBannerState::copy_text)
        else {
            self.status = "There is no error to copy".to_owned();
            return;
        };
        if let Some(ctx) = ctx {
            ctx.copy_text(text);
        }
        self.status = "Copied error details".to_owned();
    }

    /// Draw the dismissible error banner above the command bar.
    ///
    /// The summary wraps at the window width, the action row stays reachable at
    /// 800x400, and the expanded technical text scrolls inside a bounded height.
    pub(crate) fn user_error_banner_ui(
        &mut self,
        ctx: &egui::Context,
        palette: Palette,
        question_open: bool,
    ) {
        let Some(banner) = &self.open_error_banner else {
            return;
        };
        let Some(error) = banner.error() else {
            return;
        };
        let summary = error.summary().to_owned();
        let details = error.details().to_owned();
        let details_open = banner.details_open();
        egui::TopBottomPanel::top("shell_error")
            .frame(banner_frame(palette))
            .show(ctx, |ui| {
                // BUG-071 round 5: the banner is shell chrome below a question.
                // Disabling its subtree marks Diagnose, Details, Copy and
                // Dismiss disabled in AccessKit, so a screen reader cannot
                // replace the question with the Diagnose preview.
                super::widgets::block_behind_question(ui, question_open);
                ui.add_space(BANNER_PADDING);
                // DESIGN.md 6.10: error text is danger, never the neutral body
                // colour, and the banner carries a danger left rule.
                let panel_rect = ui.max_rect().expand2(egui::vec2(14.0, 0.0));
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        panel_rect.left_top(),
                        egui::vec2(2.0, panel_rect.height()),
                    ),
                    0.0,
                    palette.danger,
                );
                ui.add(egui::Label::new(egui::RichText::new(summary).color(palette.danger)).wrap());
                ui.add_space(4.0);
                // Diagnose goes FIRST in this row, before Details: the row is a
                // left-to-right container with a leading spacer, so the first
                // widget added is first in tab order while the group stays
                // right-aligned. Then Details, Copy, Dismiss.
                let spacing = ui.spacing().item_spacing.x;
                let available = ui.available_width();
                let row_width = action_row_width(BANNER_ACTION_COUNT, spacing);
                let button_width = action_width(BANNER_ACTION_COUNT, available, spacing);
                let spacer = (available - row_width).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(spacer);
                    let diagnose = super::widgets::shell_button_sized(
                        ui,
                        palette,
                        "Diagnose",
                        crate::design::ButtonKind::Normal,
                        egui::vec2(button_width, metrics::CONTROL),
                    );
                    let diagnose_enabled = diagnose.enabled();
                    diagnose.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            diagnose_enabled,
                            "Diagnose with AI",
                        )
                    });
                    if diagnose.clicked() {
                        self.diagnose_open_from_banner(ui.ctx());
                    }
                    let label = if details_open {
                        "Hide details"
                    } else {
                        "Details"
                    };
                    let details_button = super::widgets::shell_button_sized(
                        ui,
                        palette,
                        label,
                        crate::design::ButtonKind::Normal,
                        egui::vec2(button_width, metrics::CONTROL),
                    );
                    let details_enabled = details_button.enabled();
                    details_button.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            details_enabled,
                            if details_open {
                                "Hide technical details"
                            } else {
                                "Show technical details"
                            },
                        )
                    });
                    if details_button.clicked() {
                        self.dispatch(AppCommand::ErrorDetailsToggle, Some(ui.ctx()));
                    }
                    let copy = super::widgets::shell_button_sized(
                        ui,
                        palette,
                        "Copy",
                        crate::design::ButtonKind::Normal,
                        egui::vec2(button_width, metrics::CONTROL),
                    );
                    let copy_enabled = copy.enabled();
                    copy.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            copy_enabled,
                            "Copy error details",
                        )
                    });
                    if copy.clicked() {
                        self.dispatch(AppCommand::ErrorCopy, Some(ui.ctx()));
                    }
                    let dismiss = super::widgets::shell_button_sized(
                        ui,
                        palette,
                        "Dismiss",
                        crate::design::ButtonKind::Normal,
                        egui::vec2(button_width, metrics::CONTROL),
                    );
                    let dismiss_enabled = dismiss.enabled();
                    dismiss.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            dismiss_enabled,
                            "Dismiss error",
                        )
                    });
                    if dismiss.clicked() {
                        self.dispatch(AppCommand::DismissOpenError, Some(ui.ctx()));
                    }
                });
                if details_open {
                    ui.add_space(4.0);
                    let text = details;
                    egui::ScrollArea::vertical()
                        .max_height(MAX_DETAILS_HEIGHT)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(text)
                                        .monospace()
                                        .color(palette.text_muted),
                                )
                                .wrap(),
                            );
                        });
                }
                ui.add_space(BANNER_PADDING);
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::typography::TypeRole;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    const PDFIUM_RAW: &str = "Could not open this PDF: render backend error: could not load the \
        PDFium library (tried: C:\\Users\\sentinel-user\\AppData\\Local\\PDFXI\\pdfium.dll: \
        LoadLibraryExW failed: The specified module could not be found. (os error 126))";
    /// A real load failure with spaces in the profile, Program Files and a UNC
    /// share, used by the evidence pictures.
    const PDFIUM_RAW_WITH_SPACES: &str = "Could not open this PDF: render backend error: could \
        not load the PDFium library (tried: C:\\Users\\John Smith\\AppData\\Local\\PDFXI\\pdfium.dll: \
        LoadLibraryExW failed: The specified module could not be found. (os error 126); \
        C:\\Program Files\\PDFXI\\pdfium.dll: The specified procedure could not be found. \
        (os error 127); \\\\server\\share\\My Docs\\a.dll: %1 is not a valid Win32 application. \
        (os error 193))";
    const SENTINEL_USER: &str = "sentinel-user";

    impl PdfxiApp {
        fn show_raw_error_for_picture(&mut self, raw: &str) {
            self.open_error_banner = Some(ErrorBannerState::new(UserError::raw_for_picture(raw)));
        }
    }

    fn pdfium_error_app() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        app.show_error(ErrorKind::OpenFailed, PDFIUM_RAW);
        app
    }

    fn harness_for(
        app: PdfxiApp,
        physical: egui::Vec2,
        theme: crate::design::ThemeMode,
        scale: f32,
    ) -> Harness<'static, PdfxiApp> {
        // A physical window of `physical` pixels at `scale` occupies
        // `physical / scale` points, so a 1.5 or 2.0 run really has a narrower
        // point-space screen instead of the same layout with larger pixels.
        let points = physical / scale;
        Harness::builder()
            .with_size(points)
            .with_pixels_per_point(scale)
            .build_state(
                move |ctx, app| app.user_error_banner_ui(ctx, Palette::for_mode(theme), false),
                app,
            )
    }

    /// Convert an AccessKit physical rect to screen points.
    fn in_points(rect: egui::Rect, scale: f32) -> egui::Rect {
        egui::Rect::from_min_max(rect.min / scale, rect.max / scale)
    }

    /// DESIGN.md 6.10/6.11: the banner is the danger surface, not a plain panel,
    /// and its text clears 4.5:1 on that surface in both themes.
    #[test]
    fn the_banner_uses_the_danger_surface_and_text() {
        use crate::design::{ThemeMode, contrast_ratio};

        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(mode);
            assert_eq!(
                banner_frame(palette).fill,
                palette.accent_soft,
                "{mode:?}: the banner fill is not the danger surface"
            );
            let ratio = contrast_ratio(palette.danger, palette.accent_soft);
            assert!(
                ratio >= 4.5,
                "{mode:?}: danger text on the banner is only {ratio}"
            );
        }
    }

    /// Every label and value the screen reader would see in this frame.
    fn frame_texts(harness: &Harness<'_, PdfxiApp>) -> Vec<String> {
        harness
            .query_all_by(|_| true)
            .filter_map(|node| {
                let accesskit = node.accesskit_node();
                accesskit.label().or_else(|| accesskit.value())
            })
            .collect()
    }

    fn assert_frame_is_private(harness: &Harness<'_, PdfxiApp>) {
        let texts = frame_texts(harness);
        for text in &texts {
            assert!(!text.contains("C:\\"), "drive path in frame: {text}");
            assert!(!text.contains(SENTINEL_USER), "user name in frame: {text}");
            assert!(!text.contains("AppData"), "full path in frame: {text}");
        }
    }

    #[test]
    fn the_banner_shows_the_plain_sentence_and_no_raw_text() {
        let app = pdfium_error_app();
        let mut harness = harness_for(
            app,
            egui::vec2(1280.0, 800.0),
            crate::design::ThemeMode::Light,
            1.0,
        );
        harness.run();

        harness.get_by_label_contains("cannot show PDF pages");
        assert!(
            harness
                .query_by_label_contains("render backend error")
                .is_none(),
            "the raw backend text must not be visible"
        );
        assert_frame_is_private(&harness);
        assert!(
            !harness.state().error_banner_details_open(),
            "details start collapsed"
        );
    }

    #[test]
    fn details_expand_to_sanitized_text_and_leave_out_the_path() {
        let app = pdfium_error_app();
        let mut harness = harness_for(
            app,
            egui::vec2(1280.0, 800.0),
            crate::design::ThemeMode::Light,
            1.0,
        );
        harness.run();

        harness
            .get_by_role_and_label(Role::Button, "Show technical details")
            .click();
        harness.run();

        assert!(harness.state().error_banner_details_open());
        harness.get_by_label_contains("126 (a required file");
        assert_frame_is_private(&harness);

        harness
            .get_by_role_and_label(Role::Button, "Hide technical details")
            .click();
        harness.run();
        assert!(!harness.state().error_banner_details_open());
    }

    #[test]
    fn copy_puts_the_safe_text_on_the_clipboard() {
        let app = pdfium_error_app();
        let mut harness = harness_for(
            app,
            egui::vec2(1280.0, 800.0),
            crate::design::ThemeMode::Light,
            1.0,
        );
        harness.run();

        harness
            .get_by_role_and_label(Role::Button, "Copy error details")
            .click();
        harness.step();
        assert_eq!(
            harness.state().status(),
            "Copied error details",
            "the click must reach the Copy command"
        );

        let commands = harness.output().platform_output.commands.clone();
        let copied = commands
            .iter()
            .find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .expect("Copy puts text on the clipboard");
        assert!(copied.contains(env!("CARGO_PKG_VERSION")));
        assert!(copied.contains("Kind: pdfium-missing"));
        assert!(copied.contains("cannot show PDF pages"));
        assert!(!copied.contains("C:\\"));
        assert!(!copied.contains(SENTINEL_USER));
        harness.run();
        assert_eq!(
            harness.state().status(),
            "Copied error details",
            "the action reports itself"
        );
    }

    #[test]
    fn every_control_dispatches_and_dismiss_removes_the_banner() {
        let app = pdfium_error_app();
        let mut harness = harness_for(
            app,
            egui::vec2(1280.0, 800.0),
            crate::design::ThemeMode::Light,
            1.0,
        );
        harness.run();

        harness
            .get_by_role_and_label(Role::Button, "Show technical details")
            .click();
        harness.run();
        assert!(harness.state().error_banner_details_open());

        harness
            .get_by_role_and_label(Role::Button, "Dismiss error")
            .click();
        harness.run();
        assert!(!harness.state().open_error_banner().is_some());
        assert!(!harness.state().error_banner_details_open());
        assert!(
            harness
                .query_by_label_contains("cannot show PDF pages")
                .is_none(),
            "a dismissed banner draws nothing"
        );
    }

    #[test]
    fn the_banner_wraps_and_fits_at_narrow_and_wide_sizes() {
        // `size` is the physical window, so at 1.5 and 2.0 the point-space
        // screen really is narrower; the AccessKit rects are physical pixels
        // and are converted back to points before the check.
        let cases = [
            (
                egui::vec2(800.0, 600.0),
                crate::design::ThemeMode::Light,
                1.0,
            ),
            (
                egui::vec2(800.0, 400.0),
                crate::design::ThemeMode::Dark,
                1.0,
            ),
            (
                egui::vec2(1280.0, 800.0),
                crate::design::ThemeMode::Dark,
                1.0,
            ),
            (
                egui::vec2(800.0, 600.0),
                crate::design::ThemeMode::Light,
                1.5,
            ),
            (
                egui::vec2(800.0, 600.0),
                crate::design::ThemeMode::Dark,
                2.0,
            ),
            (
                egui::vec2(1280.0, 800.0),
                crate::design::ThemeMode::Light,
                1.5,
            ),
            (
                egui::vec2(1280.0, 800.0),
                crate::design::ThemeMode::Dark,
                2.0,
            ),
        ];
        for (size, theme, scale) in cases {
            let app = pdfium_error_app();
            let mut harness = harness_for(app, size, theme, scale);
            harness.run();
            // This test is about layout, not pointer hit-testing at scaled
            // coordinates; the click path is proven by the other banner tests.
            harness.state_mut().toggle_error_details();
            harness.run();

            let points = size / scale;
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, points);
            for label in [
                "cannot show PDF pages",
                "Diagnose with AI",
                "Hide technical details",
                "Copy error details",
                "Dismiss error",
            ] {
                let node = harness.get_by_label_contains(label);
                let rect = in_points(node.rect(), scale);
                assert!(
                    rect.width() > 0.0 && rect.height() > 0.0,
                    "{label} has a real rect at {size:?} x{scale}"
                );
                assert!(
                    screen.contains_rect(rect),
                    "{label} is clipped at {size:?} x{scale}: {rect:?} outside {screen:?}"
                );
            }
            let details = harness.get_by_label_contains("Codes: 126");
            let details_rect = in_points(details.rect(), scale);
            assert!(
                details_rect.width() <= screen.width() - 20.0,
                "expanded details wrap at {size:?} x{scale}: {details_rect:?}"
            );
            assert!(
                details_rect.intersects(screen),
                "expanded details are visible at {size:?} x{scale}: {details_rect:?}"
            );
        }
    }

    /// Reproduce the banner exactly as `dialogs.rs` drew it before T-0502.
    ///
    /// The pictures are evidence of the old frame; the widget it used to draw is
    /// gone from the app, so the test keeps this local copy. It is not used by
    /// the shipped UI.
    fn old_banner_for_picture(app: &mut PdfxiApp, ctx: &egui::Context, palette: Palette) {
        let Some(message) = app.open_error_banner().map(ToOwned::to_owned) else {
            return;
        };
        egui::TopBottomPanel::top("shell_error")
            .frame(super::super::widgets::shell_panel_frame(palette, 14))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(egui::RichText::new(message).color(palette.accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Dismiss").clicked() {
                            app.dispatch(AppCommand::DismissOpenError, Some(ui.ctx()));
                        }
                    });
                });
            });
    }

    #[test]
    fn the_banner_slot_uses_the_typed_failure_event() {
        let mut app = PdfxiApp::new();
        for (kind, event) in [
            (
                ErrorKind::OpenFailed,
                crate::app_log::FailureEvent::OpenFailed,
            ),
            (
                ErrorKind::SaveFailed,
                crate::app_log::FailureEvent::SaveFailed,
            ),
            (
                ErrorKind::PrintFailed,
                crate::app_log::FailureEvent::PrintFailed,
            ),
            (
                ErrorKind::ExportFailed,
                crate::app_log::FailureEvent::ExportFailed,
            ),
        ] {
            app.show_error(kind, "the operation failed");
            let slot = app
                .error_slots()
                .into_iter()
                .find(|(name, _, _)| *name == "open-banner")
                .expect("the banner slot exists");
            assert_eq!(slot.1, event, "kind {kind:?}");
            assert!(slot.2, "the slot is visible");
        }
    }

    #[test]
    fn tab_order_is_diagnose_then_details_then_copy_then_dismiss() {
        let app = pdfium_error_app();
        let mut harness = harness_for(
            app,
            egui::vec2(1280.0, 800.0),
            crate::design::ThemeMode::Light,
            1.0,
        );
        harness.run();
        let diagnose = harness
            .get_by_role_and_label(Role::Button, "Diagnose with AI")
            .rect();
        let details = harness
            .get_by_role_and_label(Role::Button, "Show technical details")
            .rect();
        let copy = harness
            .get_by_role_and_label(Role::Button, "Copy error details")
            .rect();
        let dismiss = harness
            .get_by_role_and_label(Role::Button, "Dismiss error")
            .rect();
        assert!(
            diagnose.left() < details.left()
                && details.left() < copy.left()
                && copy.left() < dismiss.left(),
            "the row reads left to right: {diagnose:?} {details:?} {copy:?} {dismiss:?}"
        );

        let focused = |harness: &Harness<'_, PdfxiApp>| {
            harness
                .query_all_by(|node| node.is_focused() && node.role() == Role::Button)
                .next()
                .and_then(|node| node.accesskit_node().label())
                .unwrap_or_default()
        };
        assert_eq!(focused(&harness), "", "nothing owns focus at first");
        for expected in [
            "Diagnose with AI",
            "Show technical details",
            "Copy error details",
            "Dismiss error",
        ] {
            harness.key_press(egui::Key::Tab);
            harness.step();
            assert_eq!(focused(&harness), expected, "Tab order");
        }
    }

    #[test]
    fn four_actions_fit_a_four_hundred_point_window_at_two_times_scale() {
        // 400 points at 2.0 scale is a 800-pixel window; the panel keeps 14
        // points of inner margin on each side.
        let available = 400.0 - 2.0 * 14.0;
        let spacing = 8.0;
        assert!(
            action_row_width(3, spacing) <= available,
            "the three current actions keep their full width"
        );
        let width = action_width(4, available, spacing);
        assert!(
            4.0 * width + 3.0 * spacing <= available + 0.01,
            "four actions fit: width {width}, available {available}"
        );
        assert!(
            width >= MIN_ACTION_WIDTH,
            "the fourth action stays usable: {width}"
        );
    }

    #[test]
    fn four_actions_with_the_future_label_render_without_clipping_at_two_times_scale() {
        let mut full_label_width = 0.0;
        let mut widths = Vec::new();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(400.0, 200.0))
            .with_pixels_per_point(2.0)
            .build_ui(|ui| {
                let available = 400.0 - 2.0 * 14.0;
                let spacing = ui.spacing().item_spacing.x;
                let width = action_width(4, available, spacing);
                let font = ui
                    .style()
                    .text_styles
                    .get(&egui::TextStyle::Button)
                    .cloned()
                    .unwrap_or_else(|| TypeRole::Label.font_id_in(ui));
                full_label_width = ui
                    .painter()
                    .layout_no_wrap(
                        "Diagnose with AI".to_owned(),
                        font.clone(),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x;
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0));
                widths.clear();
                ui.horizontal(|ui| {
                    // The full "Diagnose with AI" phrase is wider than the 87
                    // points a fourth action gets, so the visible label is
                    // shortened; AccessKit can keep the full name.
                    for label in ["Diagnose", "Details", "Copy", "Dismiss"] {
                        let response = ui.add_sized(
                            egui::vec2(width, metrics::CONTROL),
                            egui::Button::new(label),
                        );
                        let text_width = ui
                            .painter()
                            .layout_no_wrap(label.to_owned(), font.clone(), egui::Color32::WHITE)
                            .size()
                            .x;
                        let padding = 2.0 * ui.spacing().button_padding.x;
                        assert!(
                            text_width + padding <= width + 0.01,
                            "{label} is clipped: text {text_width} + padding {padding} > {width}"
                        );
                        assert!(
                            screen.contains_rect(response.rect),
                            "{label} is outside the screen: {:?}",
                            response.rect
                        );
                        widths.push(response.rect.width());
                    }
                });
            });
        harness.run();
        drop(harness);
        assert_eq!(widths.len(), 4);
        assert!(
            full_label_width > widths[0],
            "the full label must be the reason for shortening: {full_label_width} vs {}",
            widths[0]
        );
    }

    fn keyboard_harness(app: PdfxiApp) -> Harness<'static, PdfxiApp> {
        Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(|ctx, app| app.handle_keyboard(ctx), app)
    }

    #[test]
    fn escape_dismisses_the_banner_only_when_nothing_else_claims_it() {
        let app = pdfium_error_app();
        let mut harness = keyboard_harness(app);
        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(
            harness.state().open_error_banner().is_none(),
            "Escape dismisses the banner"
        );

        // Find is closer and keeps the banner.
        let mut app = pdfium_error_app();
        app.open_find();
        let mut harness = keyboard_harness(app);
        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(!harness.state().is_find_open(), "Escape closes Find");
        assert!(
            harness.state().open_error_banner().is_some(),
            "Find owns Escape; the banner stays"
        );

        // The Protect card keeps its precedence.
        let mut app = pdfium_error_app();
        app.protect.open = true;
        let mut harness = keyboard_harness(app);
        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(
            harness.state().open_error_banner().is_some(),
            "the Protect card owns Escape; the banner stays"
        );
    }

    #[test]
    fn the_shell_entry_point_uses_the_typed_banner() {
        // `dialogs::error_banner_ui` is the function `ui.rs` calls; after T-0502
        // it delegates to the typed banner. This is the wiring proof.
        let app = pdfium_error_app();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_state(
                |ctx, app| {
                    app.error_banner_ui(
                        ctx,
                        Palette::for_mode(crate::design::ThemeMode::Light),
                        false,
                    )
                },
                app,
            );
        harness.run();
        harness.get_by_role_and_label(Role::Button, "Show technical details");
        harness.get_by_role_and_label(Role::Button, "Copy error details");
        harness.get_by_role_and_label(Role::Button, "Dismiss error");
        harness.get_by_label_contains("cannot show PDF pages");
    }

    #[test]
    fn review_pictures() {
        // The software rasterizer writes 24-bit BMPs (no image encoder is a
        // dependency). The checked-in evidence files are the same pixels
        // converted to PNG with Windows System.Drawing:
        //   Add-Type -AssemblyName System.Drawing
        //   (Image::FromFile <bmp>).Save(<png>, Png)
        let Some(dir) = std::env::var_os("PDFXI_SHOTS")
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&dir).expect("picture folder");
        let sizes = [
            (egui::vec2(1280.0, 800.0), "1280x800"),
            (egui::vec2(800.0, 600.0), "800x600"),
        ];
        for (theme, theme_name) in [
            (crate::design::ThemeMode::Light, "light"),
            (crate::design::ThemeMode::Dark, "dark"),
        ] {
            let palette = Palette::for_mode(theme);
            for (size, size_name) in sizes {
                // Before: the old dialogs.rs banner, fed the raw PDFium text
                // (with spaces in the profile and Program Files).
                let mut app = PdfxiApp::new();
                app.show_raw_error_for_picture(PDFIUM_RAW_WITH_SPACES);
                app.set_theme_for_picture(match theme {
                    crate::design::ThemeMode::Light => crate::settings::ThemePreference::Light,
                    crate::design::ThemeMode::Dark => crate::settings::ThemePreference::Dark,
                });
                let frame =
                    super::super::shots::draw_with(&mut app, size, None, &mut |app, ctx| {
                        crate::design::apply(ctx, theme);
                        old_banner_for_picture(app, ctx, palette);
                        egui::CentralPanel::default()
                            .frame(egui::Frame::new().fill(palette.app_bg))
                            .show(ctx, |_| {});
                    });
                super::super::shots::write_bmp(
                    &dir.join(format!("before-error-banner-{size_name}-{theme_name}.bmp")),
                    &frame,
                );

                // After: the typed banner with Details, Copy and Dismiss.
                let mut app = PdfxiApp::new();
                app.show_error(ErrorKind::OpenFailed, PDFIUM_RAW_WITH_SPACES);
                app.set_theme_for_picture(match theme {
                    crate::design::ThemeMode::Light => crate::settings::ThemePreference::Light,
                    crate::design::ThemeMode::Dark => crate::settings::ThemePreference::Dark,
                });
                let frame =
                    super::super::shots::draw_with(&mut app, size, None, &mut |app, ctx| {
                        crate::design::apply(ctx, theme);
                        app.user_error_banner_ui(ctx, palette, false);
                        egui::CentralPanel::default()
                            .frame(egui::Frame::new().fill(palette.app_bg))
                            .show(ctx, |_| {});
                    });
                super::super::shots::write_bmp(
                    &dir.join(format!("after-error-banner-{size_name}-{theme_name}.bmp")),
                    &frame,
                );

                // After with Details open: the sanitized text must show no
                // "John Smith", "Program Files" or "My Docs".
                let mut app = PdfxiApp::new();
                app.show_error(ErrorKind::OpenFailed, PDFIUM_RAW_WITH_SPACES);
                app.toggle_error_details();
                app.set_theme_for_picture(match theme {
                    crate::design::ThemeMode::Light => crate::settings::ThemePreference::Light,
                    crate::design::ThemeMode::Dark => crate::settings::ThemePreference::Dark,
                });
                let frame =
                    super::super::shots::draw_with(&mut app, size, None, &mut |app, ctx| {
                        crate::design::apply(ctx, theme);
                        app.user_error_banner_ui(ctx, palette, false);
                        egui::CentralPanel::default()
                            .frame(egui::Frame::new().fill(palette.app_bg))
                            .show(ctx, |_| {});
                    });
                super::super::shots::write_bmp(
                    &dir.join(format!(
                        "after-error-banner-details-{size_name}-{theme_name}.bmp"
                    )),
                    &frame,
                );
            }
        }
    }

    #[test]
    fn a_sentinel_path_never_appears_in_the_rendered_frame() {
        let mut app = PdfxiApp::new();
        app.show_error(
            ErrorKind::OpenFailed,
            "Could not open this PDF: C:\\Users\\sentinel-user\\Documents\\SENTINEL-secret.pdf: \
             The file could not be read. (os error 5)",
        );
        let mut harness = harness_for(
            app,
            egui::vec2(800.0, 600.0),
            crate::design::ThemeMode::Dark,
            1.0,
        );
        harness.run();
        harness
            .get_by_role_and_label(Role::Button, "Show technical details")
            .click();
        harness.run();

        let texts = frame_texts(&harness);
        for text in &texts {
            assert!(!text.contains("C:\\"), "drive path in frame: {text}");
            assert!(!text.contains(SENTINEL_USER), "user name in frame: {text}");
            assert!(
                !text.contains("Documents\\"),
                "folder path in frame: {text}"
            );
        }
        // The file name itself is allowed: the person just chose that file.
        assert!(
            texts
                .iter()
                .any(|text| text.contains("SENTINEL-secret.pdf")),
            "the details keep only the file name: {texts:?}"
        );
    }

    #[test]
    fn a_two_part_name_and_a_url_never_reach_the_rendered_frame() {
        let mut app = PdfxiApp::new();
        app.show_error(
            ErrorKind::Unknown,
            "Access is denied for user alice; Alice Smith also failed at \
             https://John:secret@example.com/John%20Smith/a.pdf?owner=John%20Smith and \
             C:\\Users\\John Smith\\My Docs v1.2 notes\\file",
        );
        let mut harness = harness_for(
            app,
            egui::vec2(1280.0, 800.0),
            crate::design::ThemeMode::Light,
            1.0,
        );
        harness.run();
        harness
            .get_by_role_and_label(Role::Button, "Show technical details")
            .click();
        harness.run();

        let texts = frame_texts(&harness);
        for text in &texts {
            for forbidden in [
                "alice", "Alice", "Smith", "John", "secret", "://", "My Docs", "notes",
            ] {
                assert!(
                    !text.contains(forbidden),
                    "{forbidden:?} reached the frame: {text}"
                );
            }
        }
    }
}
