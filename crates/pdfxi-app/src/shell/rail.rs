//! Left icon rail. Items appear only for enabled capabilities.

use crate::design::typography::TypeRole;
use crate::design::{Icon, Palette, bezel, icon, metrics, motion, radii, space, viewport};
use crate::ui::{AppCommand, PdfxiApp};

use super::capabilities::rail_items;

/// Test-only: id under which the drawn rail scroll metrics are recorded.
#[cfg(test)]
const RAIL_METRICS_ID: &str = "pdfxi.shell.rail_metrics";

/// Test-only: the rail's scroll viewport and the height of its content.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct RailMetrics {
    /// The visible part of the rail scroll area.
    viewport: egui::Rect,
    /// The laid-out logo and item column size.
    content_size: egui::Vec2,
}

impl PdfxiApp {
    /// Show the panel of a rail entry, also when its drawer was dismissed.
    ///
    /// Every command that asks for a panel goes through here; only a second
    /// click on the active rail entry closes a drawer (BUG-189).
    pub(crate) fn show_rail_panel(&mut self, item: super::capabilities::RailItem) {
        self.active_rail = item;
        self.pages_drawer_closed = false;
    }

    /// Draw the rail: logo, enabled navigation items, AI Assistant last.
    ///
    /// The rail scrolls vertically when the window is short enough that the
    /// items no longer fit. At the minimum supported window height the bottom
    /// entries (Comments and AI Assistant) must stay reachable by wheel, drag
    /// and keyboard focus instead of being clipped off the bottom edge.
    pub(crate) fn rail_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        let output = egui::ScrollArea::vertical()
            .id_salt("shell_rail_scroll")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let (logo, _) = ui.allocate_exact_size(
                        egui::vec2(space::S32, space::S32),
                        egui::Sense::hover(),
                    );
                    ui.painter()
                        .rect_filled(logo, radii::corner(radii::R3), palette.accent);
                    bezel(ui.painter(), logo, radii::R3, palette.inset_highlight);
                    icon(
                        ui.painter(),
                        logo.shrink(space::S8),
                        Icon::File,
                        palette.on_accent(),
                    );
                    ui.add_space(space::S12);

                    for item in rail_items(self.capabilities) {
                        let selected = self.active_rail == item;
                        let badge = if item == super::capabilities::RailItem::Comments {
                            self.comments_badge()
                        } else {
                            None
                        };
                        let response =
                            rail_item(ui, palette, item.icon(), item.label(), selected, badge);
                        if response.gained_focus() {
                            response.scroll_to_me(Some(egui::Align::Center));
                        }
                        if response.clicked() {
                            // At drawer widths a second click on the active
                            // entry dismisses its drawer; any other entry
                            // selects it and reopens the drawer.
                            let drawer = matches!(
                                viewport::panel_presentation(
                                    ui.ctx().content_rect().width(),
                                    true,
                                    self.tools_open
                                )
                                .pages,
                                viewport::PanelPlacement::Drawer
                            );
                            if drawer
                                && item == self.active_rail
                                && item != super::capabilities::RailItem::Home
                            {
                                self.pages_drawer_closed = !self.pages_drawer_closed;
                            } else {
                                self.dispatch(AppCommand::ShowRail(item), Some(ui.ctx()));
                            }
                        }
                        ui.add_space(crate::design::components::RAIL_GAP);
                    }
                });
            });

        #[cfg(not(test))]
        let _ = output;

        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            let inner = output.inner_rect;
            let viewport = egui::Rect::from_min_size(
                inner.min,
                egui::vec2(inner.width(), inner.height().min(output.content_size.y)),
            );
            data.insert_temp(
                egui::Id::new(RAIL_METRICS_ID),
                RailMetrics {
                    viewport,
                    content_size: output.content_size,
                },
            );
        });
    }
}

/// One icon-and-label rail entry.
fn rail_item(
    ui: &mut egui::Ui,
    palette: Palette,
    glyph: Icon,
    label: &str,
    selected: bool,
    badge: Option<usize>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(metrics::RAIL_ITEM, metrics::RAIL_ITEM),
        egui::Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    // BUG-076: the rail selection uses the one shared selection token set.
    let selection = palette.selection();
    // DESIGN.md 9.2: hover and press are m-fast colour transitions; the
    // 56-point item never moves.
    let hover = motion::animate(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        motion::Token::Fast,
    );
    let press = motion::animate(
        ui.ctx(),
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        motion::Token::Fast,
    );
    let background = if selected {
        selection.fill
    } else {
        motion::mix(
            motion::mix(egui::Color32::TRANSPARENT, palette.surface_hover, hover),
            palette.accent_soft,
            press,
        )
    };
    ui.painter()
        .rect_filled(rect, radii::corner(radii::R2), background);
    let icon_color = if selected {
        selection.border
    } else {
        motion::mix(palette.text_muted, palette.text, hover.max(press))
    };
    let label_color = if selected {
        selection.text
    } else {
        motion::mix(palette.text_muted, palette.text, hover.max(press))
    };
    if selected {
        ui.painter().rect_stroke(
            rect,
            radii::corner(radii::R2),
            egui::Stroke::new(1.0_f32, selection.border),
            egui::StrokeKind::Inside,
        );
    }
    icon(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + space::S20),
            egui::Vec2::splat(metrics::GLYPH),
        ),
        glyph,
        icon_color,
    );
    ui.painter().text(
        egui::pos2(rect.center().x, rect.bottom() - space::S8),
        egui::Align2::CENTER_BOTTOM,
        label,
        TypeRole::Micro.font_id_in(ui),
        label_color,
    );
    if let Some(count) = badge {
        // DESIGN.md 6.4: a small pill at the glyph's top right, accent fill,
        // on-accent mono numerals. The compact pill form is shared with the
        // title-bar count badge.
        crate::design::components::paint_badge(
            ui,
            egui::pos2(rect.right() - space::S8, rect.top() + space::S8),
            &count.to_string(),
            &palette,
        );
    }
    if response.has_focus() {
        // BUG-074 review: rail items had no keyboard-focus cue. BUG-115: the
        // 56-point item can fill its column, so an outside ring would be
        // clipped. Draw the 2-point ring just inside the item instead; the
        // 56-point test and the 1.5x/2x pictures pin it.
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            radii::corner(radii::inner(radii::R2, 1.0)),
            egui::Stroke::new(2.0_f32, palette.text),
            egui::StrokeKind::Inside,
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{ThemeMode, contrast_ratio};
    use crate::ui::shell::widgets::tests::{draw_scene_scaled, pixel, write_bmp};
    use crate::ui::{Capabilities, Capability};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::cell::Cell;
    use std::path::PathBuf;

    fn rail_metrics(harness: &Harness<'_, PdfxiApp>) -> RailMetrics {
        harness
            .ctx
            .data(|data| data.get_temp::<RailMetrics>(egui::Id::new(RAIL_METRICS_ID)))
            .expect("the rail records its scroll metrics")
    }

    fn rail_item_rect(
        harness: &Harness<'_, PdfxiApp>,
        label: &str,
        rail: egui::Rect,
    ) -> egui::Rect {
        harness
            .query_all_by_label(label)
            .map(|node| node.rect())
            .find(|rect| rail.contains_rect(*rect) || rect.center().x <= rail.right())
            .unwrap_or_else(|| panic!("the rail has a {label:?} entry"))
    }

    fn rail_wheel(harness: &mut Harness<'_, PdfxiApp>, at: egui::Pos2, lines: f32) {
        harness.event(egui::Event::PointerMoved(at));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -lines),
            modifiers: egui::Modifiers::NONE,
        });
    }

    /// An app with every rail entry enabled, for the rail scroll tests.
    fn rail_app() -> PdfxiApp {
        let mut app = PdfxiApp::new();
        app.capabilities = Capabilities::available()
            .with(Capability::Shared)
            .with(Capability::AiAssistant);
        app.state.open_tab("rail-scroll-test.pdf");
        app
    }

    /// At the tall and short window heights the rail must keep the bottom
    /// entries reachable, not clip them off: wheel and keyboard focus both
    /// reach Comments and AI Assistant with the complete 56x56 item inside
    /// the rail viewport.
    #[test]
    fn rail_scrolls_to_the_bottom_entries_at_short_and_minimum_heights() {
        for height in [512.0_f32, crate::ui::MIN_WINDOW[1]] {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(crate::ui::MIN_WINDOW[0], height))
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), rail_app());
            harness.run_steps(3);

            let metrics = rail_metrics(&harness);
            assert!(
                metrics.content_size.y > metrics.viewport.height() + 0.5,
                "{height}: all eight entries must overflow this rail: {:?} in {:?}",
                metrics.content_size,
                metrics.viewport
            );
            let rail = egui::Rect::from_min_size(
                egui::pos2(0.0, metrics.viewport.top()),
                egui::vec2(metrics::RAIL, metrics.viewport.height()),
            );
            let home = rail_item_rect(&harness, "Home", rail);
            assert!(
                metrics.viewport.contains_rect(home),
                "{height}: Home must start fully visible: {home:?} vs {:?}",
                metrics.viewport
            );
            let assistant = rail_item_rect(&harness, "AI Assistant", rail);
            assert!(
                !metrics.viewport.contains_rect(assistant),
                "{height}: AI Assistant must start below the clipped rail: {assistant:?} vs {:?}",
                metrics.viewport
            );

            let wheel_at = metrics.viewport.center();
            let mut steps = 0;
            while !metrics
                .viewport
                .contains_rect(rail_item_rect(&harness, "AI Assistant", rail))
                && steps < 100
            {
                rail_wheel(&mut harness, wheel_at, 1.0);
                harness.run_steps(1);
                steps += 1;
            }
            assert!(
                steps > 0 && steps < 100,
                "{height}: wheel must reach the bottom of the rail"
            );
            for label in ["Comments", "AI Assistant"] {
                let rect = rail_item_rect(&harness, label, rail);
                assert!(
                    metrics.viewport.contains_rect(rect),
                    "{height}: {label} must be fully visible after wheel scrolling: {rect:?} vs {:?}",
                    metrics.viewport
                );
                assert!(
                    rect.left() >= metrics.viewport.left() - 0.5
                        && rect.right() <= metrics.viewport.right() + 0.5,
                    "{height}: {label} must not be clipped horizontally: {rect:?} vs {:?}",
                    metrics.viewport
                );
            }

            // Scroll back to the top, then let keyboard focus reveal the
            // bottom entry once.
            let mut steps = 0;
            while !metrics
                .viewport
                .contains_rect(rail_item_rect(&harness, "Home", rail))
                && steps < 100
            {
                rail_wheel(&mut harness, wheel_at, -1.0);
                harness.run_steps(1);
                steps += 1;
            }
            assert!(steps < 100, "{height}: wheel must return to the top");
            // Keyboard focus reveals the bottom entry too. A fresh harness
            // avoids the smooth wheel delta left by the loop above: residual
            // scroll input cancels egui's scroll-to-widget target.
            let mut fresh = Harness::builder()
                .with_size(egui::vec2(crate::ui::MIN_WINDOW[0], height))
                .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), rail_app());
            fresh.run_steps(3);
            let assistant_node = fresh
                .query_all_by_label("AI Assistant")
                .find(|node| node.rect().center().x <= rail.right())
                .expect("the rail has an AI Assistant entry");
            assistant_node.focus();
            fresh.run_steps(20);
            let focused = rail_item_rect(&fresh, "AI Assistant", rail);
            assert!(
                metrics.viewport.contains_rect(focused),
                "{height}: focusing AI Assistant must scroll it fully into view: {focused:?} vs {:?}",
                metrics.viewport
            );
        }
    }

    /// BUG-074 review/BUG-115: a focused rail destination must paint a visible
    /// ring, not only take keyboard focus invisibly. The item is 56 points
    /// wide; the frame is exactly that width, so an outside ring would be
    /// clipped and the test fails.
    #[test]
    fn rail_item_paints_a_focus_ring_inside_the_real_56_point_width() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(theme);
            let render = |focus: bool| {
                let mut draw = |ui: &mut egui::Ui, target: &Cell<Option<egui::Rect>>| {
                    let response = rail_item(ui, palette, Icon::Home, "Home", false, None);
                    target.set(Some(response.rect));
                    if focus {
                        ui.memory_mut(|memory| memory.request_focus(response.id));
                    }
                };
                let (frame, rect) = draw_scene_scaled(
                    1.0,
                    theme,
                    egui::Vec2::splat(metrics::RAIL_ITEM),
                    None,
                    false,
                    6,
                    &mut draw,
                );
                (frame, rect.expect("the rail item was drawn"))
            };
            let (plain, rect) = render(false);
            let (focused, focused_rect) = render(true);
            assert_eq!(rect, focused_rect, "{theme:?}: the rail item moved");
            assert!(
                (rect.width() - metrics::RAIL_ITEM).abs() < 0.5,
                "{theme:?}: the item is not the real 56-point width: {rect:?}"
            );
            let y = rect.center().y;
            for (side, x) in [("left", rect.left() + 2.0), ("right", rect.right() - 2.0)] {
                let plain_pixel = pixel(&plain, x, y);
                let focus_pixel = pixel(&focused, x, y);
                assert_ne!(
                    focus_pixel, plain_pixel,
                    "{theme:?}: no {side} focus-ring pixel inside the 56-point item"
                );
                let ratio = contrast_ratio(focus_pixel, palette.panel);
                assert!(
                    ratio >= 1.5,
                    "{theme:?}: {side} focus-ring contrast {ratio}"
                );
            }
        }
    }

    /// BUG-115: 1.5x and 2x pictures of the 56-point rail ring.
    #[test]
    fn rail_item_ring_pictures() {
        let Some(dir) = std::env::var_os("PDFXI_SHOTS")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&dir).expect("picture folder");
        let prefix = std::env::var("PDFXI_SHOTS_PREFIX").unwrap_or_else(|_| "after".to_owned());
        for scale in [1.5_f32, 2.0] {
            for (theme, name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
                let palette = Palette::for_mode(theme);
                let mut draw = |ui: &mut egui::Ui, _target: &Cell<Option<egui::Rect>>| {
                    let response = rail_item(ui, palette, Icon::Home, "Home", false, None);
                    ui.memory_mut(|memory| memory.request_focus(response.id));
                };
                let (frame, _) = draw_scene_scaled(
                    scale,
                    theme,
                    egui::Vec2::splat(metrics::RAIL_ITEM),
                    None,
                    false,
                    6,
                    &mut draw,
                );
                write_bmp(
                    &dir.join(format!("{prefix}-{name}-rail-ring-{scale:.1}x.bmp")),
                    &frame,
                );
            }
        }
    }
}
