//! Left icon rail. Items appear only for enabled capabilities.

use crate::design::{Icon, Palette, icon, metrics};
use crate::ui::{AppCommand, PdfxiApp};

use super::capabilities::rail_items;

impl PdfxiApp {
    /// Draw the rail: logo, enabled navigation items, AI Assistant last.
    pub(crate) fn rail_ui(&mut self, ui: &mut egui::Ui, palette: Palette) {
        ui.vertical_centered(|ui| {
            let (logo, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            ui.painter().rect_filled(logo, 8.0, palette.accent);
            icon(
                ui.painter(),
                logo.shrink(6.5),
                Icon::File,
                egui::Color32::WHITE,
            );
            ui.add_space(12.0);

            for item in rail_items(self.capabilities) {
                let selected = self.active_rail == item;
                let badge = if item == super::capabilities::RailItem::Comments {
                    self.comments_badge()
                } else {
                    None
                };
                if rail_item(ui, palette, item.icon(), item.label(), selected, badge).clicked() {
                    self.dispatch(AppCommand::ShowRail(item), Some(ui.ctx()));
                }
                ui.add_space(4.0);
            }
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
    let (rect, response) = ui.allocate_exact_size(egui::vec2(56.0, 50.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    // BUG-076: the rail selection uses the one shared selection token set.
    let selection = palette.selection();
    let background = if selected {
        selection.fill
    } else if response.hovered() {
        palette.surface
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 8.0, background);
    let icon_color = if selected {
        selection.border
    } else {
        palette.text_muted
    };
    let label_color = if selected {
        selection.text
    } else {
        palette.text_muted
    };
    if selected {
        ui.painter().rect_stroke(
            rect,
            8.0,
            egui::Stroke::new(1.0_f32, selection.border),
            egui::StrokeKind::Inside,
        );
    }
    icon(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + 17.0),
            egui::Vec2::splat(metrics::GLYPH),
        ),
        glyph,
        icon_color,
    );
    ui.painter().text(
        egui::pos2(rect.center().x, rect.bottom() - 7.0),
        egui::Align2::CENTER_BOTTOM,
        label,
        egui::FontId::proportional(9.0),
        label_color,
    );
    if let Some(count) = badge {
        let center = egui::pos2(rect.right() - 8.0, rect.top() + 8.0);
        ui.painter().circle_filled(center, 7.0, palette.accent);
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            count.to_string(),
            egui::FontId::proportional(9.0),
            egui::Color32::WHITE,
        );
    }
    if response.has_focus() {
        // BUG-074 review: rail items had no keyboard-focus cue. BUG-115: the
        // 56-point item can fill its column, so an outside ring would be
        // clipped. Draw the 2-point ring just inside the item instead; the
        // 56-point test and the 1.5x/2x pictures pin it.
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            egui::CornerRadius::same(9),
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
    use std::cell::Cell;
    use std::path::PathBuf;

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
                    egui::vec2(56.0, 56.0),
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
                (rect.width() - 56.0).abs() < 0.5,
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
                    egui::vec2(56.0, 56.0),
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
