//! Bottom document bar: page navigation, page box, zoom and full screen.

use crate::ViewMode;
use crate::design::typography::TypeRole;
use crate::design::{ButtonKind, Icon, Palette, metrics, motion, space};
use crate::ui::{AppCommand, PdfxiApp, SplitChoice};

use super::widgets::{shell_divider, shell_icon_button, shell_tooltip};

/// Bar width, in points, that fits every control with the longest layout name.
///
/// Measured from the painted row: the full set ends just past 740 points at
/// the widest page count, so the threshold keeps a margin on the 8 pt scale.
const ROOM_FOR_ALL: f32 = 760.0;
/// Bar width, in points, that still fits the zoom, full screen and Present icons.
const ROOM_FOR_ICONS: f32 = 500.0;
/// Bar width, in points, that still fits the zoom list.
const ROOM_FOR_ZOOM: f32 = 380.0;
/// Bar width, in points, that still fits the page count.
const ROOM_FOR_COUNT: f32 = 280.0;
/// Space kept free above the More menu, including its own frame.
const MENU_MARGIN: f32 = space::S40;

/// Lower-case markers of the failure vocabulary the shell's status producers
/// use.
///
/// The shell keeps the status as plain text (there is no typed severity), so
/// this is a deliberate vocabulary match, not a proof: a message that matches
/// is painted `danger`, and anything else stays `text_muted`. Each marker is
/// backed by at least one real producer and a test in `bottom_bar`'s test
/// module; an unrecognised plain-language failure stays muted by design, and a
/// new producer with unusual wording adds a marker and a test rather than a
/// broad guess. Warnings, prompts and guidance ("Unsaved changes…", "The
/// window is too small…", "Open a document to…") stay muted because the
/// contract has no warning token.
const ERROR_MARKERS: &[&str] = &[
    "could not",
    "cannot ",
    "can't ",
    " failed",
    "failure",
    "error:",
    "invalid",
    "unsupported",
    "not supported",
    "too many",
    "duplicate",
    "exceeds",
    "outside the",
    "out of range",
    "no open tab",
    "no tab is",
    "no active tab",
    "no tab to",
    "no pages",
    "no opened document",
    "no file path",
    "no revision",
    "encrypted",
    "password protected",
    "wrong password",
    "password does not",
    "do not allow",
    "does not match",
    "does not support",
    "does not open",
    "changed on disk",
    "not sent",
    "rejected",
    "denied",
    "locked",
    "must be at least",
    "must be finite",
    "enter a ",
];

/// Whether a status message reports a failure, so it paints danger.
#[must_use]
pub(crate) fn status_is_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    ERROR_MARKERS.iter().any(|marker| lower.contains(marker))
}

/// Icons the bottom bar paints, shared with the chrome icon-uniqueness test so
/// a duplicate cannot hide behind a literal.
pub(crate) const ICON_PREVIOUS_PAGE: Icon = Icon::ChevronLeft;
pub(crate) const ICON_NEXT_PAGE: Icon = Icon::ChevronRight;
pub(crate) const ICON_ZOOM_OUT: Icon = Icon::ZoomOut;
pub(crate) const ICON_ZOOM_IN: Icon = Icon::ZoomIn;
pub(crate) const ICON_FULLSCREEN: Icon = Icon::Fullscreen;
pub(crate) const ICON_PRESENT: Icon = Icon::Present;

impl PdfxiApp {
    /// Draw the one-line status message reported by the last action.
    ///
    /// DESIGN.md 9.2: a status message slides 8 pt and fades over m-slow. The
    /// row is a fixed 24 pt allocation; the slide is a paint offset of the text
    /// inside it, never a layout change, so nothing below moves per frame. The
    /// text is the muted secondary colour, and a recognised failure is danger
    /// (DESIGN.md 6.10).
    pub(crate) fn status_line_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        let ctx = ui.ctx().clone();
        let id = egui::Id::new("pdfxi.shell.status_reveal");
        let text_id = id.with("text");
        let changed = ctx.data(|data| data.get_temp::<String>(text_id)).as_deref()
            != Some(self.status.as_str());
        if changed {
            // Seed the animation at zero so the first frame of a new message
            // starts from the slide instead of popping at its end state.
            ctx.animate_bool_with_time_and_easing(id, false, 0.0, egui::emath::easing::cubic_out);
            ctx.data_mut(|data| data.insert_temp(text_id, self.status.clone()));
        }
        let reveal = motion::animate(&ctx, id, !self.status.is_empty(), motion::Token::Slow);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), metrics::STATUS_LINE),
            egui::Sense::hover(),
        );
        // The text is painter-drawn for the paint-only slide, so the row
        // response itself carries the full message as its accessible label:
        // a screen reader still reads the status line.
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &self.status));
        let color = if status_is_error(&self.status) {
            palette.danger
        } else {
            palette.text_muted
        };
        let mut job = egui::text::LayoutJob::default();
        job.append(
            &self.status,
            0.0,
            egui::TextFormat {
                font_id: TypeRole::Label.font_id_in(ui),
                color: color.gamma_multiply(reveal),
                ..Default::default()
            },
        );
        job.wrap.max_width = rect.width();
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = ui.painter().layout_job(job);
        let position = egui::pos2(
            rect.left() + (1.0 - reveal) * space::S8,
            rect.center().y - galley.size().y * 0.5,
        );
        #[cfg(test)]
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new("pdfxi.status.row"), (rect, position, color));
        });
        ui.painter()
            .with_clip_rect(rect)
            .galley(position, galley, color);
    }

    /// Menu for the controls that do not fit a narrow bar (BUG-069).
    fn bottom_bar_more(
        &mut self,
        ui: &mut egui::Ui,
        palette: Palette,
        room: f32,
        current_mode: ViewMode,
        fullscreen: bool,
        facts: &[String],
    ) {
        let mut chosen = None;
        let button = super::widgets::shell_button(ui, palette, "More", ButtonKind::Normal);
        super::widgets::accessible_name(&button, "More view options");
        // The bar is at the bottom, so the menu always opens upward.
        let above = egui::Popup::menu(&button)
            .align(egui::RectAlign::TOP_START)
            .align_alternatives(&[]);
        above.show(|ui| {
            let labels = facts
                .iter()
                .map(String::as_str)
                .chain(ViewMode::ALL.iter().map(|mode| mode.label()))
                .chain(SplitChoice::ALL.iter().map(|choice| choice.label()))
                .chain(["Exit full screen", "Actual size"]);
            super::widgets::shell_menu_body(ui, button.rect.top() - MENU_MARGIN, labels, |ui| {
                for fact in facts {
                    ui.weak(fact);
                }
                if room < ROOM_FOR_ZOOM {
                    for (label, command) in [
                        ("Fit page", AppCommand::FitPage),
                        ("Fit width", AppCommand::FitWidth),
                        ("Actual size", AppCommand::ActualSize),
                    ] {
                        if super::widgets::shell_menu_item(ui, palette, label, false).clicked() {
                            chosen = Some(command);
                        }
                    }
                }
                if room < ROOM_FOR_ICONS {
                    let full = if fullscreen {
                        "Exit full screen"
                    } else {
                        "Full screen"
                    };
                    for (label, command) in [
                        ("Zoom out", AppCommand::ZoomOut),
                        ("Zoom in", AppCommand::ZoomIn),
                        (full, AppCommand::ToggleFullscreen),
                        ("Present", AppCommand::StartPresentation),
                    ] {
                        if super::widgets::shell_menu_item(ui, palette, label, false).clicked() {
                            chosen = Some(command);
                        }
                    }
                    ui.separator();
                }
                ui.weak("Page layout");
                for &mode in ViewMode::ALL {
                    if super::widgets::shell_menu_item(
                        ui,
                        palette,
                        mode.label(),
                        mode == current_mode,
                    )
                    .clicked()
                    {
                        chosen = Some(AppCommand::SetViewMode(mode));
                    }
                }
                ui.separator();
                ui.weak("Split view");
                let split = self.split_choice();
                for &choice in SplitChoice::ALL {
                    if super::widgets::shell_menu_item(ui, palette, choice.label(), choice == split)
                        .clicked()
                    {
                        chosen = Some(AppCommand::SetSplit(choice));
                    }
                }
            });
            if chosen.is_some() {
                ui.close();
            }
        });
        if let Some(command) = chosen {
            self.dispatch(command, Some(ui.ctx()));
        }
    }

    /// Draw the document bar that replaces the old floating page pill.
    pub(crate) fn bottom_bar_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        let Some(tab) = self.state.active_tab() else {
            return;
        };
        let current = tab.current_page();
        let count = tab.page_count();
        let current_mode = tab.view_mode();
        let zoom_label = tab.zoom().scale().map_or_else(
            || "Fit".to_owned(),
            |scale| format!("{:.0}%", scale * 100.0),
        );
        let fullscreen = ui
            .ctx()
            .input(|input| input.viewport().fullscreen.unwrap_or(false));

        ui.horizontal_centered(|ui| {
            let room = ui.available_width();
            if shell_tooltip(
                shell_icon_button(ui, palette, ICON_PREVIOUS_PAGE, 24.0, "Previous page"),
                ui,
                "Previous page",
            )
            .clicked()
            {
                self.dispatch(AppCommand::PreviousPage, Some(ui.ctx()));
            }

            if !self.page_box_focused {
                self.page_box = (current + 1).to_string();
            }
            let response = ui.add_sized(
                egui::vec2(48.0, metrics::CONTROL),
                super::widgets::text_box(&mut self.page_box)
                    .font(TypeRole::MonoData.font_id_in(ui))
                    .margin(egui::Margin::symmetric(4, 4))
                    .horizontal_align(egui::Align::Center),
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Page number")
            });
            self.page_box_focused = response.has_focus();
            if response.lost_focus() {
                let text = self.page_box.clone();
                self.dispatch(AppCommand::SubmitPageNumber(text), Some(ui.ctx()));
            }
            if room >= ROOM_FOR_COUNT {
                ui.add_space(space::S8);
                ui.label(
                    TypeRole::MonoData
                        .rich_in(ui, format!("of {}", count.max(1)))
                        .color(palette.text_muted),
                );
                ui.add_space(space::S8);
            }

            if shell_tooltip(
                shell_icon_button(ui, palette, ICON_NEXT_PAGE, 24.0, "Next page"),
                ui,
                "Next page",
            )
            .clicked()
            {
                self.dispatch(AppCommand::NextPage, Some(ui.ctx()));
            }

            if room >= ROOM_FOR_COUNT {
                shell_divider(ui, palette);
            }

            if room >= ROOM_FOR_ZOOM {
                let zoom = egui::ComboBox::from_id_salt("shell-zoom")
                    .selected_text(
                        egui::RichText::new(&zoom_label).font(TypeRole::MonoData.font_id_in(ui)),
                    )
                    .width(78.0)
                    .show_ui(ui, |ui| {
                        super::widgets::fit_menu_width(
                            ui,
                            ui.available_width(),
                            ["200%", "Fit page", "Fit width", "Actual size"],
                        );
                        for percent in [50_u32, 75, 100, 125, 150, 200] {
                            if super::widgets::shell_menu_item(
                                ui,
                                palette,
                                &format!("{percent}%"),
                                false,
                            )
                            .clicked()
                            {
                                self.dispatch(AppCommand::SetZoomPercent(percent), Some(ui.ctx()));
                            }
                        }
                        ui.separator();
                        for (label, command) in [
                            ("Fit page", AppCommand::FitPage),
                            ("Fit width", AppCommand::FitWidth),
                            ("Actual size", AppCommand::ActualSize),
                        ] {
                            if super::widgets::shell_menu_item(ui, palette, label, false).clicked()
                            {
                                self.dispatch(command, Some(ui.ctx()));
                            }
                        }
                    });
                zoom.response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, "Zoom")
                });
            }

            if room >= ROOM_FOR_ICONS {
                if shell_tooltip(
                    shell_icon_button(ui, palette, ICON_ZOOM_OUT, 24.0, "Zoom out"),
                    ui,
                    "Zoom out",
                )
                .clicked()
                {
                    self.dispatch(AppCommand::ZoomOut, Some(ui.ctx()));
                }
                if shell_tooltip(
                    shell_icon_button(ui, palette, ICON_ZOOM_IN, 24.0, "Zoom in"),
                    ui,
                    "Zoom in",
                )
                .clicked()
                {
                    self.dispatch(AppCommand::ZoomIn, Some(ui.ctx()));
                }
                if shell_tooltip(
                    shell_icon_button(ui, palette, ICON_FULLSCREEN, 24.0, "Full screen"),
                    ui,
                    if fullscreen {
                        "Exit full screen"
                    } else {
                        "Full screen"
                    },
                )
                .clicked()
                {
                    self.dispatch(AppCommand::ToggleFullscreen, Some(ui.ctx()));
                }
                if shell_tooltip(
                    shell_icon_button(ui, palette, ICON_PRESENT, 24.0, "Present"),
                    ui,
                    "Present full screen (Esc to exit)",
                )
                .clicked()
                {
                    self.dispatch(AppCommand::StartPresentation, Some(ui.ctx()));
                }
            }
            if room >= ROOM_FOR_ALL {
                shell_divider(ui, palette);

                let layout = egui::ComboBox::from_id_salt("shell-page-layout")
                    .selected_text(
                        egui::RichText::new(current_mode.label())
                            .font(TypeRole::Label.font_id_in(ui)),
                    )
                    .width(112.0)
                    .show_ui(ui, |ui| {
                        super::widgets::fit_menu_width(
                            ui,
                            ui.available_width(),
                            ViewMode::ALL.iter().map(|mode| mode.label()),
                        );
                        for &mode in ViewMode::ALL {
                            if super::widgets::shell_menu_item(
                                ui,
                                palette,
                                mode.label(),
                                mode == current_mode,
                            )
                            .clicked()
                            {
                                self.dispatch(AppCommand::SetViewMode(mode), Some(ui.ctx()));
                            }
                        }
                    });
                layout.response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, "Page layout")
                });

                shell_divider(ui, palette);

                let split_choice = self.split_choice();
                let split = egui::ComboBox::from_id_salt("shell-split")
                    .selected_text(
                        egui::RichText::new(split_choice.label())
                            .font(TypeRole::Label.font_id_in(ui)),
                    )
                    .width(104.0)
                    .show_ui(ui, |ui| {
                        super::widgets::fit_menu_width(
                            ui,
                            ui.available_width(),
                            SplitChoice::ALL.iter().map(|choice| choice.label()),
                        );
                        for &choice in SplitChoice::ALL {
                            if super::widgets::shell_menu_item(
                                ui,
                                palette,
                                choice.label(),
                                choice == split_choice,
                            )
                            .clicked()
                            {
                                self.dispatch(AppCommand::SetSplit(choice), Some(ui.ctx()));
                            }
                        }
                    });
                split.response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, "Split view")
                });
            } else {
                // Without the zoom list the divider after "Next page" is enough.
                if room >= ROOM_FOR_ZOOM {
                    shell_divider(ui, palette);
                }
                let mut facts = Vec::new();
                if room < ROOM_FOR_COUNT {
                    facts.push(format!("Page {} of {}", current + 1, count.max(1)));
                }
                if room < ROOM_FOR_ZOOM {
                    facts.push(format!("Zoom {zoom_label}"));
                }
                self.bottom_bar_more(ui, palette, room, current_mode, fullscreen, &facts);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::status_is_error;
    use crate::ViewMode;
    use crate::design::metrics;
    use crate::ui::{AppCommand, PdfxiApp, SplitChoice};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// The real frame with the Tools panel open, the longest layout name and a
    /// long page count. `assistant` opens the wider AI Assistant panel.
    fn bar_harness(width: f32, assistant: bool) -> Harness<'static, PdfxiApp> {
        let mut app = PdfxiApp::new();
        app.open_document(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf"),
        );
        // A build without PDFium does not count the pages itself.
        if let Some(tab) = app.state.active_tab_mut() {
            tab.set_page_count(2);
        }
        app.dispatch(AppCommand::SetViewMode(ViewMode::TwoPageContinuous), None);
        if assistant {
            app.dispatch(AppCommand::AiAssistant, None);
        }
        app.tools_open = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(width, 600.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        harness
    }

    const CONTROLS: [&str; 11] = [
        "Previous page",
        "Page number",
        "Next page",
        "Zoom",
        "Zoom out",
        "Zoom in",
        "Full screen",
        "Present",
        "Page layout",
        "Split view",
        "More view options",
    ];

    /// Only the bar, so every width can be tried quickly.
    fn bar_only(pages: usize) -> Harness<'static, PdfxiApp> {
        let mut app = PdfxiApp::new();
        let id = app.state.open_tab("long.pdf");
        let tab = app.state.tab_mut(id).expect("the tab exists");
        tab.set_page_count(pages);
        app.dispatch(AppCommand::SetViewMode(ViewMode::TwoPageContinuous), None);
        Harness::builder()
            .with_size(egui::vec2(800.0, metrics::STATUS_BAR))
            .build_state(
                |ctx, app: &mut PdfxiApp| {
                    crate::design::apply(ctx, app.theme);
                    let palette = crate::design::Palette::for_mode(app.theme);
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| app.bottom_bar_ui(ui, palette));
                },
                app,
            )
    }

    /// BUG-069: at every bar width, with a short and a long page count, nothing
    /// is cut off or overlaps, and what is not on the bar is in the More menu.
    #[test]
    fn bottom_bar_never_cuts_a_control_off() {
        let frame_margin = 24.0;
        let smallest =
            crate::ui::MIN_WINDOW[0] - metrics::RAIL - 300.0 - metrics::TOOLS - frame_margin;
        for pages in [2, 10_000] {
            let mut harness = bar_only(pages);
            for step in 0..=320_u16 {
                let room = smallest + f32::from(step) * 2.0;
                harness.set_size(egui::vec2(room, metrics::STATUS_BAR));
                harness.run_steps(2);
                let at = format!("bar width {room}, {pages} pages");
                let more = harness.query_by_label("More view options").is_some();
                let mut last_right = 0.0;
                for name in CONTROLS {
                    let Some(node) = harness.query_by_label(name) else {
                        assert!(
                            name == "More view options"
                                || (more
                                    && !["Previous page", "Page number", "Next page"]
                                        .contains(&name)),
                            "{name} is nowhere at {at}"
                        );
                        continue;
                    };
                    let rect = node.rect();
                    assert!(rect.right() <= room, "{name} {rect:?} is cut off at {at}");
                    assert!(rect.left() >= last_right, "{name} overlaps at {at}");
                    last_right = rect.right();
                }
            }
        }
    }

    /// BUG-069: the same in the real window at its smallest size, with both
    /// side panels.
    #[test]
    fn bottom_bar_fits_the_smallest_window() {
        for assistant in [false, true] {
            let width = crate::ui::MIN_WINDOW[0];
            let harness = bar_harness(width, assistant);
            let rect = harness.get_by_label("More view options").rect();
            assert!(
                rect.right() <= width,
                "More {rect:?} escapes the window, assistant {assistant}"
            );
        }
    }

    /// BUG-069: in the shortest window the menu stays inside it and its last
    /// item can be scrolled to.
    #[test]
    fn more_menu_fits_the_shortest_window() {
        let [width, height] = crate::ui::MIN_WINDOW;
        let mut harness = bar_harness(width, true);
        harness.state_mut().dispatch(AppCommand::ActualSize, None);
        harness.set_size(egui::vec2(width, height));
        harness.run_steps(3);
        harness.get_by_label("More view options").click();
        harness.run_steps(4);
        let first = harness.get_by_label("Single Page").rect();
        assert!(first.top() >= 0.0, "the menu starts inside: {first:?}");
        harness.hover_at(first.center());
        for _ in 0..8 {
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -200.0),
                modifiers: egui::Modifiers::NONE,
            });
            harness.run_steps(4);
        }
        harness.get_by_label("Stacked").click();
        harness.run_steps(3);
        assert_eq!(harness.state().split_choice(), SplitChoice::Stacked);
    }

    /// BUG-069: the boxes on the bar share one height and one centre line.
    #[test]
    fn bottom_bar_boxes_share_a_height() {
        let harness = bar_harness(1600.0, false);
        let page = harness.get_by_label("Page number").rect();
        for name in ["Zoom", "Page layout", "Split view"] {
            let rect = harness.get_by_label(name).rect();
            assert!(
                (rect.height() - page.height()).abs() <= 1.0,
                "{name} {rect:?}"
            );
            assert!((rect.center().y - page.center().y).abs() <= 1.0, "{name}");
        }
    }

    /// T-0515: the zoom, full-screen and Present icon buttons are 24-point
    /// targets on the real bottom bar.
    #[test]
    fn status_icon_buttons_meet_the_24_point_target() {
        let mut harness = bar_only(2);
        harness.run_steps(3);
        let scale = harness.ctx.pixels_per_point();
        for name in ["Zoom out", "Zoom in", "Full screen", "Present"] {
            let rect = harness.get_by_label(name).rect();
            assert!(
                rect.width() / scale >= 23.5 && rect.height() / scale >= 23.5,
                "{name} target is {rect:?}"
            );
        }
    }

    /// BUG-115 review: the real bottom-bar zoom button reaches the shared focus
    /// ring, not only the widget test's copy of it. The ring recorder lives in
    /// the widgets test module and is read on this test's own thread.
    #[test]
    fn the_real_bottom_bar_icons_paint_the_shared_ring() {
        use crate::ui::shell::widgets::tests::{focus_rings, reset_focus_rings};
        let mut harness = bar_only(2);
        harness.run_steps(3);
        reset_focus_rings();
        harness.get_by_label("Zoom out").focus();
        harness.run_steps(3);
        let scale = harness.ctx.pixels_per_point();
        let node = harness.get_by_label("Zoom out").rect();
        let center = egui::pos2(node.center().x / scale, node.center().y / scale);
        let rings = focus_rings();
        assert!(
            rings.iter().any(|ring| ring.contains(center)),
            "the real Zoom out button painted no shared ring; rings {rings:?}, center {center:?}"
        );
    }

    /// Open the More menu, choose `item`, and prove the menu closed.
    fn choose(harness: &mut Harness<'_, PdfxiApp>, item: &str) {
        harness.get_by_label("More view options").click();
        harness.run_steps(3);
        let node = harness
            .query_all_by_label(item)
            .find(|node| node.rect().top() > 80.0)
            .unwrap_or_else(|| panic!("{item} is in the More menu"));
        node.click();
        harness.run_steps(3);
        if !harness.state().is_presenting() {
            assert!(
                harness.query_by_label("Side by side").is_none(),
                "the menu closes after {item}"
            );
        }
    }

    /// BUG-069: in the narrowest window every item in More works and closes it.
    ///
    /// Since D-03 the Minimum class no longer docks the side panels, so the
    /// real 800-point window keeps the zoom and full-screen controls on the
    /// bar and More holds the layout and split choices. The deep overflow
    /// (zoom, full screen, Present) is still exercised on a degenerate
    /// 260-point bar, which is the Compact degradation path.
    #[test]
    fn every_more_item_works_in_the_narrowest_window() {
        use crate::Zoom;
        let tab = |harness: &Harness<'_, PdfxiApp>| {
            let app = harness.state();
            let tab = app.state.active_tab().expect("a tab is open");
            (tab.zoom(), tab.view_mode())
        };
        let mut harness = bar_harness(crate::ui::MIN_WINDOW[0], true);
        // Tall enough to show the whole menu; scrolling has its own test.
        harness.set_size(egui::vec2(crate::ui::MIN_WINDOW[0], 900.0));
        harness.run_steps(3);
        for &mode in ViewMode::ALL {
            choose(&mut harness, mode.label());
            assert_eq!(tab(&harness).1, mode);
        }
        for choice in [
            SplitChoice::SideBySide,
            SplitChoice::Stacked,
            SplitChoice::Off,
        ] {
            choose(&mut harness, choice.label());
            assert_eq!(harness.state().split_choice(), choice);
        }
        // At the real minimum the zoom group and full-screen controls are on
        // the bar itself, so More does not hide them. The toolbar has its own
        // `Zoom out`/`Zoom in`, so only the lower half counts (BUG-197).
        for label in ["Zoom", "Zoom out", "Zoom in", "Full screen", "Present"] {
            assert_eq!(
                in_half(&harness, label, true).len(),
                1,
                "{label} must be on the bottom bar at the real minimum"
            );
        }
        for bottom in [true, false] {
            for (label, expected) in [("Zoom in", 1.25), ("Zoom out", 1.0)] {
                if label == "Zoom in" {
                    harness.state_mut().dispatch(AppCommand::ActualSize, None);
                    harness.run_steps(2);
                }
                let at = in_half(&harness, label, bottom)[0].center();
                press_at(&mut harness, at);
                harness.run_steps(2);
                assert_eq!(tab(&harness).0.scale(), Some(expected), "{label} {bottom}");
            }
        }

        // Degenerate width: everything that no longer fits moves into More.
        let mut narrow = bar_harness(260.0, true);
        narrow.set_size(egui::vec2(260.0, 900.0));
        narrow.run_steps(3);
        for (item, expected) in [
            ("Actual size", Some(1.0)),
            ("Zoom in", Some(1.25)),
            ("Zoom out", Some(1.0)),
        ] {
            choose(&mut narrow, item);
            assert_eq!(tab(&narrow).0.scale(), expected, "{item}");
        }
        choose(&mut narrow, "Fit page");
        assert_eq!(tab(&narrow).0, Zoom::FitPage);
        choose(&mut narrow, "Fit width");
        assert_eq!(tab(&narrow).0, Zoom::FitWidth);
        choose(&mut narrow, "Full screen");
        choose(&mut narrow, "Present");
        assert!(narrow.state().is_presenting());
    }

    /// Where `label` is drawn in the lower or the upper half of the window.
    fn in_half(harness: &Harness<'_, PdfxiApp>, label: &str, lower: bool) -> Vec<egui::Rect> {
        let middle = harness.ctx.content_rect().center().y;
        harness
            .query_all_by_label(label)
            .map(|node| node.rect())
            .filter(|rect| (rect.center().y > middle) == lower)
            .collect()
    }

    fn press_at(harness: &mut Harness<'_, PdfxiApp>, pos: egui::Pos2) {
        harness.hover_at(pos);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.step();
        }
    }

    /// Row, text and whether the text was cut, as last drawn.
    fn menu_row(harness: &Harness<'_, PdfxiApp>, label: &str) -> (egui::Rect, egui::Rect, bool) {
        harness
            .ctx
            .data(|data| data.get_temp(egui::Id::new(("pdfxi.menu-row", label))))
            .unwrap_or_else(|| panic!("{label} is drawn"))
    }

    /// BUG-192: a label ran out of its row, so its end could not be clicked.
    /// BUG-191: the More menu took most of the window.
    #[test]
    fn every_bar_menu_is_as_wide_as_its_labels() {
        let zoom = [
            "50%",
            "75%",
            "100%",
            "125%",
            "150%",
            "200%",
            "Fit page",
            "Fit width",
            "Actual size",
        ];
        let layouts: Vec<&str> = ViewMode::ALL.iter().map(|mode| mode.label()).collect();
        let splits: Vec<&str> = SplitChoice::ALL
            .iter()
            .map(|choice| choice.label())
            .collect();
        let more: Vec<&str> = layouts.iter().chain(&splits).copied().collect();
        for scale in [1.0, 1.5, 2.0] {
            for (menu, size, labels, widest) in [
                ("Zoom", [1280.0, 800.0], &zoom[..], 90.0),
                ("Page layout", [1600.0, 800.0], &layouts[..], 155.0),
                ("Split view", [1600.0, 800.0], &splits[..], 105.0),
                ("More view options", [800.0, 400.0], &more[..], 145.0),
                ("More view options", [800.0, 512.0], &more[..], 145.0),
            ] {
                let mut harness = bar_harness(size[0], false);
                harness.set_pixels_per_point(scale);
                harness.run_steps(2);
                harness.set_size(size.into());
                harness.run_steps(3);
                assert_eq!(harness.ctx.content_rect().size(), size.into());
                // A box as narrow as it gets, then one wider than its labels.
                let layout = if scale == 1.0 {
                    ViewMode::SinglePage
                } else {
                    ViewMode::TwoPageContinuous
                };
                harness
                    .state_mut()
                    .dispatch(AppCommand::SetViewMode(layout), None);
                harness.run_steps(2);
                // The test harness gives this position in pixels.
                let button = harness.get_by_label(menu).rect() / scale;
                press_at(&mut harness, button.center());
                harness.run_steps(4);
                let at = format!("{menu} at {size:?} x{scale}");
                let first = menu_row(&harness, labels[0]).0;
                if !menu.starts_with("More") {
                    // The rows reach both edges of a menu as wide as its box.
                    assert!(first.width() >= button.width() - 20.0, "{first:?} in {at}");
                }
                harness.hover_at(first.center());
                for turn in 0..12 {
                    for label in labels {
                        let (row, text, cut) = menu_row(&harness, label);
                        assert!(!cut, "{label} is cut in {at}");
                        assert!(
                            row.contains_rect(text),
                            "{label} {text:?} leaves {row:?}, {at}"
                        );
                        assert_eq!(row.width(), first.width(), "{label} in {at}");
                        assert!(row.width() <= widest, "{label} {row:?} in {at}");
                        assert!(row.right() <= size[0], "{label} {row:?} in {at}");
                    }
                    if turn == 11 {
                        let last = menu_row(&harness, labels[labels.len() - 1]).0;
                        assert!(
                            last.top() >= 0.0 && last.bottom() <= size[1],
                            "{last:?} {at}"
                        );
                    }
                    harness.event(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -120.0),
                        modifiers: egui::Modifiers::NONE,
                    });
                    harness.run_steps(3);
                }
            }
        }
    }

    /// Pictures for the review; set `PDFXI_MENU_SHOTS` to a folder.
    #[test]
    fn bar_menu_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_MENU_SHOTS").map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("pictures");
        let states = [
            ("more", "More view options", [800.0, 512.0]),
            ("layout", "Page layout", [1600.0, 512.0]),
            ("actions", "More toolbar actions", [533.0, 267.0]),
        ];
        for (theme, name) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            for (state, button, size) in states {
                let size = egui::Vec2::from(size);
                let mut harness = bar_harness(size.x, false);
                harness.state_mut().tools_open = false;
                harness.set_size(size);
                harness.run_steps(6);
                let at = harness.get_by_label(button).rect().center();
                let mut app = std::mem::take(harness.state_mut());
                app.set_theme_for_picture(theme);
                let frame = draw_with_scale(&mut app, size, Some(at), 1.5, &mut |app, ctx| {
                    app.frame_ui(ctx);
                });
                write_bmp(&folder.join(format!("{name}-{state}.bmp")), &frame);
            }
        }
    }

    /// BUG-069: the hidden page count and zoom are still readable in More.
    ///
    /// The real minimum keeps both on the bar now, so the hidden-state check
    /// runs on the degenerate 260-point bar where they really overflow.
    #[test]
    fn more_tells_the_page_count_and_zoom_it_hides() {
        let mut harness = bar_harness(260.0, true);
        harness.set_size(egui::vec2(260.0, 900.0));
        harness.state_mut().dispatch(AppCommand::ActualSize, None);
        harness.run_steps(3);
        let button = harness.get_by_label("More view options").rect();
        // A build without PDFium also writes this text on the page.
        let before = harness.query_all_by_label("Page 1 of 2").count();
        harness.get_by_label("More view options").click();
        harness.run_steps(3);
        let after = harness.query_all_by_label("Page 1 of 2").count();
        assert_eq!(after, before + 1, "More tells the page count");
        harness.get_by_label("Zoom 100%");
        let last = harness.get_by_label("Stacked").rect();
        assert!(
            last.bottom() <= button.top(),
            "the menu {last:?} does not cover its button {button:?}"
        );
    }

    /// BUG-069: More opens and answers from the keyboard.
    #[test]
    fn more_menu_works_from_the_keyboard() {
        let mut harness = bar_harness(crate::ui::MIN_WINDOW[0], false);
        harness.get_by_label("More view options").focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        harness.get_by_label("Side by side").focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert!(harness.state().is_split());
        assert!(harness.query_by_label("Side by side").is_none(), "closed");
    }

    /// BUG-069: the window cannot be made too narrow for the bar.
    #[test]
    fn the_window_has_a_minimum_size() {
        let minimum = crate::ui::window_viewport().min_inner_size;
        assert_eq!(minimum, Some(crate::ui::MIN_WINDOW.into()));
    }

    /// The status-line paint record: allocated row, text position, colour.
    fn status_record(ctx: &egui::Context) -> (egui::Rect, egui::Pos2, egui::Color32) {
        ctx.data(|data| data.get_temp(egui::Id::new("pdfxi.status.row")))
            .expect("the status line records its paint")
    }

    /// A harness drawing only the status line, at a real 60 fps step so the
    /// m-slow reveal is observable across frames.
    fn status_harness(message: &str, reduced: bool) -> Harness<'static, PdfxiApp> {
        let mut app = PdfxiApp::new();
        app.status = message.to_owned();
        app.shell_prefs.reduce_motion = reduced;
        Harness::builder()
            .with_size(egui::vec2(480.0, 120.0))
            .with_step_dt(1.0 / 60.0)
            .build_state(
                |ctx, app: &mut PdfxiApp| {
                    crate::design::motion::set_reduced(ctx, app.shell_prefs.reduce_motion);
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            app.status_line_ui(ui, crate::design::Palette::for_mode(app.theme));
                        });
                },
                app,
            )
    }

    /// D-04 review: the status row is a fixed 24 pt allocation; the reveal moves
    /// only the painted text inside it. The old `ui.add_space` implementation
    /// moved the label (and so the row) every frame.
    #[test]
    fn the_status_line_row_stays_fixed_while_the_text_slides() {
        let mut harness = status_harness("Saved edited.pdf", false);
        harness.step();
        let (early_rect, early_pos, _) = status_record(&harness.ctx);
        harness.run_steps(20);
        let (settled_rect, settled_pos, _) = status_record(&harness.ctx);
        assert_eq!(
            early_rect, settled_rect,
            "the status row must not move or resize during the slide"
        );
        assert!(
            (settled_rect.height() - metrics::STATUS_LINE).abs() < 0.5,
            "the row is the 24 pt status line: {:?}",
            settled_rect
        );
        assert!(
            settled_pos.x < early_pos.x,
            "the text must slide left as it reveals: {:?} -> {:?}",
            early_pos,
            settled_pos
        );
        assert!(
            (settled_pos.x - settled_rect.left()).abs() < 0.5,
            "the settled text starts at the row's left edge: {:?} vs {:?}",
            settled_pos,
            settled_rect
        );
    }

    /// D-04 review: the rendered status colour follows the classifier -
    /// `text_muted` for an ordinary result, `danger` for a failure.
    #[test]
    fn the_status_line_paints_info_muted_and_failure_danger() {
        let palette = crate::design::Palette::for_mode(crate::design::ThemeMode::Light);
        for (message, expected) in [
            ("Opened report.pdf", palette.text_muted),
            (
                "Could not save report.pdf: permission denied",
                palette.danger,
            ),
        ] {
            let mut harness = status_harness(message, false);
            harness.run_steps(20);
            assert_eq!(
                status_record(&harness.ctx).2,
                expected,
                "{message:?} painted the wrong colour"
            );
        }
    }

    /// D-04 review: a pixel-level check of the rendered status text. The
    /// strongest glyph pixel in the row must be nearer the classified token
    /// than the other one, so a colour that is recorded but never painted
    /// cannot pass.
    #[test]
    fn the_rendered_status_text_uses_the_classified_colour() {
        use crate::design::ThemeMode;
        use crate::ui::shell::widgets::tests::draw_scene;

        let palette = crate::design::Palette::for_mode(ThemeMode::Light);
        let distance = |a: egui::Color32, b: egui::Color32| {
            let part = |x: u8, y: u8| f32::from(x) - f32::from(y);
            (part(a.r(), b.r()).powi(2) + part(a.g(), b.g()).powi(2) + part(a.b(), b.b()).powi(2))
                .sqrt()
        };
        for (message, expected, other) in [
            ("Opened report.pdf", palette.text_muted, palette.danger),
            (
                "Could not save report.pdf",
                palette.danger,
                palette.text_muted,
            ),
        ] {
            let mut app = PdfxiApp::new();
            app.status = message.to_owned();
            let mut draw = |ui: &mut egui::Ui, _target: &std::cell::Cell<Option<egui::Rect>>| {
                app.status_line_ui(ui, palette);
            };
            let (frame, _) = draw_scene(
                ThemeMode::Light,
                egui::vec2(480.0, 60.0),
                None,
                false,
                8,
                &mut draw,
            );
            // The row is the first 24 points of the central panel.
            let row = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, 24.0));
            let mut strongest = palette.panel;
            let mut best = 1.0_f64;
            for y in (row.top() as usize)..(row.bottom() as usize) {
                for x in (row.left() as usize)..(row.right() as usize) {
                    let pixel = crate::ui::shell::widgets::tests::pixel(
                        &frame,
                        x as f32 + 0.5,
                        y as f32 + 0.5,
                    );
                    let ratio = crate::design::contrast_ratio(pixel, palette.panel);
                    if ratio > best {
                        best = ratio;
                        strongest = pixel;
                    }
                }
            }
            assert!(
                distance(strongest, expected) < distance(strongest, other),
                "{message:?}: the strongest glyph pixel {strongest:?} is not nearer {expected:?}"
            );
        }
    }

    /// D-04 review: the classifier against error strings the app really
    /// produces, including the typed errors assigned to the status line.
    #[test]
    fn status_is_error_flags_real_failure_wording() {
        use crate::open::OpenError;
        use crate::print::PrintModelError;
        use crate::state::AppError;
        use crate::tabs::TabId;

        let failures = [
            AppError::NoActiveTab.to_string(),
            AppError::TabNotFound(TabId::from_u64(7)).to_string(),
            AppError::InvalidTabIndex { index: 3, len: 2 }.to_string(),
            OpenError::Io("os error 5".to_owned()).to_string(),
            OpenError::UnsupportedFormat.to_string(),
            OpenError::Encrypted.to_string(),
            OpenError::EmptyDocument.to_string(),
            OpenError::UnsupportedRenderer.to_string(),
            OpenError::Backend("pdfium load failed".to_owned()).to_string(),
            PrintModelError::InvalidRange("2-".to_owned()).to_string(),
            PrintModelError::EmptySelection.to_string(),
            PrintModelError::InvalidCopies(0).to_string(),
            PrintModelError::InvalidPaper.to_string(),
            pdfxi_document::SessionError::WrongPassword.to_string(),
            pdfxi_document::SessionError::NoPath.to_string(),
            pdfxi_document::SessionError::ExternallyModified {
                path: std::path::PathBuf::from("report.pdf"),
            }
            .to_string(),
            // Producer sentences that are not error-type Display output.
            "Could not save settings: the file is read-only".to_owned(),
            "Render error: page 2 raster failed".to_owned(),
            "The document permissions do not allow modification".to_owned(),
            "The assistant question was not sent: no usable service".to_owned(),
            "Convert failed: the source is not a PDF".to_owned(),
            "Bookmarks: bookmark 'x' has an invalid title".to_owned(),
        ];
        for message in failures {
            assert!(
                status_is_error(&message),
                "{message:?} is a failure and must paint danger"
            );
        }
    }

    /// D-04 review: ordinary results, guidance and warnings stay muted, so the
    /// classifier does not turn the status line red all the time.
    #[test]
    fn status_is_error_keeps_ordinary_results_muted() {
        for message in [
            "Opened report.pdf",
            "Saved",
            "Closed tab 7",
            "Activated tab 7",
            "Zoom: 125%",
            "Find",
            "Selection cleared",
            "Tool: Select",
            "Page 2 of 12",
            "Document properties",
            "App log cleared",
            "Comment added",
            "Bookmark added on page 2",
            "Display name updated",
            "Reduced motion on",
            "No document open",
            "Open a document to search",
            "Unsaved changes in report.pdf; save or discard before closing",
            "The window is too small for two panes",
            "Dropped files are not PDFs",
            "There is no error to diagnose",
            "Copied error details",
            "Connect to OpenCode before asking",
        ] {
            assert!(
                !status_is_error(message),
                "{message:?} is not a failure and must stay muted"
            );
        }
    }
}
