//! Document command bar and the legacy tab strip.

use crate::design::{Icon, Palette, space, viewport};
use crate::ui::{AppCommand, PdfxiApp};
use crate::{MAX_ZOOM, MIN_ZOOM};

use super::capabilities::{FeatureButton, command_bar_features};
use super::widgets::{
    accessible_name, shell_compact_tool_button, shell_icon_button, shell_tool_button,
    shell_tool_button_width, tooltip_text,
};

/// Gap before the page/zoom group, in UI points.
const GROUP_GAP: f32 = 8.0;
/// Size of the two zoom icon buttons in both modes.
///
/// T-0515: 24 points, the same minimum target as every other chrome icon. The
/// labelled bar still fits at 1280 points (`every_toolbar_tool_has_a_label_at_1280`).
const ZOOM_ICON: f32 = 24.0;
/// Space kept between the overflow menu and the window's lower edge.
const OVERFLOW_MENU_MARGIN: f32 = 16.0;
/// Size of the icon-only tool buttons in compact mode (test expectation).
#[cfg(test)]
const COMPACT_ICON: f32 = 32.0;

/// The four horizontal runs the bar paints, in paint order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarGroup {
    /// Open/Print/Undo/Redo plus the extra gap before the page group.
    Primary,
    /// Rotate and Fit/Actual, enabled only when a document is open.
    Page,
    /// Capability-gated feature buttons.
    Features,
    /// Tools/Find/zoom, painted right to left in a single layout.
    Right,
}

/// One control the bar paints, in paint order.
///
/// The width probe and the paint loop both consume the list built by
/// [`bar_items`], so the measured layout and the painted layout cannot drift
/// apart when a control is added, removed or reordered.
enum BarItem {
    /// An extra fixed gap, painted with `ui.add_space`.
    Gap(f32),
    /// A labelled tool button; a 32 pt icon in compact mode.
    Tool {
        group: BarGroup,
        glyph: Icon,
        /// Painted label. Short enough to fit a 1280-point bar.
        painted: &'static str,
        /// Full AccessKit name; may be longer than the painted label.
        label: &'static str,
        hover_text: Option<&'static str>,
        command: AppCommand,
        active: bool,
    },
    /// A fixed-size icon button (zoom).
    Icon {
        group: BarGroup,
        glyph: Icon,
        label: &'static str,
        hover_text: &'static str,
        command: AppCommand,
        /// Size in the labelled bar.
        size: f32,
        /// Size in compact mode.
        compact_size: f32,
        enabled: bool,
    },
}

impl BarItem {
    /// The run this control belongs to.
    fn group(&self) -> BarGroup {
        match self {
            Self::Gap(_) => BarGroup::Primary,
            Self::Tool { group, .. } | Self::Icon { group, .. } => *group,
        }
    }
}

/// Build the command bar's controls in the exact order they are painted.
fn bar_items(
    features: &[FeatureButton],
    can_undo: bool,
    can_redo: bool,
    can_zoom_in: bool,
    can_zoom_out: bool,
    tools_open: bool,
    find_open: bool,
) -> Vec<BarItem> {
    let mut items = Vec::with_capacity(17 + features.len());
    items.push(BarItem::Tool {
        group: BarGroup::Primary,
        glyph: Icon::File,
        painted: "Open",
        label: "Open",
        hover_text: None,
        command: AppCommand::OpenDialog,
        active: false,
    });
    items.push(BarItem::Tool {
        group: BarGroup::Primary,
        glyph: Icon::Print,
        painted: "Print",
        label: "Print",
        hover_text: Some("Print (Ctrl+P)"),
        command: AppCommand::Print,
        active: false,
    });
    if can_undo {
        items.push(BarItem::Tool {
            group: BarGroup::Primary,
            glyph: Icon::Undo,
            painted: "Undo",
            label: "Undo",
            hover_text: Some("Undo (Ctrl+Z)"),
            command: AppCommand::Undo,
            active: false,
        });
    }
    if can_redo {
        items.push(BarItem::Tool {
            group: BarGroup::Primary,
            glyph: Icon::Redo,
            painted: "Redo",
            label: "Redo",
            hover_text: Some("Redo (Ctrl+Y)"),
            command: AppCommand::Redo,
            active: false,
        });
    }
    items.push(BarItem::Gap(GROUP_GAP));
    for (glyph, painted, label, command) in [
        (
            Icon::RotateLeft,
            "Rotate left",
            "Rotate counter-clockwise",
            AppCommand::RotateCounterclockwise,
        ),
        (
            Icon::RotateRight,
            "Rotate right",
            "Rotate clockwise",
            AppCommand::RotateClockwise,
        ),
    ] {
        items.push(BarItem::Tool {
            group: BarGroup::Page,
            glyph,
            painted,
            label,
            hover_text: Some(label),
            command,
            active: false,
        });
    }
    items.push(BarItem::Tool {
        group: BarGroup::Page,
        glyph: Icon::FitPage,
        painted: "Fit",
        label: "Fit",
        hover_text: Some("Fit the page in the window"),
        command: AppCommand::FitPage,
        active: false,
    });
    items.push(BarItem::Tool {
        group: BarGroup::Page,
        glyph: Icon::ActualSize,
        painted: "Actual",
        label: "Actual",
        hover_text: Some("Actual size"),
        command: AppCommand::ActualSize,
        active: false,
    });
    for feature in features {
        items.push(BarItem::Tool {
            group: BarGroup::Features,
            glyph: feature.icon,
            painted: feature.painted,
            label: feature.label,
            hover_text: feature.hover_text,
            command: feature.command.clone(),
            active: false,
        });
    }
    items.push(BarItem::Tool {
        group: BarGroup::Right,
        glyph: Icon::Tools,
        painted: "Tools",
        label: "Tools",
        hover_text: Some("Show or hide the tools panel"),
        command: AppCommand::ToggleTools,
        active: tools_open,
    });
    items.push(BarItem::Tool {
        group: BarGroup::Right,
        glyph: Icon::Search,
        painted: "Find",
        label: "Find",
        hover_text: None,
        command: AppCommand::ToggleFind,
        active: find_open,
    });
    // In a right-to-left layout each subsequent control lands to the left of
    // the previous one: Plus then Minus gives the visual order minus, plus,
    // Find, Tools.
    items.push(BarItem::Icon {
        group: BarGroup::Right,
        glyph: Icon::ZoomIn,
        label: "Zoom in",
        hover_text: "Zoom in",
        command: AppCommand::ZoomIn,
        size: ZOOM_ICON,
        compact_size: ZOOM_ICON,
        enabled: can_zoom_in,
    });
    items.push(BarItem::Icon {
        group: BarGroup::Right,
        glyph: Icon::ZoomOut,
        label: "Zoom out",
        hover_text: "Zoom out",
        command: AppCommand::ZoomOut,
        size: ZOOM_ICON,
        compact_size: ZOOM_ICON,
        enabled: can_zoom_out,
    });
    // The whole Page run is gated by `has_document` through a single
    // `add_enabled_ui` scope at paint time.
    items
}

/// Width the labelled bar needs, measured from the real text galleys and from
/// the same item list the bar paints.
///
/// egui inserts `ui.spacing().item_spacing.x` after every widget in a
/// horizontal layout, in both left-to-right and right-to-left runs. For `N`
/// widgets there are `N - 1` interior gaps: twelve inside the left groups,
/// one where the right-to-left group begins and three inside that group. The
/// trailing gap after the last right-group widget lies outside the bar and
/// does not need room. `ui.add_space` adds only its own amount on top of the
/// item spacing already contributed by the preceding widget, which is why the
/// explicit group gap is counted once here.
fn labelled_bar_width(ui: &egui::Ui, items: &[BarItem]) -> f32 {
    let spacing = ui.spacing().item_spacing.x;
    let mut width = 0.0;
    let mut widgets = 0usize;
    for item in items {
        match item {
            BarItem::Gap(amount) => width += amount,
            BarItem::Tool { painted, .. } => {
                width += shell_tool_button_width(ui, painted);
                widgets += 1;
            }
            BarItem::Icon { size, .. } => {
                width += size;
                widgets += 1;
            }
        }
    }
    width + widgets.saturating_sub(1) as f32 * spacing
}

/// Width the icon-only bar needs, from the same item list the bar paints.
///
/// Tool buttons are the 32 pt compact square and the fixed icon buttons keep
/// their compact size; gaps count as painted. Used to decide when the Compact
/// class needs the overflow menu.
fn compact_bar_width(ui: &egui::Ui, items: &[BarItem]) -> f32 {
    let spacing = ui.spacing().item_spacing.x;
    let mut width = 0.0;
    let mut widgets = 0usize;
    for item in items {
        match item {
            BarItem::Gap(amount) => width += amount,
            BarItem::Tool { .. } => {
                width += 32.0;
                widgets += 1;
            }
            BarItem::Icon { compact_size, .. } => {
                width += compact_size;
                widgets += 1;
            }
        }
    }
    width + widgets.saturating_sub(1) as f32 * spacing
}

impl PdfxiApp {
    /// The document command bar: only controls backed by a real command.
    ///
    /// The full labelled layout needs more than a 1600x1000 window at 1.5x
    /// DPI (1066 UI points). Before painting, the bar measures that layout
    /// from the actual label galleys *and* every horizontal gap egui paints.
    /// If it does not fit, every tool button becomes an icon-only 32 pt
    /// button with the same accessible name and a full-label tooltip; no
    /// action is hidden behind a popup or a scroll area. When the labels fit,
    /// the painted bar is the original labelled one.
    ///
    /// DESIGN.md 8.1 additionally forces the icon-only layout in the Minimum
    /// class (below 992 points), where the narrow window cannot carry labels
    /// even if a particular label set happened to measure short.
    pub(crate) fn document_bar_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        let has_document = self.state.active_tab().is_some();
        let scale = self.state.active_tab().and_then(|tab| tab.zoom().scale());
        // A fit zoom has no explicit scale and can still step into a custom
        // zoom. Only the hard 10%/800% clamps (or no document) disable a button.
        let can_zoom_out = has_document && scale.is_none_or(|value| value > MIN_ZOOM + 1e-4);
        let can_zoom_in = has_document && scale.is_none_or(|value| value < MAX_ZOOM - 1e-4);
        let can_undo = self.can_undo();
        let can_redo = self.can_redo();
        let features = command_bar_features(self.capabilities);
        let items = bar_items(
            &features,
            can_undo,
            can_redo,
            can_zoom_in,
            can_zoom_out,
            self.tools_open,
            self.find_open,
        );
        // A 4-point gap (the spacing scale's tight stack) keeps the labelled
        // bar inside a 1920-wide screen at 150% (1280 points) even after the
        // first edit adds Undo and Redo (BUG-074 review). The panel frame
        // itself spends 24 points, so the available width is 1256.
        ui.spacing_mut().item_spacing.x = space::S4;
        // Minimum (800-991) is icon-only by class; Narrow and above use the
        // measured rule so labels stay when they fit (DESIGN.md 8.1).
        let class = viewport::ViewportClass::from_width(ui.ctx().content_rect().width());
        let compact = matches!(
            class,
            viewport::ViewportClass::Compact | viewport::ViewportClass::Minimum
        ) || labelled_bar_width(ui, &items) > ui.available_width();
        // Below the product minimum even the icon row can overflow (533 points
        // has ~509 usable). The bar never wraps to a second row: the primary and
        // right runs stay, and the page/feature runs move into one accessible
        // overflow menu. Every moved control keeps its label, tooltip and
        // dispatch there.
        let overflow: Vec<&BarItem> =
            if compact && compact_bar_width(ui, &items) > ui.available_width() {
                items
                    .iter()
                    .filter(|item| matches!(item.group(), BarGroup::Page | BarGroup::Features))
                    .collect()
            } else {
                Vec::new()
            };

        // One painter for every item. A labelled button keeps its current
        // hover text (often none); when the bar has collapsed to icons, every
        // button gains a tooltip — the existing hint if it had one, else the
        // full label — so an icon-only action still reads clearly and keeps
        // its shortcut hint. The local closure lives here, beside the
        // dispatches, because the no-dead-controls gate requires a control's
        // constructor and its dispatch to share a function: a separate
        // module-level factory has no dispatch of its own and would be
        // flagged.
        let mut paint = |ui: &mut egui::Ui, item: &BarItem| match item {
            BarItem::Gap(amount) => ui.add_space(*amount),
            BarItem::Tool {
                glyph,
                painted,
                label,
                hover_text,
                command,
                active,
                ..
            } => {
                let response = if compact {
                    shell_compact_tool_button(ui, palette, *glyph, label, *active)
                } else {
                    let response = shell_tool_button(ui, palette, *glyph, painted, *active);
                    if painted != label {
                        accessible_name(&response, label);
                    }
                    response
                };
                let response = if compact {
                    match hover_text {
                        Some(text) => response.on_hover_text(tooltip_text(ui, text)),
                        None => response.on_hover_text(tooltip_text(ui, label)),
                    }
                } else {
                    match hover_text {
                        Some(text) => response.on_hover_text(tooltip_text(ui, text)),
                        None => response,
                    }
                };
                if response.clicked() {
                    self.dispatch(command.clone(), Some(ui.ctx()));
                }
            }
            BarItem::Icon {
                glyph,
                label,
                hover_text,
                command,
                size,
                compact_size,
                enabled,
                ..
            } => {
                let size = if compact { *compact_size } else { *size };
                let mut paint_icon = |ui: &mut egui::Ui| {
                    if shell_icon_button(ui, palette, *glyph, size, label)
                        .on_hover_text(tooltip_text(ui, hover_text))
                        .clicked()
                    {
                        self.dispatch(command.clone(), Some(ui.ctx()));
                    }
                };
                if *enabled {
                    paint_icon(ui);
                } else {
                    ui.add_enabled_ui(false, |ui| paint_icon(ui));
                }
            }
        };

        // A click in the overflow menu dispatches after the row is painted, so
        // the `paint` closure's borrow of `self` has ended.
        let mut overflow_choice: Option<AppCommand> = None;

        ui.horizontal_centered(|ui| {
            for item in items
                .iter()
                .filter(|item| item.group() == BarGroup::Primary)
            {
                if !overflow.is_empty() && matches!(item, BarItem::Gap(_)) {
                    continue;
                }
                paint(ui, item);
            }
            if overflow.is_empty() {
                ui.add_enabled_ui(has_document, |ui| {
                    for item in items.iter().filter(|item| item.group() == BarGroup::Page) {
                        paint(ui, item);
                    }
                });
                for item in items
                    .iter()
                    .filter(|item| item.group() == BarGroup::Features)
                {
                    paint(ui, item);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for item in items.iter().filter(|item| item.group() == BarGroup::Right) {
                    paint(ui, item);
                }
                if !overflow.is_empty() {
                    let trigger = shell_compact_tool_button(
                        ui,
                        palette,
                        Icon::Ellipsis,
                        "More toolbar actions",
                        false,
                    )
                    .on_hover_text(tooltip_text(ui, "More toolbar actions"));
                    // The menu only opens downward, so it may use the space
                    // below its button and scrolls the rest (BUG-198).
                    let below = egui::Popup::menu(&trigger)
                        .align(egui::RectAlign::BOTTOM_START)
                        .align_alternatives(&[]);
                    below.show(|ui| {
                        let labels = overflow.iter().filter_map(|item| match item {
                            BarItem::Tool { label, .. } => Some(*label),
                            _ => None,
                        });
                        let tallest = ui.ctx().content_rect().bottom()
                            - trigger.rect.bottom()
                            - OVERFLOW_MENU_MARGIN;
                        super::widgets::shell_menu_body(ui, tallest, labels, |ui| {
                            for item in &overflow {
                                let BarItem::Tool {
                                    label,
                                    hover_text,
                                    command,
                                    ..
                                } = item
                                else {
                                    continue;
                                };
                                let enabled = has_document || item.group() != BarGroup::Page;
                                let row = ui
                                    .add_enabled_ui(enabled, |ui| {
                                        super::widgets::shell_menu_item(ui, palette, label, false)
                                    })
                                    .inner;
                                // Same fallback as the compact bar: the
                                // existing hint when there is one, else the
                                // full label, so every moved control keeps a
                                // tooltip.
                                let row = row
                                    .on_hover_text(tooltip_text(ui, hover_text.unwrap_or(label)));
                                if row.clicked() {
                                    overflow_choice = Some(command.clone());
                                    ui.close();
                                }
                            }
                        });
                    });
                }
            });
        });
        if let Some(command) = overflow_choice {
            self.dispatch(command, Some(ui.ctx()));
        }
    }

    /// Render the legacy document tab strip (kept for headless layout tests).
    #[allow(dead_code)]
    pub(crate) fn tabs_ui(&mut self, ui: &mut egui::Ui) {
        let snapshot = self.tab_strip_snapshot();
        if snapshot.is_empty() {
            ui.label("No documents open");
            return;
        }
        let mut activate = None;
        let mut close = None;
        ui.horizontal_wrapped(|ui| {
            for (id, label, is_active) in snapshot {
                if ui.selectable_label(is_active, label).clicked() {
                    activate = Some(id);
                }
                if ui.small_button("-").clicked() {
                    close = Some(id);
                }
            }
        });
        if let Some(id) = activate {
            self.dispatch(AppCommand::ActivateTab(id), Some(ui.ctx()));
        }
        if let Some(id) = close {
            self.dispatch(AppCommand::CloseTab(id), Some(ui.ctx()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::Zoom;
    use crate::design::metrics;
    use crate::ui::shell::capabilities::{Capabilities, RailItem};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    fn app_with_zoom(scale: f32) -> PdfxiApp {
        let mut app = PdfxiApp::new();
        app.state.open_tab("document.pdf");
        app.state
            .set_zoom(Zoom::custom(scale))
            .expect("the tab was just opened");
        app
    }

    /// Both zoom buttons drive the same commands as the bottom bar and report
    /// the new zoom in the status line.
    #[test]
    fn top_bar_zoom_buttons_are_next_to_find_and_dispatch() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1200.0, 120.0))
            .build_state(
                |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let palette = Palette::for_mode(app.theme);
                        app.document_bar_ui(ui, palette);
                    });
                },
                app_with_zoom(1.0),
            );
        harness.run();

        assert!(
            !harness
                .get_by_label("Zoom out")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            !harness
                .get_by_label("Zoom in")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("Zoom in").click();
        harness.run();
        assert_eq!(
            harness
                .state()
                .state()
                .active_tab()
                .and_then(|tab| tab.zoom().scale()),
            Some(1.25),
            "one plus click steps the zoom by 0.25"
        );
        assert!(harness.state().status().contains("Zoom in"));
        assert!(harness.state().status().contains("125%"));

        harness.get_by_label("Zoom out").click();
        harness.run();
        assert_eq!(
            harness
                .state()
                .state()
                .active_tab()
                .and_then(|tab| tab.zoom().scale()),
            Some(1.0),
            "one minus click reverses the step"
        );
        assert!(harness.state().status().contains("Zoom out"));
    }

    /// The buttons are genuinely disabled in the accessibility tree at the
    /// 10% / 800% clamps, not merely painted grey.
    #[test]
    fn top_bar_zoom_buttons_disable_at_the_clamps() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1200.0, 120.0))
            .build_state(
                |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let palette = Palette::for_mode(app.theme);
                        app.document_bar_ui(ui, palette);
                    });
                },
                app_with_zoom(MAX_ZOOM),
            );
        harness.run();

        assert!(
            harness
                .get_by_label("Zoom in")
                .accesskit_node()
                .is_disabled(),
            "plus must be disabled at 800%"
        );
        assert!(
            !harness
                .get_by_label("Zoom out")
                .accesskit_node()
                .is_disabled(),
            "minus stays enabled at 800%"
        );

        harness
            .state_mut()
            .state
            .set_zoom(Zoom::custom(MIN_ZOOM))
            .expect("the tab is still open");
        harness.run();

        assert!(
            harness
                .get_by_label("Zoom out")
                .accesskit_node()
                .is_disabled(),
            "minus must be disabled at 10%"
        );
        assert!(
            !harness
                .get_by_label("Zoom in")
                .accesskit_node()
                .is_disabled(),
            "plus stays enabled at 10%"
        );
    }

    #[test]
    fn top_bar_zoom_buttons_are_disabled_without_a_document() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1200.0, 120.0))
            .build_state(
                |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let palette = Palette::for_mode(app.theme);
                        app.document_bar_ui(ui, palette);
                    });
                },
                PdfxiApp::new(),
            );
        harness.run();

        assert!(!harness.get_by_label("Find").accesskit_node().is_disabled());
        assert!(
            harness
                .get_by_label("Zoom out")
                .accesskit_node()
                .is_disabled(),
            "no document means nothing to zoom out of"
        );
        assert!(
            harness
                .get_by_label("Zoom in")
                .accesskit_node()
                .is_disabled(),
            "no document means nothing to zoom into"
        );
    }

    /// Explicit geometry assertion: one row, no overlap, 22 pt icon buttons,
    /// and the visual order Zoom out, Zoom in, Find at both widths.
    #[test]
    fn top_bar_zoom_buttons_keep_find_adjacent() {
        for width in [1024.0, 1440.0] {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(width, 120.0))
                .build_state(
                    |ctx, app| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let palette = Palette::for_mode(app.theme);
                            app.document_bar_ui(ui, palette);
                        });
                    },
                    app_with_zoom(1.0),
                );
            harness.run();

            let zoom_out = harness.get_by_label("Zoom out").rect();
            let zoom_in = harness.get_by_label("Zoom in").rect();
            let find = harness.get_by_label("Find").rect();
            assert!(
                (zoom_out.center().y - find.center().y).abs() < 1.0
                    && (zoom_in.center().y - find.center().y).abs() < 1.0,
                "all three controls must share one row at {width}: {zoom_out:?} {zoom_in:?} {find:?}"
            );
            assert!(
                zoom_out.left() < zoom_in.left() && zoom_in.left() < find.left(),
                "left-to-right order must be Zoom out, Zoom in, Find at {width}: \
                 zoom_out={zoom_out:?} zoom_in={zoom_in:?} find={find:?}"
            );
            assert!(
                zoom_out.right() <= zoom_in.left() + 0.5 && zoom_in.right() <= find.left() + 0.5,
                "the controls must not overlap at {width}"
            );
            assert!(
                find.left() - zoom_in.right() < 16.0,
                "the zoom group must stay immediately next to Find at {width}"
            );
            for (label, rect) in [("Zoom out", zoom_out), ("Zoom in", zoom_in)] {
                assert!(
                    (rect.width() - ZOOM_ICON).abs() < 0.5
                        && (rect.height() - ZOOM_ICON).abs() < 0.5,
                    "{label} must be a {ZOOM_ICON} pt icon button at {width}: {rect:?}"
                );
            }
        }
    }

    /// Every control the bar draws for a fully capable app with a document.
    const BAR_BUTTONS: [&str; 17] = [
        "Open",
        "Print",
        "Rotate counter-clockwise",
        "Rotate clockwise",
        "Fit",
        "Actual",
        "Edit",
        "Comment",
        "Highlight",
        "Request signature",
        "Organize",
        "Export",
        "AI Assistant",
        "Zoom out",
        "Zoom in",
        "Find",
        "Tools",
    ];

    /// The same bar after the first edit, when Undo and Redo join the row.
    const EDITED_BAR_BUTTONS: [&str; 19] = [
        "Open",
        "Print",
        "Undo",
        "Redo",
        "Rotate counter-clockwise",
        "Rotate clockwise",
        "Fit",
        "Actual",
        "Edit",
        "Comment",
        "Highlight",
        "Request signature",
        "Organize",
        "Export",
        "AI Assistant",
        "Zoom out",
        "Zoom in",
        "Find",
        "Tools",
    ];

    fn fixture_app() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf");
        let outcome = app.open_document(&path);
        assert!(
            matches!(outcome, crate::OpenOutcome::Opened { .. }),
            "the fixture must open: {outcome:?}"
        );
        app
    }

    /// An edited document: two revisions then one undo leaves both Undo and
    /// Redo enabled, which is the state the review measured.
    fn edited_app() -> PdfxiApp {
        let mut app = fixture_app();
        app.set_active_document_title("Edited once")
            .expect("the first edit");
        app.set_active_document_title("Edited twice")
            .expect("the second edit");
        app.undo_document().expect("undo the second edit");
        assert!(app.can_undo(), "the first edit is still undoable");
        assert!(app.can_redo(), "the second edit is redoable");
        app
    }

    /// Render the real bar in a harness and collect each accessible button's
    /// painted rect.
    ///
    /// The frame is the app's own `shell_panel_frame(…, 14)` (28 points of
    /// horizontal inset), not `CentralPanel::default`, so the measured width
    /// is the width the app really has (BUG-074 review).
    fn bar_rects_with(
        app: PdfxiApp,
        width: f32,
        height: f32,
        pixels_per_point: f32,
        labels: &[&'static str],
    ) -> Vec<(&'static str, egui::Rect)> {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(width, height))
            .with_pixels_per_point(pixels_per_point)
            .build_state(
                |ctx, app| {
                    let palette = Palette::for_mode(app.theme);
                    egui::CentralPanel::default()
                        .frame(crate::ui::shell::widgets::shell_panel_frame(palette, 14))
                        .show(ctx, |ui| {
                            app.document_bar_ui(ui, palette);
                        });
                },
                app,
            );
        harness.run();
        labels
            .iter()
            .map(|label| (*label, harness.get_by_label(label).rect()))
            .collect()
    }

    fn bar_rects(width: f32, height: f32) -> Vec<(&'static str, egui::Rect)> {
        bar_rects_with(app_with_zoom(1.0), width, height, 1.0, &BAR_BUTTONS)
    }

    /// T-0515: both zoom icon buttons are 24-point targets at the widest bar.
    #[test]
    fn zoom_icons_meet_the_24_point_target() {
        let rects = bar_rects_with(
            app_with_zoom(1.0),
            1280.0,
            48.0,
            1.0,
            &["Zoom in", "Zoom out"],
        );
        for (label, rect) in rects {
            assert!(
                rect.width() >= 23.5 && rect.height() >= 23.5,
                "{label} target is {rect:?}"
            );
        }
    }

    fn edited_bar_rects(width: f32, height: f32) -> Vec<(&'static str, egui::Rect)> {
        bar_rects_with(edited_app(), width, height, 1.0, &EDITED_BAR_BUTTONS)
    }

    /// All buttons visible, inside the bar and clear of each other.
    fn assert_no_overlap(width: f32, height: f32, rects: &[(&str, egui::Rect)]) {
        let bar = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(width, height));
        for (label, rect) in rects {
            assert!(
                rect.width() > 0.0 && rect.height() > 0.0,
                "{label} has no visible area: {rect:?}"
            );
            assert!(
                rect.min.x >= bar.min.x - 0.5
                    && rect.min.y >= bar.min.y - 0.5
                    && rect.max.x <= bar.max.x + 0.5
                    && rect.max.y <= bar.max.y + 0.5,
                "{label} escapes the bar: {rect:?} outside {bar:?}"
            );
        }
        for (index, (left_label, left)) in rects.iter().enumerate() {
            for (right_label, right) in rects.iter().skip(index + 1) {
                let overlap = left.intersect(*right);
                assert!(
                    overlap.width() <= 0.5 || overlap.height() <= 0.5,
                    "{left_label} and {right_label} overlap: {left:?} vs {right:?}"
                );
            }
        }
    }

    /// DESIGN.md 8.1: the Minimum class is icon-only even when a sparse bar
    /// would otherwise fit labels; Standard with the same controls keeps them.
    #[test]
    fn minimum_class_forces_the_icon_only_bar() {
        use crate::ui::Capabilities;

        let sparse = || {
            let mut app = app_with_zoom(1.0);
            app.capabilities = Capabilities::none();
            app
        };
        let compact = bar_rects_with(
            sparse(),
            800.0,
            48.0,
            1.0,
            &["Open", "Print", "Tools", "Find"],
        );
        for (label, rect) in compact {
            assert!(
                (rect.width() - 32.0).abs() < 0.5,
                "{label} must stay a 32 pt icon at the Minimum class: {rect:?}"
            );
        }
        let labelled = bar_rects_with(
            sparse(),
            1280.0,
            48.0,
            1.0,
            &["Open", "Print", "Tools", "Find"],
        );
        for (label, rect) in labelled {
            assert!(
                rect.width() > 32.5,
                "{label} must keep its label at Standard: {rect:?}"
            );
        }
    }

    /// BUG-009: the 1066 UI points of a 1600x1000 window at 1.5x DPI used to
    /// make AI Assistant paint under Tools and clip Tools at the right edge.
    #[test]
    fn command_bar_does_not_overlap_at_1066_points() {
        let rects = bar_rects(1066.0, 48.0);
        assert_eq!(rects.len(), BAR_BUTTONS.len());
        assert_no_overlap(1066.0, 48.0, &rects);
    }

    /// BUG-074 review: distinct icons across every chrome surface, keyed by
    /// the command each control dispatches (rail destinations that mirror a
    /// feature use that feature's key). This is the full list of painted icon
    /// uses: command bar, bottom bar, rail, tools rows and side-panel actions.
    #[test]
    fn every_chrome_command_has_one_unique_icon() {
        use crate::ui::shell::capabilities::{rail_items, tool_rows};
        use std::collections::HashMap;

        let mut uses: Vec<(String, Icon)> = Vec::new();
        let features = command_bar_features(Capabilities::available());
        for item in bar_items(&features, true, true, true, true, false, false) {
            match item {
                BarItem::Tool { glyph, command, .. } | BarItem::Icon { glyph, command, .. } => {
                    uses.push((command.label().to_owned(), glyph))
                }
                BarItem::Gap(_) => {}
            }
        }
        for item in rail_items(Capabilities::available()) {
            let key = match item {
                // The rail entry is the same feature as the command-bar tile.
                RailItem::Comments => "comment".to_owned(),
                RailItem::AiAssistant => "ai-assistant".to_owned(),
                other => format!("rail:{}", other.label()),
            };
            uses.push((key, item.icon()));
        }
        for row in tool_rows() {
            uses.push((row.command.label().to_owned(), row.icon));
        }
        for (key, icon) in [
            (
                AppCommand::PreviousPage.label(),
                crate::ui::shell::bottom_bar::ICON_PREVIOUS_PAGE,
            ),
            (
                AppCommand::NextPage.label(),
                crate::ui::shell::bottom_bar::ICON_NEXT_PAGE,
            ),
            (
                AppCommand::ZoomOut.label(),
                crate::ui::shell::bottom_bar::ICON_ZOOM_OUT,
            ),
            (
                AppCommand::ZoomIn.label(),
                crate::ui::shell::bottom_bar::ICON_ZOOM_IN,
            ),
            (
                AppCommand::ToggleFullscreen.label(),
                crate::ui::shell::bottom_bar::ICON_FULLSCREEN,
            ),
            (
                AppCommand::StartPresentation.label(),
                crate::ui::shell::bottom_bar::ICON_PRESENT,
            ),
            // Side-panel actions.
            (
                AppCommand::RefreshLibrary.label(),
                crate::ui::shell::side_panel::ICON_REFRESH,
            ),
            (
                AppCommand::PageMenu.label(),
                crate::ui::shell::side_panel::ICON_PAGE_MENU,
            ),
            (
                AppCommand::AddPage.label(),
                crate::ui::shell::side_panel::ICON_ADD_PAGE,
            ),
            (
                AppCommand::ToggleGrid.label(),
                crate::ui::shell::side_panel::ICON_TOGGLE_GRID,
            ),
        ] {
            uses.push((key.to_owned(), icon));
        }

        let mut by_icon: HashMap<Icon, String> = HashMap::new();
        let mut by_command: HashMap<String, Icon> = HashMap::new();
        for (key, icon) in uses {
            if let Some(previous) = by_icon.insert(icon, key.clone()) {
                assert_eq!(
                    previous, key,
                    "commands {previous:?} and {key:?} share icon {icon:?}"
                );
            }
            if let Some(previous) = by_command.insert(key.clone(), icon) {
                assert_eq!(
                    previous, icon,
                    "command {key:?} uses two icons: {previous:?} and {icon:?}"
                );
            }
        }
    }

    /// BUG-074: every toolbar command has its own glyph. The icon-only and
    /// labelled layouts share this list, so a duplicate is caught before it can
    /// appear in either tooltip.
    #[test]
    fn toolbar_commands_have_distinct_icon_ids() {
        let features = command_bar_features(Capabilities::available());
        let items = bar_items(&features, true, true, true, true, false, false);
        let mut glyphs = std::collections::HashMap::new();
        let mut painted = 0usize;
        for item in &items {
            let (glyph, label) = match item {
                BarItem::Tool { glyph, label, .. } | BarItem::Icon { glyph, label, .. } => {
                    (*glyph, *label)
                }
                BarItem::Gap(_) => continue,
            };
            painted += 1;
            if let Some(previous) = glyphs.insert(glyph, label) {
                panic!(
                    "toolbar commands {previous:?} and {label:?} share icon {glyph:?}; \
                     every command needs a distinct icon id"
                );
            }
        }
        assert_eq!(
            glyphs.len(),
            painted,
            "the distinct-icon map must cover every painted command"
        );
    }

    /// BUG-074 review: every tool command (the zoom pair is the conventional
    /// icon control) paints its label at 1280 points on an edited document,
    /// where Undo and Redo are already in the row. The panel frame spends 28
    /// points, so this is the real 1252-point bar.
    #[test]
    fn every_toolbar_tool_has_a_label_at_1280() {
        let rects = edited_bar_rects(1280.0, 56.0);
        assert_eq!(
            rects.len(),
            EDITED_BAR_BUTTONS.len(),
            "every edited-document control must be reachable"
        );
        assert_no_overlap(1280.0, 56.0, &rects);
        for (label, rect) in &rects {
            if *label == "Zoom out" || *label == "Zoom in" {
                continue;
            }
            assert!(
                rect.width() > 32.5,
                "{label} must paint its label at 1280 with Undo/Redo, got {rect:?}"
            );
        }
    }

    /// The same guarantee at a 1.25 display scale, which the earlier tests did
    /// not cover. Font metrics round differently at 1.25, so the row must still
    /// fit after the first edit.
    #[test]
    fn every_toolbar_tool_has_a_label_at_125_percent_scale() {
        let rects = bar_rects_with(edited_app(), 1280.0, 56.0, 1.25, &EDITED_BAR_BUTTONS);
        for (label, rect) in &rects {
            if *label == "Zoom out" || *label == "Zoom in" {
                continue;
            }
            assert!(
                rect.width() > 32.5,
                "{label} must paint its label at 1280 points at 1.25x, got {rect:?}"
            );
        }
    }

    /// BUG-074: at a 1920-wide screen at 150% (1280 points) the labels fit.
    /// The old 40-point button padding plus the wider font pushed the bar into
    /// compact mode even though there was room.
    #[test]
    fn command_bar_keeps_full_labels_at_1280() {
        let rects = bar_rects(1280.0, 48.0);
        assert_no_overlap(1280.0, 48.0, &rects);
        for label in ["Open", "Print", "Edit", "Request signature", "Tools"] {
            let (_, rect) = rects
                .iter()
                .find(|(name, _)| *name == label)
                .unwrap_or_else(|| panic!("missing {label} button"));
            assert!(
                rect.width() > 32.5,
                "{label} must keep its label at 1280, not collapse to a 32 pt icon: {rect:?}"
            );
        }
    }

    /// The labelled bar is still the default when the window is wide enough.
    ///
    /// 1440 UI points is a real 1920x1200 window at 1.5x DPI with room to
    /// spare.
    #[test]
    fn command_bar_keeps_full_labels_when_they_fit() {
        let rects = bar_rects(1440.0, 48.0);
        assert_no_overlap(1440.0, 48.0, &rects);
        for label in ["Open", "Print", "Edit", "Tools"] {
            let (_, rect) = rects
                .iter()
                .find(|(name, _)| *name == label)
                .unwrap_or_else(|| panic!("missing {label} button"));
            assert!(
                rect.width() > 32.5,
                "{label} must keep its label at 1440, not collapse to a 32 pt icon: {rect:?}"
            );
        }
    }

    /// Collapsing labels must not cost an action or its accessible name: every
    /// command is still queryable by its full label, and the tool buttons are
    /// 32 pt icons while the zoom pair stays 24 pt.
    #[test]
    fn command_bar_preserves_accessible_names_in_compact_mode() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1066.0, 48.0))
            .build_state(
                |ctx, app| {
                    let palette = Palette::for_mode(app.theme);
                    egui::CentralPanel::default()
                        .frame(crate::ui::shell::widgets::shell_panel_frame(palette, 12))
                        .show(ctx, |ui| {
                            app.document_bar_ui(ui, palette);
                        });
                },
                app_with_zoom(1.0),
            );
        harness.run();

        for label in BAR_BUTTONS {
            harness.get_by_role_and_label(egui::accesskit::Role::Button, label);
        }
        for label in [
            "Open",
            "Print",
            "Fit",
            "Actual",
            "Edit",
            "Comment",
            "Highlight",
            "Request signature",
            "Organize",
            "Export",
            "AI Assistant",
            "Find",
            "Tools",
        ] {
            let rect = harness.get_by_label(label).rect();
            assert!(
                (rect.width() - 32.0).abs() < 0.5 && (rect.height() - 32.0).abs() < 0.5,
                "{label} must be a 32 pt compact button at 1066: {rect:?}"
            );
        }
        for label in ["Zoom out", "Zoom in"] {
            let rect = harness.get_by_label(label).rect();
            assert!(
                (rect.width() - ZOOM_ICON).abs() < 0.5 && (rect.height() - ZOOM_ICON).abs() < 0.5,
                "{label} must stay a {ZOOM_ICON} pt icon at 1066: {rect:?}"
            );
        }
    }

    /// BUG-013: the top-bar tile read "Sign" even though it opens the card that
    /// holds the signature-request form. Both layouts must expose the
    /// "Request signature" name and its explanation, and no control may still
    /// be called "Sign".
    #[test]
    fn command_bar_names_the_signing_tile_request_signature() {
        for width in [1066.0, 1440.0] {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(width, 120.0))
                .build_state(
                    |ctx, app| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let palette = Palette::for_mode(app.theme);
                            app.document_bar_ui(ui, palette);
                        });
                    },
                    app_with_zoom(1.0),
                );
            harness.run();

            let tile =
                harness.get_by_role_and_label(egui::accesskit::Role::Button, "Request signature");
            assert!(
                harness.query_by_label("Sign").is_none(),
                "the old Sign tile must not be drawn at {width}"
            );

            tile.hover();
            harness.run();
            harness.get_by_label("Request a signature from a recipient");
        }
    }

    /// BUG-009 reviewer follow-up: Fit, Actual and the two rotate buttons live
    /// inside `add_enabled_ui(has_document)`, so in the labelled bar they must
    /// be disabled in the accessibility tree (and painted muted) without a
    /// document, while Open, Print and Find stay enabled. With a document the
    /// page controls are enabled again. This is the labelled counterpart of
    /// the compact-bar disabled-state fix in `shell_compact_tool_button`.
    #[test]
    fn labelled_toolbar_reports_real_disabled_state() {
        let render = |app: PdfxiApp| {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(1440.0, 48.0))
                .build_state(
                    |ctx, app| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let palette = Palette::for_mode(app.theme);
                            app.document_bar_ui(ui, palette);
                        });
                    },
                    app,
                );
            harness.run();
            harness
        };

        // 1440 UI points keeps the full labels, so these are the labelled
        // buttons drawn by `shell_tool_button`, not the compact icons.
        let empty = render(PdfxiApp::new());
        for label in [
            "Fit",
            "Actual",
            "Rotate counter-clockwise",
            "Rotate clockwise",
        ] {
            assert!(
                empty.get_by_label(label).accesskit_node().is_disabled(),
                "{label} must be AccessKit-disabled with no document"
            );
        }
        for label in ["Open", "Print", "Find"] {
            assert!(
                !empty.get_by_label(label).accesskit_node().is_disabled(),
                "{label} must stay enabled with no document"
            );
        }

        let with_document = render(app_with_zoom(1.0));
        for label in [
            "Fit",
            "Actual",
            "Rotate counter-clockwise",
            "Rotate clockwise",
        ] {
            assert!(
                !with_document
                    .get_by_label(label)
                    .accesskit_node()
                    .is_disabled(),
                "{label} must be enabled with a document open"
            );
        }
    }

    /// BUG-009 follow-up: the old width probe counted button widths and the
    /// explicit group gap but not egui's `item_spacing.x` between the roughly
    /// sixteen widgets, leaving a band of window widths where the bar chose
    /// labels that then overlapped or clipped. Sweep the whole transition and
    /// prove the real painted bar never overlaps at any of these widths.
    #[test]
    fn command_bar_never_overlaps_across_the_transition() {
        let widths = [
            1066.0, 1100.0, 1140.0, 1160.0, 1180.0, 1200.0, 1220.0, 1240.0, 1280.0, 1360.0, 1440.0,
        ];
        for width in widths {
            let rects = bar_rects(width, 48.0);
            assert_eq!(
                rects.len(),
                BAR_BUTTONS.len(),
                "wrong accessible control count at {width}"
            );
            assert_no_overlap(width, 48.0, &rects);
        }

        // The sweep endpoints must stay in their intended modes: the narrow
        // window is fully compact, the wide one keeps the full labels.
        let narrow = bar_rects(1066.0, 48.0);
        for (label, rect) in &narrow {
            if *label == "Zoom out" || *label == "Zoom in" {
                assert!(
                    (rect.width() - ZOOM_ICON).abs() < 0.5,
                    "{label} must stay a {ZOOM_ICON} pt icon at 1066: {rect:?}"
                );
            } else {
                assert!(
                    (rect.width() - COMPACT_ICON).abs() < 0.5,
                    "{label} must be a 32 pt compact button at 1066: {rect:?}"
                );
            }
        }
        let wide = bar_rects(1440.0, 48.0);
        for label in ["Open", "Print", "Edit", "Tools"] {
            let (_, rect) = wide
                .iter()
                .find(|(name, _)| *name == label)
                .unwrap_or_else(|| panic!("missing {label} button"));
            assert!(
                rect.width() > 32.5,
                "{label} must keep its label at 1440: {rect:?}"
            );
        }
    }

    /// Every painted button rect in the real bar at `width`.
    fn painted_button_rects(width: f32, height: f32) -> Vec<egui::Rect> {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(width, height))
            .build_state(
                |ctx, app| {
                    let palette = Palette::for_mode(app.theme);
                    egui::TopBottomPanel::top("bar")
                        .exact_height(metrics::TOOL_BAR)
                        .frame(crate::ui::shell::widgets::shell_panel_frame(palette, 12))
                        .show(ctx, |ui| app.document_bar_ui(ui, palette));
                },
                app_with_zoom(1.0),
            );
        harness.run_steps(2);
        harness
            .query_all_by_role(egui::accesskit::Role::Button)
            .map(|node| node.rect())
            .collect()
    }

    /// D-03 review: at the Compact size (533x267) the icon row used to paint
    /// its right run over the feature icons. Every painted button now stays
    /// inside the window and clear of every other one - at Compact, Minimum and
    /// Standard - and the bar never wraps to a second row.
    #[test]
    fn command_bar_controls_never_overlap_at_any_viewport_class() {
        for (width, height) in [
            (533.0_f32, 267.0_f32),
            (800.0, 512.0),
            (1024.0, 768.0),
            (1280.0, 800.0),
        ] {
            let rects = painted_button_rects(width, height);
            assert!(!rects.is_empty(), "{width}: no control was painted");
            let window = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(width, height));
            for rect in &rects {
                assert!(
                    window.contains_rect(*rect),
                    "{width}x{height}: control {rect:?} escapes the window {window:?}"
                );
                assert!(
                    rect.width() > 0.0 && rect.height() > 0.0,
                    "{width}: control {rect:?} has no area"
                );
            }
            for (index, left) in rects.iter().enumerate() {
                for right in rects.iter().skip(index + 1) {
                    let overlap = left.intersect(*right);
                    assert!(
                        overlap.width() <= 0.5 || overlap.height() <= 0.5,
                        "{width}x{height}: controls overlap: {left:?} vs {right:?}"
                    );
                }
            }
            // Never two rows: every control shares the one toolbar band.
            let bar = egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(width, metrics::TOOL_BAR),
            );
            for rect in &rects {
                assert!(
                    bar.contains_rect(*rect),
                    "{width}: control {rect:?} left the single toolbar row {bar:?}"
                );
            }
        }
    }

    /// D-03 review: at Compact the page and feature runs move into the overflow
    /// menu instead of being squeezed onto the bar; every moved action keeps its
    /// accessible name and still dispatches.
    #[test]
    fn compact_overflow_keeps_every_action_reachable() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(533.0, 400.0))
            .build_state(
                |ctx, app| {
                    let palette = Palette::for_mode(app.theme);
                    egui::TopBottomPanel::top("bar")
                        .exact_height(metrics::TOOL_BAR)
                        .frame(crate::ui::shell::widgets::shell_panel_frame(palette, 12))
                        .show(ctx, |ui| app.document_bar_ui(ui, palette));
                },
                app_with_zoom(1.0),
            );
        harness.run_steps(2);
        for label in [
            "Rotate counter-clockwise",
            "Fit",
            "Edit",
            "Export",
            "AI Assistant",
        ] {
            assert!(
                harness.query_by_label(label).is_none(),
                "{label} must not be squeezed onto the Compact bar"
            );
        }
        harness.get_by_label("More toolbar actions").click();
        harness.run_steps(3);
        // Every moved control: the four page-run controls and the seven
        // capability-gated feature buttons.
        let moved = [
            "Rotate counter-clockwise",
            "Rotate clockwise",
            "Fit",
            "Actual",
            "Edit",
            "Comment",
            "Highlight",
            "Request signature",
            "Organize",
            "Export",
            "AI Assistant",
        ];
        for label in moved {
            harness.get_by_label(label);
        }
        let zoom = |harness: &Harness<'_, PdfxiApp>| {
            harness
                .state()
                .state
                .active_tab()
                .expect("a tab is open")
                .zoom()
        };
        harness.get_by_label("Fit").click();
        harness.run_steps(2);
        assert_eq!(
            zoom(&harness),
            crate::Zoom::FitPage,
            "the overflow Fit item dispatches the same command as the bar"
        );
        harness.get_by_label("More toolbar actions").click();
        harness.run_steps(3);
        harness.get_by_label("Actual").click();
        harness.run_steps(2);
        assert_eq!(
            zoom(&harness).scale(),
            Some(1.0),
            "the overflow Actual item dispatches the same command as the bar"
        );

        // The full-label fallback gives even a control with no explicit hint a
        // tooltip: hovering Edit adds a second "Edit" node (the tooltip).
        harness.get_by_label("More toolbar actions").click();
        harness.run_steps(3);
        let before = harness.query_all_by_label("Edit").count();
        harness.get_by_label("Edit").hover();
        harness.run_steps(6);
        assert!(
            harness.query_all_by_label("Edit").count() > before,
            "the overflow Edit item must carry the label as its tooltip"
        );
    }

    /// The full app in the smallest window section 8.2 of DESIGN.md checks.
    fn smallest_shell(document: bool) -> Harness<'static, PdfxiApp> {
        let mut app = if document {
            app_with_zoom(1.0)
        } else {
            PdfxiApp::new()
        };
        app.shell_prefs.reduce_motion = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(533.0, 267.0))
            .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app);
        harness.run_steps(4);
        harness
    }

    fn overflow_row(
        harness: &Harness<'_, PdfxiApp>,
        label: &str,
    ) -> (egui::Rect, egui::Rect, bool) {
        harness
            .ctx
            .data(|data| data.get_temp(egui::Id::new(("pdfxi.menu-row", label))))
            .unwrap_or_else(|| panic!("{label} is drawn as a menu row"))
    }

    /// BUG-198: the last actions were below the window and nothing scrolled.
    /// BUG-196: the rows did not follow the shared menu style.
    #[test]
    fn the_overflow_menu_scrolls_to_its_last_action_in_the_smallest_window() {
        for keyboard in [false, true] {
            let mut harness = smallest_shell(true);
            harness.get_by_label("More toolbar actions").click();
            harness.run_steps(4);
            let (row, text, cut) = overflow_row(&harness, "Fit");
            assert_eq!(row.height(), crate::design::components::MENU_ITEM_HEIGHT);
            let inset = text.left() - row.left();
            assert_eq!(inset, crate::design::components::MENU_ITEM_INSET);
            assert!(!cut && row.width() <= 200.0, "{row:?}");
            let inside: egui::Rect = harness
                .ctx
                .data(|data| data.get_temp(egui::Id::new("pdfxi.menu-inside")))
                .expect("the menu is drawn");
            let bar = harness.ctx.style().spacing.scroll.bar_width;
            assert!(
                inside.right() - row.right() >= bar,
                "the scrollbar is beside {row:?}, not on it: {inside:?}"
            );
            let last = "AI Assistant";
            if keyboard {
                let mut presses = 0;
                while !harness
                    .query_all_by_label(last)
                    .any(|node| node.is_focused())
                {
                    harness.key_press(egui::Key::Tab);
                    harness.run_steps(3);
                    presses += 1;
                    assert!(presses < 60, "Tab reaches the last action");
                }
                harness.run_steps(6);
            } else {
                harness.hover_at(row.center());
                for _ in 0..8 {
                    harness.event(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -120.0),
                        modifiers: egui::Modifiers::NONE,
                    });
                    harness.run_steps(4);
                }
            }
            // The pointer is on this row, or it has the keyboard focus.
            let (row, text, _) = overflow_row(&harness, last);
            assert_eq!(row.height(), crate::design::components::MENU_ITEM_HEIGHT);
            assert_eq!(text.left() - row.left(), inset);
            assert!(
                row.top() >= 0.0 && row.bottom() <= 267.0,
                "{last} {row:?} is in the window, keyboard {keyboard}"
            );
            if keyboard {
                harness.key_press(egui::Key::Enter);
            } else {
                harness.hover_at(row.center());
                for pressed in [true, false] {
                    harness.event(egui::Event::PointerButton {
                        pos: row.center(),
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                    harness.step();
                }
            }
            harness.run_steps(4);
            assert_eq!(
                harness.state().active_rail(),
                crate::ui::RailItem::AiAssistant,
                "the last action works, keyboard {keyboard}"
            );
        }
    }

    /// BUG-196: without a document the page actions stay disabled in the menu.
    #[test]
    fn overflow_page_actions_are_disabled_without_a_document() {
        let mut harness = smallest_shell(false);
        harness.get_by_label("More toolbar actions").click();
        harness.run_steps(4);
        let disabled = |label: &str| {
            harness
                .query_all_by_label(label)
                .any(|node| node.accesskit_node().is_disabled())
        };
        assert!(disabled("Fit") && disabled("Rotate clockwise"));
        assert!(!disabled("Export"));
        for label in ["Fit", "Export"] {
            let (row, text, _) = overflow_row(&harness, label);
            assert_eq!(row.height(), crate::design::components::MENU_ITEM_HEIGHT);
            let inset = text.left() - row.left();
            assert_eq!(inset, crate::design::components::MENU_ITEM_INSET);
        }
    }
}
