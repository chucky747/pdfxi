//! The product title bar: window controls, tabs, theme and settings.

use super::widgets::{
    CAPTION_BUTTON_WIDTH, CaptionAction, CaptionSide, caption_glyph, caption_layout, shell_tooltip,
    title_icon_button, title_icon_button_badged, traffic_light,
};
use crate::TabId;
use crate::design::typography::TypeRole;
use crate::design::{
    Icon, Palette, ThemeMode, TitlePalette, bezel, icon, metrics, motion, radii, space,
};
use crate::settings::{ThemePreference, WindowControlStyle};
use crate::ui::{AppCommand, PdfxiApp};

/// Widest a title-bar tab grows before its label is elided.
const TAB_MAX_WIDTH: f32 = 232.0;
/// Narrowest a background tab shrinks to.
///
/// The label keeps about eleven characters before the strip scrolls, so a row
/// of tabs stays identifiable instead of collapsing to one letter each
/// (BUG-057). Hovering the tab shows its close x and reduces this to about
/// eight characters, still above the five-character floor. The width carries
/// the DESIGN.md Title role (13 pt SemiBold) at 5 wide characters plus both
/// insets.
const TAB_INACTIVE_MIN_WIDTH: f32 = 124.0;
/// Narrowest the active tab shrinks to.
///
/// The active tab always shows its close x and still has room for a readable
/// name: about eighteen characters at the tab font, well past the twelve-
/// character acceptance floor (BUG-057), now set in the DESIGN.md Title role
/// (13 pt SemiBold).
const TAB_ACTIVE_MIN_WIDTH: f32 = 206.0;
/// Width a tab takes when there is room to spare.
const TAB_COMFORT_WIDTH: f32 = 132.0;
/// Horizontal gap between adjacent tabs.
const TAB_GAP: f32 = space::S4;
/// Left inset of a tab's label, after the file glyph.
const TAB_LABEL_LEFT: f32 = 26.0;
/// Right inset that keeps a label clear of a shown close button.
const TAB_LABEL_RIGHT: f32 = 26.0;
/// Right inset while the close button is hidden: only the tab padding remains.
const TAB_LABEL_RIGHT_HIDDEN: f32 = 10.0;
/// Longest title prefix a tab shows before adding an ellipsis.
const TAB_LABEL_CHARS: usize = 28;
/// Width of the Settings popup's content, in points.
const SETTINGS_WIDTH: f32 = 220.0;
/// Side of the square icon buttons on the title bar, in points.
const TITLE_BUTTON: f32 = 26.0;
/// Side of the New tab button, in points.
const NEW_TAB_WIDTH: f32 = 26.0;

/// Widths and overflow state for one row of title-bar tabs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabStripLayout {
    /// Width of each tab, in tab order.
    pub widths: Vec<f32>,
    /// Total width of the tabs plus the gaps between them.
    pub content_width: f32,
    /// `true` when even the minimum widths overflow and the strip must scroll.
    pub needs_scroll: bool,
}

/// Lay out `natural` tab widths inside `available` points.
///
/// Tabs keep their natural width when they fit, shrink evenly toward their
/// minimum when the row is tight, and all fall back to their minimum width
/// (with [`TabStripLayout::needs_scroll`] set) when even that is too wide. The
/// active tab has a wider minimum than a background tab, so the tab the user is
/// working in keeps a readable name while the others stay compact (BUG-057).
/// Non-finite inputs are treated as the tab's minimum width so a hostile title
/// can never produce a NaN rectangle.
pub(crate) fn tab_strip_layout(
    available: f32,
    natural: &[f32],
    active: Option<usize>,
) -> TabStripLayout {
    if natural.is_empty() {
        return TabStripLayout {
            widths: Vec::new(),
            content_width: 0.0,
            needs_scroll: false,
        };
    }
    let available = if available.is_finite() {
        available.max(0.0)
    } else {
        0.0
    };
    let minimum = |index: usize| {
        if Some(index) == active {
            TAB_ACTIVE_MIN_WIDTH
        } else {
            TAB_INACTIVE_MIN_WIDTH
        }
    };
    let natural_widths: Vec<f32> = natural
        .iter()
        .enumerate()
        .map(|(index, width)| {
            let minimum = minimum(index);
            if width.is_finite() {
                width.clamp(minimum, TAB_MAX_WIDTH)
            } else {
                minimum
            }
        })
        .collect();
    let count = natural_widths.len();
    let gaps = TAB_GAP * (count.saturating_sub(1)) as f32;
    let natural_total: f32 = natural_widths.iter().sum::<f32>() + gaps;
    if natural_total <= available {
        return TabStripLayout {
            widths: natural_widths,
            content_width: natural_total,
            needs_scroll: false,
        };
    }

    let minimums: Vec<f32> = (0..count).map(minimum).collect();
    let minimum_total: f32 = minimums.iter().sum::<f32>();
    if available >= minimum_total + gaps {
        let room = available - gaps - minimum_total;
        let shrinkable = natural_total - gaps - minimum_total;
        let factor = if shrinkable > f32::EPSILON {
            (room / shrinkable).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let widths: Vec<f32> = natural_widths
            .iter()
            .zip(&minimums)
            .map(|(width, minimum)| minimum + (width - minimum) * factor)
            .collect();
        return TabStripLayout {
            content_width: widths.iter().sum::<f32>() + gaps,
            widths,
            needs_scroll: false,
        };
    }

    TabStripLayout {
        content_width: minimum_total + gaps,
        widths: minimums,
        needs_scroll: true,
    }
}

/// Clamp a tab-strip scroll offset to the scrollable range.
fn clamp_tab_offset(offset: f32, content_width: f32, viewport_width: f32) -> f32 {
    let max_offset = (content_width - viewport_width).max(0.0);
    if offset.is_finite() {
        offset.clamp(0.0, max_offset)
    } else {
        0.0
    }
}

/// Scroll offset, last active tab and last sizes of the title-bar strip.
///
/// Stored in `egui` temporary data so the layout keeps no extra app state.
#[derive(Debug, Clone, Copy, Default)]
struct TabStripMemory {
    offset: f32,
    active: Option<TabId>,
    /// Width of the strip and of all its tabs.
    sizes: (f32, f32),
}

/// Font shared by a tab's label and its width measurement.
fn tab_font(ui: &egui::Ui) -> egui::FontId {
    TypeRole::Title.font_id_in(ui)
}

/// The theme toggle's glyph: a moon while light, a sun while dark.
fn theme_glyph(theme: ThemeMode) -> Icon {
    match theme {
        ThemeMode::Light => Icon::Moon,
        ThemeMode::Dark => Icon::Sun,
    }
}

/// Elide `title` to `max_width`, returning the painted label and whether it
/// was shortened. The ellipsis is part of the returned string so a label can
/// never paint into the close-button inset.
fn elide_tab_label(
    ui: &egui::Ui,
    title: &str,
    max_width: f32,
    color: egui::Color32,
) -> (String, bool) {
    let font = tab_font(ui);
    let mut chars: Vec<char> = title.chars().take(TAB_LABEL_CHARS).collect();
    let mut elided = chars.len() < title.chars().count();
    loop {
        let mut candidate: String = chars.iter().collect();
        if elided {
            candidate.push('\u{2026}');
        }
        let width = ui
            .painter()
            .layout_no_wrap(candidate.clone(), font.clone(), color)
            .size()
            .x;
        if width <= max_width || chars.is_empty() {
            return (candidate, elided);
        }
        chars.pop();
        elided = true;
    }
}

/// Natural width of a tab with `title`, before the strip is compressed.
fn natural_tab_width(ui: &egui::Ui, title: &str) -> f32 {
    let label: String = title.chars().take(TAB_LABEL_CHARS).collect();
    let width = ui
        .painter()
        .layout_no_wrap(label, tab_font(ui), egui::Color32::WHITE)
        .size()
        .x;
    (width + 54.0).clamp(TAB_COMFORT_WIDTH, TAB_MAX_WIDTH)
}

/// Width the fixed right-hand title-bar controls need.
///
/// The unread count is painted inside the bell button (BUG-076), so it adds no
/// sixth control and cannot make the title-bar buttons uneven.
fn right_controls_width(ui: &egui::Ui) -> f32 {
    let spacing = ui.spacing().item_spacing.x;
    // Avatar, notifications, help, theme and settings: five buttons and the
    // four gaps between them.
    5.0 * TITLE_BUTTON + 4.0 * spacing
}

/// What a click on a title-bar tab means.
enum TabAction {
    /// Nothing was clicked.
    None,
    /// Activate this tab.
    Activate,
    /// Close this tab.
    Close,
}

impl PdfxiApp {
    pub(crate) fn title_bar_ui(&mut self, ui: &mut egui::Ui, palette: TitlePalette) {
        let panel = ui.max_rect();
        // Used only to draw the correct maximize/restore glyph; the caption
        // command itself re-reads this from the window through `dispatch`.
        let maximized = ui
            .ctx()
            .input(|input| input.viewport().maximized.unwrap_or(false));

        // The title bar is the window drag handle. Tabs and buttons are added
        // afterwards, so they win the pointer over this background interaction.
        let drag = ui.interact(
            panel,
            egui::Id::new("shell-title-drag"),
            egui::Sense::click_and_drag(),
        );
        drag.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Window drag area")
        });
        let pointer_y = ui
            .ctx()
            .input(|input| input.pointer.hover_pos())
            .map_or(f32::MAX, |position| position.y);
        if drag.drag_started() && pointer_y > panel.top() + 6.0 {
            self.dispatch(AppCommand::StartWindowDrag, Some(ui.ctx()));
        }
        if drag.double_clicked() {
            self.dispatch(
                AppCommand::Caption(CaptionAction::ToggleMaximize),
                Some(ui.ctx()),
            );
        }

        let (side, actions) = caption_layout(self.window_controls);
        let mut caption_width = 0.0;
        if side == CaptionSide::Right {
            caption_width = actions.len() as f32 * CAPTION_BUTTON_WIDTH;
            for (index, action) in actions.iter().enumerate() {
                let left = panel.right() - (actions.len() - index) as f32 * CAPTION_BUTTON_WIDTH;
                let rect = egui::Rect::from_min_max(
                    egui::pos2(left, panel.top()),
                    egui::pos2(left + CAPTION_BUTTON_WIDTH, panel.bottom()),
                );
                let response = ui.interact(
                    rect,
                    egui::Id::new(("caption-button", action)),
                    egui::Sense::click(),
                );
                let caption_label = match action {
                    CaptionAction::Minimize => "Minimize",
                    CaptionAction::ToggleMaximize if maximized => "Restore",
                    CaptionAction::ToggleMaximize => "Maximize",
                    CaptionAction::Close => "Close",
                };
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, caption_label)
                });
                let close = *action == CaptionAction::Close;
                let hovered = response.hovered();
                if hovered {
                    ui.painter().rect_filled(
                        rect,
                        0.0,
                        if close {
                            egui::Color32::from_rgb(0xe8, 0x11, 0x23)
                        } else {
                            palette.hover
                        },
                    );
                }
                caption_glyph(
                    ui.painter(),
                    rect.center(),
                    *action,
                    maximized,
                    if close && hovered {
                        egui::Color32::WHITE
                    } else {
                        palette.text
                    },
                );
                if response.clicked() {
                    self.dispatch(AppCommand::Caption(*action), Some(ui.ctx()));
                }
            }
        }

        // Keep the ordinary title content clear of the caption strip so the
        // right-side buttons sit to the left of the window controls.
        let right_inset = if caption_width > 0.0 {
            caption_width + space::S8
        } else {
            space::S12
        };
        let content = egui::Rect::from_min_max(
            egui::pos2(panel.left() + space::S12, panel.top()),
            egui::pos2(
                (panel.right() - right_inset).max(panel.left() + space::S12),
                panel.bottom(),
            ),
        );

        ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
            ui.horizontal_centered(|ui| {
                if side == CaptionSide::Left {
                    // macOS traffic lights, driven through the same ordered
                    // caption model as the Windows caption buttons.
                    for action in actions {
                        let (fill, glyph, hover_text) = match action {
                            CaptionAction::Close => (
                                egui::Color32::from_rgb(0xff, 0x5f, 0x57),
                                Icon::Close,
                                "Close",
                            ),
                            CaptionAction::Minimize => (
                                egui::Color32::from_rgb(0xfe, 0xbc, 0x2e),
                                Icon::Minimize,
                                "Minimize",
                            ),
                            CaptionAction::ToggleMaximize => (
                                egui::Color32::from_rgb(0x28, 0xc8, 0x40),
                                Icon::Maximize,
                                "Maximize",
                            ),
                        };
                        if traffic_light(ui, fill, glyph, hover_text).clicked() {
                            self.dispatch(AppCommand::Caption(action), Some(ui.ctx()));
                        }
                    }
                    ui.add_space(space::S8);
                }

                let (logo, _) = ui
                    .allocate_exact_size(egui::vec2(space::S24, space::S24), egui::Sense::hover());
                ui.painter()
                    .rect_filled(logo, radii::corner(radii::R2), palette.accent);
                bezel(ui.painter(), logo, radii::R2, palette.inset_highlight);
                icon(
                    ui.painter(),
                    logo.shrink(5.5),
                    Icon::File,
                    palette.on_accent(),
                );
                ui.add_space(space::S8);
                ui.label(TypeRole::Title.rich_in(ui, "PDFXI").color(palette.text));
                ui.add_space(space::S16);

                let tabs = self.tab_strip_snapshot();
                let dirty: Vec<bool> = self.state.tabs().map(|tab| tab.is_dirty()).collect();
                let mut activate = None;
                let mut close_tab = None;
                let unread = self.notification_badge_count();
                let spacing = ui.spacing().item_spacing.x;
                // Reserve the right-hand controls and the New tab button before
                // giving the tabs what is left. Without this reservation the
                // right-to-left controls and a long tab row paint over each
                // other (BUG-047).
                let strip_width = (ui.available_width()
                    - right_controls_width(ui)
                    - spacing
                    - NEW_TAB_WIDTH
                    - spacing)
                    .max(0.0);
                let natural: Vec<f32> = tabs
                    .iter()
                    .map(|(_, title, _)| natural_tab_width(ui, title))
                    .collect();
                let layout = tab_strip_layout(
                    strip_width,
                    &natural,
                    tabs.iter().position(|(_, _, active)| *active),
                );
                let (strip_rect, strip_response) = ui.allocate_exact_size(
                    egui::vec2(strip_width, metrics::TAB + space::S2),
                    egui::Sense::hover(),
                );
                strip_response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Tab strip")
                });

                let strip_id = egui::Id::new("shell-title-tab-strip");
                let mut memory = ui
                    .ctx()
                    .data(|data| data.get_temp::<TabStripMemory>(strip_id))
                    .unwrap_or_default();
                let active_id = tabs
                    .iter()
                    .find(|(_, _, active)| *active)
                    .map(|(id, _, _)| *id);
                // A smaller window or a longer name can also hide the active
                // tab (BUG-234). The wheel changes neither, so it still works.
                let sizes = (strip_width, layout.content_width);
                if (memory.active != active_id || memory.sizes != sizes)
                    && let Some(index) = tabs.iter().position(|(id, _, _)| Some(*id) == active_id)
                    && let Some(width) = layout.widths.get(index)
                {
                    let prefix: f32 =
                        layout.widths[..index].iter().sum::<f32>() + TAB_GAP * index as f32;
                    let right = prefix + width;
                    if prefix < memory.offset {
                        memory.offset = prefix;
                    } else if right > memory.offset + strip_width {
                        memory.offset = right - strip_width;
                    }
                }
                memory.active = active_id;
                memory.sizes = sizes;
                if strip_width > 0.0 && layout.needs_scroll && ui.rect_contains_pointer(strip_rect)
                {
                    // A plain mouse wheel reports a vertical delta; over the
                    // strip it scrolls the tab row horizontally.
                    let scroll = ui.input(|input| input.smooth_scroll_delta);
                    memory.offset -= scroll.x + scroll.y;
                }
                memory.offset = clamp_tab_offset(memory.offset, layout.content_width, strip_width);
                ui.ctx().data_mut(|data| data.insert_temp(strip_id, memory));

                if strip_width > 0.0 {
                    let mut x = strip_rect.left() - memory.offset;
                    let strip_ui = egui::UiBuilder::new().max_rect(strip_rect);
                    ui.scope_builder(strip_ui, |ui| {
                        // Everything painted and clicked by the tab row is
                        // clipped to the strip, so a scrolled-out tab can
                        // neither paint over nor steal clicks from the New tab
                        // button or the right-hand controls.
                        ui.set_clip_rect(strip_rect);
                        for (index, (id, title, active)) in tabs.iter().enumerate() {
                            let Some(width) = layout.widths.get(index).copied() else {
                                break;
                            };
                            let rect = egui::Rect::from_min_size(
                                egui::pos2(x, strip_rect.center().y - metrics::TAB / 2.0),
                                egui::vec2(width, metrics::TAB),
                            );
                            let modified = dirty.get(index).copied().unwrap_or(false);
                            match self.title_tab(ui, palette, rect, *id, title, *active, modified) {
                                TabAction::None => {}
                                TabAction::Activate => activate = Some(*id),
                                TabAction::Close => close_tab = Some(*id),
                            }
                            x += width + TAB_GAP;
                        }
                    });
                    // DESIGN.md 6.3: an overflowing strip fades at the edge
                    // that hides more tabs instead of cutting a label hard.
                    if layout.needs_scroll {
                        let max_offset = (layout.content_width - strip_width).max(0.0);
                        if memory.offset > 0.5 {
                            crate::design::components::edge_fade(
                                ui.painter(),
                                strip_rect,
                                true,
                                palette.background,
                            );
                        }
                        if memory.offset < max_offset - 0.5 {
                            crate::design::components::edge_fade(
                                ui.painter(),
                                strip_rect,
                                false,
                                palette.background,
                            );
                        }
                    }
                    // The scope only allocates the space its widgets used, and
                    // the tab row is positioned by hand. Restore the cursor to
                    // the end of the reserved strip so New tab and the
                    // right-hand controls follow it instead of overlapping it.
                    ui.advance_cursor_after_rect(strip_rect);
                }

                if shell_tooltip(
                    title_icon_button(ui, palette, Icon::Plus, NEW_TAB_WIDTH, "New tab"),
                    ui,
                    "Open a PDF",
                )
                .clicked()
                {
                    self.dispatch(AppCommand::OpenDialog, Some(ui.ctx()));
                }
                if let Some(id) = activate {
                    self.dispatch(AppCommand::ActivateTab(id), Some(ui.ctx()));
                }
                if let Some(id) = close_tab {
                    self.dispatch(AppCommand::CloseTab(id), Some(ui.ctx()));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let avatar = avatar_button(ui, palette, &self.initials());
                    if avatar.clicked() {
                        self.identity_open = !self.identity_open;
                    }
                    if title_icon_button_badged(
                        ui,
                        palette,
                        Icon::Bell,
                        TITLE_BUTTON,
                        "Notifications",
                        unread,
                    )
                    .clicked()
                    {
                        self.dispatch(AppCommand::ToggleNotifications, Some(ui.ctx()));
                    }
                    if shell_tooltip(
                        title_icon_button(ui, palette, Icon::Help, TITLE_BUTTON, "Help"),
                        ui,
                        "Help",
                    )
                    .clicked()
                    {
                        self.dispatch(AppCommand::OpenHelp, Some(ui.ctx()));
                    }
                    let theme_glyph = theme_glyph(self.theme);
                    if shell_tooltip(
                        title_icon_button(ui, palette, theme_glyph, TITLE_BUTTON, "Switch theme"),
                        ui,
                        "Switch light/dark",
                    )
                    .clicked()
                    {
                        self.dispatch(AppCommand::ToggleTheme, Some(ui.ctx()));
                    }
                    let gear = shell_tooltip(
                        title_icon_button(ui, palette, Icon::Gear, TITLE_BUTTON, "Settings"),
                        ui,
                        "Settings",
                    );
                    let gear_rect = gear.rect;
                    let mut theme_choice = None;
                    let mut controls_choice = None;
                    let mut reduce_motion_choice = None;
                    let mut choose_shared = false;
                    let mut clear_shared = false;
                    let popup = egui::Popup::from_toggle_button_response(&gear)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            // Bound the auto-sized popup: an unbounded choice
                            // row stretched it to ~600 pt. 220 keeps the
                            // original ~210 pt look and fits the 800x400
                            // minimum height by scrolling its body.
                            ui.set_min_width(SETTINGS_WIDTH);
                            ui.set_max_width(SETTINGS_WIDTH);
                            let max_height =
                                (ui.ctx().content_rect().bottom() - gear_rect.bottom() - 8.0)
                                    .max(80.0);
                            let mut content = |ui: &mut egui::Ui| {
                                let body = Palette::for_mode(palette.mode());
                                ui.label(TypeRole::BodyStrong.rich_in(ui, "Theme"));
                                for preference in [
                                    ThemePreference::Light,
                                    ThemePreference::Dark,
                                    ThemePreference::System,
                                ] {
                                    // DESIGN.md 6.7/10: the whole label row is the
                                    // hit target, not only the 16 pt circle.
                                    if super::widgets::shell_choice_row(
                                        ui,
                                        body,
                                        super::widgets::ChoiceMark::Radio,
                                        self.theme_preference == preference,
                                        preference.label(),
                                    )
                                    .clicked()
                                    {
                                        theme_choice = Some(preference);
                                    }
                                }
                                ui.separator();
                                ui.label(TypeRole::BodyStrong.rich_in(ui, "Window controls"));
                                for style in
                                    [WindowControlStyle::Windows, WindowControlStyle::MacOs]
                                {
                                    if super::widgets::shell_choice_row(
                                        ui,
                                        body,
                                        super::widgets::ChoiceMark::Radio,
                                        self.window_controls == style,
                                        style.label(),
                                    )
                                    .clicked()
                                    {
                                        controls_choice = Some(style);
                                    }
                                }
                                ui.separator();
                                ui.label(TypeRole::BodyStrong.rich_in(ui, "Motion"));
                                let reduce_label = if self.shell_prefs.reduce_motion {
                                    "Reduce motion (on)"
                                } else {
                                    "Reduce motion"
                                };
                                if shell_tooltip(
                                    super::widgets::shell_choice_row(
                                        ui,
                                        body,
                                        super::widgets::ChoiceMark::Checkbox,
                                        self.shell_prefs.reduce_motion,
                                        reduce_label,
                                    ),
                                    ui,
                                    "Turns animation off: drawers appear instantly and the busy \
                                 indicator becomes a static Working… label.",
                                )
                                .clicked()
                                {
                                    reduce_motion_choice = Some(!self.shell_prefs.reduce_motion);
                                }
                                ui.separator();
                                ui.label(TypeRole::BodyStrong.rich_in(ui, "Shared folder"));
                                let folder = self.settings.shared_folder.as_ref().map_or_else(
                                    || "not set".to_owned(),
                                    |path| path.display().to_string(),
                                );
                                ui.label(
                                    egui::RichText::new(folder)
                                        .font(TypeRole::MonoCode.font_id_sized_in(ui, 10.0))
                                        .color(palette.text_muted),
                                );
                                ui.horizontal(|ui| {
                                    if super::widgets::shell_button(
                                        ui,
                                        body,
                                        "Choose folder",
                                        crate::design::ButtonKind::Normal,
                                    )
                                    .clicked()
                                    {
                                        choose_shared = true;
                                    }
                                    if super::widgets::shell_button(
                                        ui,
                                        body,
                                        "Clear",
                                        crate::design::ButtonKind::Normal,
                                    )
                                    .clicked()
                                    {
                                        clear_shared = true;
                                    }
                                });
                            };
                            // A tall window shows the whole popover at its natural
                            // height; a short one bounds it and scrolls its body.
                            if max_height >= 520.0 {
                                content(ui);
                            } else {
                                egui::ScrollArea::vertical()
                                    .id_salt("shell_settings_scroll")
                                    .max_height(max_height)
                                    .min_scrolled_height(max_height)
                                    .show(ui, content);
                            }
                        });
                    #[cfg(test)]
                    if let Some(popup) = &popup {
                        let frame = popup.response.rect;
                        ui.ctx().data_mut(|data| {
                            data.insert_temp(egui::Id::new("pdfxi.settings-frame"), frame);
                        });
                    }
                    #[cfg(not(test))]
                    let _ = popup;
                    if let Some(preference) = theme_choice {
                        self.dispatch(AppCommand::SetThemePreference(preference), Some(ui.ctx()));
                    }
                    if let Some(style) = controls_choice {
                        self.dispatch(AppCommand::SetWindowControls(style), Some(ui.ctx()));
                    }
                    if let Some(reduced) = reduce_motion_choice {
                        self.set_reduce_motion(reduced);
                    }
                    if choose_shared {
                        self.choose_shared_folder();
                    }
                    if clear_shared {
                        self.set_shared_folder(None);
                    }
                });
            });
        });

        // Draw the hairline last so caption hover fills cannot cover it.
        ui.painter().line_segment(
            [
                egui::pos2(panel.left(), panel.bottom()),
                egui::pos2(panel.right(), panel.bottom()),
            ],
            egui::Stroke::new(1.0_f32, palette.border),
        );
    }

    /// Paint one tab at `rect` and report what the user clicked.
    ///
    /// The caller owns the row geometry so the strip can compress, scroll and
    /// clip tabs without letting them reach the fixed title-bar controls. The
    /// label is elided to the space left of the close button, and the response
    /// keeps the full title as its accessible name.
    // One tab's paint inputs; a bundle struct would only move the same fields
    // behind an extra name at every call site.
    #[allow(clippy::too_many_arguments)]
    fn title_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: TitlePalette,
        rect: egui::Rect,
        id: TabId,
        title: &str,
        active: bool,
        modified: bool,
    ) -> TabAction {
        let response = ui.interact(rect, egui::Id::new(("title-tab", id)), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
        // The close button is created on every tab, not only while the tab is
        // hovered: once the pointer moves onto the x, the x itself becomes the
        // hovered widget, so a hover-gated button disappears under the pointer
        // and the click would activate the tab instead (BUG-051).
        // T-0515: the close x keeps its small glyph but the clickable square is
        // a 24-point target. The centre stays on the same axis, so the tab
        // layout and label insets do not move.
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 13.0, rect.center().y),
            egui::Vec2::splat(super::widgets::MIN_TARGET),
        );
        let close_response = ui.interact(
            close_rect,
            egui::Id::new(("tab-close", id)),
            egui::Sense::click(),
        );
        close_response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Close tab {title}"))
        });
        // Reserve the close-button inset only where the x is actually shown
        // (the active tab, a hovered one, or one holding keyboard focus), so a
        // background tab's label uses that space for its name (BUG-057).
        let close_shown =
            active || response.hovered() || close_response.hovered() || close_response.has_focus();
        let right_inset = if close_shown {
            TAB_LABEL_RIGHT
        } else {
            TAB_LABEL_RIGHT_HIDDEN
        };
        // A modified tab keeps room for its dot after the label (6.3).
        let dot_reserve = if modified {
            crate::design::components::MODIFIED_DOT + crate::design::components::MODIFIED_DOT_GAP
        } else {
            0.0
        };
        let max_label_width = (rect.width() - TAB_LABEL_LEFT - right_inset - dot_reserve).max(0.0);
        let (label, elided) = elide_tab_label(ui, title, max_label_width, palette.text);
        // BUG-076: an active tab uses the same selection tokens as the rail and
        // the page thumbnails, so the three surfaces cannot drift apart.
        let selection = palette.selection();
        if active {
            ui.painter().rect_filled(
                rect,
                crate::design::components::tab_corner(),
                selection.fill,
            );
            ui.painter().rect_stroke(
                rect,
                crate::design::components::tab_corner(),
                egui::Stroke::new(1.0_f32, selection.border),
                egui::StrokeKind::Inside,
            );
            // DESIGN.md 6.3: the active tab carries a 2 pt accent rule.
            let rule = egui::Rect::from_min_max(
                egui::pos2(
                    rect.left() + 2.0,
                    rect.bottom() - crate::design::components::TAB_RULE,
                ),
                egui::pos2(rect.right() - 2.0, rect.bottom()),
            );
            ui.painter()
                .rect_filled(rule, radii::corner(radii::R1), palette.accent);
        } else {
            // m-fast hover/press wash (DESIGN.md 9.2): colour only, no move.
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
            if hover > 0.0 || press > 0.0 {
                let wash = motion::mix(
                    motion::mix(egui::Color32::TRANSPARENT, palette.hover, hover),
                    palette.accent_soft,
                    press,
                );
                ui.painter()
                    .rect_filled(rect, crate::design::components::tab_corner(), wash);
            }
        }
        icon(
            ui.painter(),
            egui::Rect::from_center_size(
                egui::pos2(rect.left() + 15.0, rect.center().y),
                egui::Vec2::splat(metrics::GLYPH),
            ),
            Icon::File,
            if active {
                selection.border
            } else {
                palette.text_muted
            },
        );
        let label_color = if active {
            selection.text
        } else {
            palette.text_muted
        };
        let galley = ui
            .painter()
            .layout_no_wrap(label, tab_font(ui), label_color);
        let label_width = galley.size().x;
        ui.painter().galley(
            egui::pos2(
                rect.left() + TAB_LABEL_LEFT,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            label_color,
        );
        if modified {
            // A dot, never an asterisk (DESIGN.md 6.3).
            let dot = crate::design::components::MODIFIED_DOT;
            ui.painter().circle_filled(
                egui::pos2(
                    rect.left()
                        + TAB_LABEL_LEFT
                        + label_width
                        + crate::design::components::MODIFIED_DOT_GAP
                        + dot * 0.5,
                    rect.center().y,
                ),
                dot * 0.5,
                palette.accent,
            );
        }
        if close_shown {
            if close_response.hovered() {
                ui.painter().rect_filled(
                    close_rect.shrink(5.0),
                    radii::corner(radii::R1),
                    palette.hover,
                );
            }
            // The painted x is the 16-point glyph contract inside the 24-point
            // hit square; the square is what the pointer and keyboard target.
            icon(
                ui.painter(),
                close_rect.shrink(
                    (super::widgets::MIN_TARGET - crate::design::components::TAB_CLOSE_GLYPH) * 0.5,
                ),
                Icon::Close,
                if close_response.hovered() || close_response.has_focus() {
                    palette.text
                } else {
                    palette.text_muted
                },
            );
            if close_response.has_focus() {
                // The close x is a keyboard stop too: a focused tab must not
                // hide its own affordance, and the ring follows DESIGN.md 6.13.
                ui.painter().rect_stroke(
                    close_rect.shrink(1.0),
                    radii::corner(radii::inner(radii::R1, 1.0)),
                    egui::Stroke::new(2.0_f32, palette.text),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if response.has_focus() {
            // BUG-074 review: the title tabs had no keyboard-focus cue.
            // DESIGN.md 6.13: inside the tab rect, 2 pt text, 1 pt offset.
            ui.painter().rect_stroke(
                rect.shrink(1.0),
                radii::corner(radii::inner(radii::R2, 1.0)),
                egui::Stroke::new(2.0_f32, palette.text),
                egui::StrokeKind::Inside,
            );
        }
        if close_response.clicked() {
            return TabAction::Close;
        }
        // A compressed tab shows an ellipsis, so hovering it reveals the full
        // title. Wide tabs do not need a tooltip.
        let response = if elided {
            shell_tooltip(response, ui, title)
        } else {
            response
        };
        if response.clicked() {
            return TabAction::Activate;
        }
        TabAction::None
    }
}

impl PdfxiApp {
    /// Resize the undecorated window when the pointer is near an edge.
    ///
    /// The window has no native frame, so the shell owns the edge hit zones.
    /// The zones are deliberately thin (6 pt) and only react to the primary
    /// button, matching the behaviour of a normal Windows frame. A maximized
    /// window has no draggable frame edges, so no resize is started there.
    pub(crate) fn window_resize_handles(&self, ctx: &egui::Context) {
        if ctx.input(|input| input.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) else {
            return;
        };
        let rect = ctx.content_rect();
        let edge = 6.0;
        let left = pointer.x <= rect.left() + edge;
        let right = pointer.x >= rect.right() - edge;
        let top = pointer.y <= rect.top() + edge;
        let bottom = pointer.y >= rect.bottom() - edge;
        use egui::viewport::ResizeDirection;
        let direction = if left && top {
            Some(ResizeDirection::NorthWest)
        } else if right && top {
            Some(ResizeDirection::NorthEast)
        } else if left && bottom {
            Some(ResizeDirection::SouthWest)
        } else if right && bottom {
            Some(ResizeDirection::SouthEast)
        } else if left {
            Some(ResizeDirection::West)
        } else if right {
            Some(ResizeDirection::East)
        } else if top {
            Some(ResizeDirection::North)
        } else if bottom {
            Some(ResizeDirection::South)
        } else {
            None
        };
        let Some(direction) = direction else {
            return;
        };
        ctx.set_cursor_icon(match direction {
            ResizeDirection::NorthWest | ResizeDirection::SouthEast => egui::CursorIcon::ResizeNwSe,
            ResizeDirection::NorthEast | ResizeDirection::SouthWest => egui::CursorIcon::ResizeNeSw,
            ResizeDirection::North | ResizeDirection::South => egui::CursorIcon::ResizeVertical,
            ResizeDirection::East | ResizeDirection::West => egui::CursorIcon::ResizeHorizontal,
        });
        if ctx.input(|input| input.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }
}

impl PdfxiApp {
    /// Draw the local display-name popover while it is open.
    pub(crate) fn identity_window_ui(&mut self, ctx: &egui::Context) {
        if !self.identity_open {
            return;
        }
        let mut open = self.identity_open;
        let palette = Palette::for_mode(self.theme);
        let page = super::widgets::page_card_area(ctx);
        egui::Window::new("Your name")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_pos(page.min)
            .max_width(crate::design::components::dialog_width(page.width()))
            .max_height(page.height())
            .constrain_to(page)
            .show(ctx, |ui| {
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                egui::ScrollArea::vertical()
                    .id_salt("identity-body")
                    .max_height(super::widgets::card_body_height(page, 40.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.label("Shown on comments and signatures. It stays on this machine.");
                        ui.add(
                            crate::ui::shell::widgets::text_box(&mut self.identity_name)
                                .desired_width(220.0_f32.min(page.width() - 30.0).max(80.0)),
                        );
                        if super::widgets::shell_button(
                            ui,
                            palette,
                            "Save",
                            crate::design::ButtonKind::Main,
                        )
                        .clicked()
                        {
                            self.dispatch(
                                AppCommand::SetDisplayName(self.identity_name.clone()),
                                Some(ui.ctx()),
                            );
                            self.identity_open = false;
                        }
                    });
            });
        self.identity_open = open && self.identity_open;
    }
}

/// Small circular avatar showing the local initials.
fn avatar_button(ui: &mut egui::Ui, palette: TitlePalette, initials: &str) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(TITLE_BUTTON, TITLE_BUTTON), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Local display name")
    });
    ui.painter()
        .circle_filled(rect.center(), 13.0, palette.surface);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initials,
        TypeRole::Label.font_id_sized_in(ui, 10.0),
        palette.text,
    );
    shell_tooltip(response, ui, "Local display name")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::ThemeMode;
    use crate::design::contrast_ratio;
    use crate::design::metrics;
    use crate::ui::shell::widgets::tests::{draw_scene, pixel};
    use egui::{Pos2, Rect, Vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::cell::Cell;

    /// Every tab count the acceptance check names, at both target window sizes.
    const TAB_COUNTS: [usize; 4] = [1, 6, 11, 30];
    /// Both shipped window sizes, in UI points.
    const WINDOW_SIZES: [Vec2; 2] = [Vec2::new(1067.0, 667.0), Vec2::new(2560.0, 1400.0)];
    /// Title-bar controls that must stay clear of every tab.
    const CONTROL_LABELS: [&str; 8] = [
        "New tab",
        "Settings",
        "Switch theme",
        "Help",
        "Local display name",
        "Minimize",
        "Maximize",
        "Close",
    ];

    /// Open `count` model-only tabs (no file is read) with distinct long titles.
    fn app_with_tabs(count: usize, style: WindowControlStyle) -> PdfxiApp {
        let mut app = PdfxiApp::new();
        app.set_window_controls(style);
        for index in 0..count {
            let path = format!(
                "C:/PDFXI title bar tests/Report {index:02} of {count:02} with a long descriptive title.pdf"
            );
            app.open_document(std::path::Path::new(&path));
        }
        app
    }

    /// Render the real title bar in a window of `size`.
    fn title_harness(app: PdfxiApp, size: Vec2) -> Harness<'static, PdfxiApp> {
        Harness::builder().with_size(size).build_state(
            |ctx, app: &mut PdfxiApp| {
                let palette = TitlePalette::for_mode(ThemeMode::Light);
                egui::TopBottomPanel::top("title-bar-test")
                    .exact_height(metrics::TITLE_BAR)
                    .frame(egui::Frame::new().fill(palette.background))
                    .show(ctx, |ui| app.title_bar_ui(ui, palette));
            },
            app,
        )
    }

    fn screen_rect(size: Vec2) -> Rect {
        Rect::from_min_size(Pos2::ZERO, size)
    }

    /// No visible part of any tab may sit on top of a title-bar control.
    fn assert_no_control_overlap(
        harness: &mut Harness<'_, PdfxiApp>,
        size: Vec2,
        count: usize,
        style: WindowControlStyle,
    ) {
        let screen = screen_rect(size);
        let strip = harness.get_by_label("Tab strip").rect();
        assert!(
            strip.width() > 0.0,
            "{count} tabs {style:?}: the tab strip has no width at {size:?}"
        );
        let controls: Vec<(String, Rect)> = {
            // The bell's accessible name carries the live unread count, so read
            // it from the same app instead of hard-coding "0 unread".
            let unread = harness.state_mut().notification_badge_count();
            let bell = format!(
                "Notifications, {} unread",
                crate::ui::shell::widgets::badge_text(unread)
            );
            let mut labels: Vec<String> = CONTROL_LABELS
                .iter()
                .map(|label| (*label).to_owned())
                .collect();
            labels.push(bell);
            labels
                .into_iter()
                .map(|label| {
                    let rect = harness.get_by_label(&label).rect();
                    (label, rect)
                })
                .collect()
        };
        for (label, rect) in &controls {
            assert!(
                rect.width() > 0.0
                    && rect.left() >= screen.left() - 0.5
                    && rect.right() <= screen.right() + 0.5,
                "{count} tabs {style:?} at {size:?}: control {label:?} is not fully visible \
                 (rect {rect:?}, screen {screen:?})"
            );
        }
        let titles: Vec<String> = harness
            .state()
            .tab_strip_snapshot()
            .into_iter()
            .map(|(_, title, _)| title)
            .collect();
        for title in titles {
            let rect = harness.get_by_label(&title).rect();
            let visible = rect.intersect(strip).intersect(screen);
            for (label, control) in &controls {
                let overlap = visible.intersect(*control);
                assert!(
                    overlap.width() <= 0.5 || overlap.height() <= 0.5,
                    "{count} tabs {style:?} at {size:?}: tab {title:?} paints over {label:?} \
                     (tab rect {rect:?}, control rect {control:?}, strip {strip:?})"
                );
            }
        }
    }

    /// The active tab is fully inside the visible tab strip.
    fn assert_active_tab_visible(harness: &Harness<'_, PdfxiApp>, size: Vec2, step: &str) {
        let screen = screen_rect(size);
        let strip = harness.get_by_label("Tab strip").rect();
        let (_, title, _) = harness
            .state()
            .tab_strip_snapshot()
            .into_iter()
            .find(|(_, _, active)| *active)
            .expect("one active tab");
        let rect = harness.get_by_label(&title).rect();
        let visible = rect.intersect(strip);
        assert!(
            (visible.width() - rect.width()).abs() <= 0.5
                && (visible.height() - rect.height()).abs() <= 0.5,
            "{step}: active tab {title:?} is not fully visible (rect {rect:?}, clip {strip:?})"
        );
        assert!(
            rect.left() >= screen.left() - 0.5 && rect.right() <= screen.right() + 0.5,
            "{step}: active tab {title:?} is off screen {screen:?} (rect {rect:?})"
        );
    }

    /// BUG-047: tabs never overlap the New tab button, the right-hand controls
    /// or the caption buttons, at either window size and control style.
    #[test]
    fn tabs_never_overlap_the_title_bar_controls() {
        for style in [WindowControlStyle::Windows, WindowControlStyle::MacOs] {
            for size in WINDOW_SIZES {
                for count in TAB_COUNTS {
                    let mut harness = title_harness(app_with_tabs(count, style), size);
                    harness.run();
                    assert_no_control_overlap(&mut harness, size, count, style);
                }
            }
        }
    }

    /// The active tab stays scrolled into view when the selection changes.
    #[test]
    fn active_tab_stays_visible_with_thirty_tabs() {
        for style in [WindowControlStyle::Windows, WindowControlStyle::MacOs] {
            for size in WINDOW_SIZES {
                let mut app = app_with_tabs(30, style);
                let ids: Vec<TabId> = app
                    .tab_strip_snapshot()
                    .into_iter()
                    .map(|(id, _, _)| id)
                    .collect();
                let first = *ids.first().expect("30 tabs");
                let last = *ids.last().expect("30 tabs");
                app.activate_tab(first);
                let mut harness = title_harness(app, size);
                harness.run();
                assert_active_tab_visible(&harness, size, "first tab active");

                harness.state_mut().activate_tab(last);
                harness.run();
                assert_active_tab_visible(&harness, size, "last tab active");

                harness.state_mut().activate_tab(first);
                harness.run();
                assert_active_tab_visible(&harness, size, "first tab active again");
            }
        }
    }

    /// BUG-234: making the window smaller hid the active tab.
    #[test]
    fn active_tab_stays_visible_when_the_window_shrinks() {
        let wide = egui::vec2(1440.0, 900.0);
        let small = egui::vec2(800.0, 512.0);
        let mut app = app_with_tabs(8, WindowControlStyle::Windows);
        let last = app.tab_strip_snapshot().last().expect("tabs").0;
        app.activate_tab(last);
        let mut harness = title_harness(app, wide);
        harness.run();
        assert_active_tab_visible(&harness, wide, "wide");
        harness.set_size(small);
        harness.run();
        assert_active_tab_visible(&harness, small, "after shrinking");
    }

    /// BUG-234: a longer name after Save as must not push the active tab out.
    #[test]
    fn active_tab_stays_visible_when_its_name_gets_longer() {
        let size = egui::vec2(800.0, 512.0);
        for count in 2..=8 {
            let mut app = app_with_tabs(count, WindowControlStyle::Windows);
            for (index, tab) in app.tab_strip_snapshot().into_iter().enumerate() {
                app.activate_tab(tab.0);
                app.state
                    .active_tab_mut()
                    .expect("a tab")
                    .replace_path(std::path::Path::new(&format!("{index}.pdf")));
            }
            let mut harness = title_harness(app, size);
            harness.run();
            assert_active_tab_visible(&harness, size, "short name");
            harness
                .state_mut()
                .state
                .active_tab_mut()
                .expect("a tab")
                .replace_path(std::path::Path::new(
                    "a much longer name that needs the widest tab there is.pdf",
                ));
            harness.run();
            assert_active_tab_visible(&harness, size, "longer name");
        }
    }

    /// Offscreen pictures for the BUG-234 visual review: a strip that was not
    /// scrolled in a wide window is drawn in a small one.
    #[test]
    fn shrunk_window_pictures() {
        use crate::settings::ThemePreference;
        use crate::ui::shell::shots::{draw_with_scale, write_bmp};
        let Some(folder) = std::env::var_os("PDFXI_TAB_SHOTS").map(std::path::PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("picture folder");
        for (theme, label) in [
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            let mut app = app_with_tabs(4, WindowControlStyle::Windows);
            app.set_theme_for_picture(theme);
            let last = app.tab_strip_snapshot().last().expect("tabs").0;
            app.activate_tab(last);
            let mut wide = Some(TabStripMemory {
                offset: 0.0,
                active: Some(last),
                sizes: (1200.0, 1200.0),
            });
            let size = egui::vec2(800.0, 512.0);
            let frame = draw_with_scale(&mut app, size, None, 1.0, &mut |app, ctx| {
                if let Some(wide) = wide.take() {
                    let id = egui::Id::new("shell-title-tab-strip");
                    ctx.data_mut(|data| data.insert_temp(id, wide));
                }
                app.frame_ui(ctx);
            });
            write_bmp(&folder.join(format!("{label}-800.bmp")), &frame);
        }
    }

    /// Settings stays clickable with thirty tabs.
    #[test]
    fn settings_opens_with_thirty_tabs() {
        for style in [WindowControlStyle::Windows, WindowControlStyle::MacOs] {
            for size in WINDOW_SIZES {
                let mut harness = title_harness(app_with_tabs(30, style), size);
                harness.run();
                harness.get_by_label("Settings").click();
                harness.run();
                harness.get_by_label("Window controls");
            }
        }
    }

    /// Move, press and release at `pos`, one frame each: a real pointer click.
    fn click_at(harness: &mut Harness<'_, PdfxiApp>, pos: egui::Pos2) {
        harness.event(egui::Event::PointerMoved(pos));
        harness.step();
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.step();
        }
        harness.run_steps(2);
    }

    /// D-04 review: the Settings popover is a bounded ~200-220 pt panel, not a
    /// screen-wide strip, at both reference sizes; at the 800x400 minimum its
    /// body scrolls so the last control stays reachable.
    #[test]
    fn settings_popover_stays_bounded_and_scrolls_at_the_minimum() {
        for size in [Vec2::new(1280.0, 800.0), Vec2::new(800.0, 512.0)] {
            let mut harness = title_harness(app_with_tabs(1, WindowControlStyle::Windows), size);
            harness.run();
            harness.get_by_label("Settings").click();
            harness.run();
            let row = harness.get_by_label("Follow system").rect();
            assert!(
                row.width() >= 200.0 && row.width() <= 260.0,
                "{size:?}: the settings row must stay bounded, got {:?}",
                row.width()
            );
            // The popup itself, not a row in it that has its own limit
            // (BUG-195).
            let frame: Rect = harness
                .ctx
                .data(|data| data.get_temp(egui::Id::new("pdfxi.settings-frame")))
                .expect("the popup is drawn");
            assert!(
                frame.width() >= SETTINGS_WIDTH && frame.width() <= SETTINGS_WIDTH + 20.0,
                "{size:?}: the popup is as wide as planned, got {frame:?}"
            );
            assert!(
                frame.right() <= size.x && frame.left() >= 0.0,
                "{size:?}: the popover must stay inside the window: {frame:?}"
            );
            assert!(
                harness_screen_contains(&harness, "Clear", size),
                "{size:?}: the whole popover must fit without scrolling, Clear is {:?}",
                harness.get_by_label("Clear").rect()
            );
        }

        // The product minimum: the popover body is scrollable, so the last
        // control ("Clear") can be brought inside the window.
        let size = Vec2::new(800.0, 400.0);
        let mut harness = title_harness(app_with_tabs(1, WindowControlStyle::Windows), size);
        harness.run();
        harness.get_by_label("Settings").click();
        harness.run();
        let wheel_at = harness.get_by_label("Theme").rect().center();
        let mut steps = 0;
        while !harness_screen_contains(&harness, "Clear", size) && steps < 40 {
            harness.event(egui::Event::PointerMoved(wheel_at));
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -2.0),
                modifiers: egui::Modifiers::NONE,
            });
            harness.run();
            steps += 1;
        }
        assert!(
            steps < 40,
            "wheel scrolling must reach the last settings control at 800x400"
        );
    }

    /// Whether a labelled node is inside a `size` window.
    fn harness_screen_contains(harness: &Harness<'_, PdfxiApp>, label: &str, size: Vec2) -> bool {
        let rect = harness.get_by_label(label).rect();
        rect.bottom() <= size.y && rect.right() <= size.x && rect.top() >= 0.0
    }

    /// D-04 observed defect: the Light theme radio only reacted on its small
    /// circle. DESIGN.md 6.7/10 make the whole label row the hit target, so a
    /// click in the empty right-hand part of the row selects Light.
    #[test]
    fn the_whole_light_radio_row_is_clickable() {
        let mut harness = title_harness(
            app_with_tabs(1, WindowControlStyle::Windows),
            WINDOW_SIZES[0],
        );
        harness.run();
        harness.get_by_label("Settings").click();
        harness.run();
        let row = harness
            .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Light")
            .rect();
        assert!(
            row.width() >= 180.0,
            "the choice row must span the popover, not only its glyph: {row:?}"
        );
        assert!(
            row.height() >= 24.0,
            "the choice row must meet the 24-point hit target: {row:?}"
        );
        // Far right of the row: well clear of the 16-point circle.
        click_at(&mut harness, egui::pos2(row.right() - 4.0, row.center().y));
        assert_eq!(
            harness.state().theme_preference(),
            ThemePreference::Light,
            "a click on the label row must select Light"
        );
    }

    /// D-04: the Reduce motion checkbox is the same full-row target and turns
    /// the in-app motion preference on, persisting it.
    #[test]
    fn the_reduce_motion_checkbox_is_a_full_row_and_persists() {
        let path = std::env::temp_dir().join(format!(
            "pdfxi-title-prefs-{}-{:?}.toml",
            std::process::id(),
            std::thread::current().id()
        ));
        let mut app = app_with_tabs(1, WindowControlStyle::Windows);
        app.shell_prefs_path = Some(path.clone());
        let mut harness = title_harness(app, WINDOW_SIZES[0]);
        harness.run();
        harness.get_by_label("Settings").click();
        harness.run();
        let row = harness.get_by_label("Reduce motion").rect();
        assert!(
            row.width() >= 180.0,
            "the checkbox row must span the popover: {row:?}"
        );
        click_at(&mut harness, egui::pos2(row.right() - 4.0, row.center().y));
        harness.run_steps(2);
        assert!(
            harness.state().shell_prefs.reduce_motion,
            "the click at the far end of the row must toggle the preference"
        );
        assert!(
            crate::ui::shell::preferences::load(&path).reduce_motion,
            "the preference is written to shell.toml"
        );
        let _ = std::fs::remove_file(path);
    }

    /// BUG-076: the unread count was a separate label that pushed Help away
    /// from the bell and made the right-hand buttons look uneven. The raw
    /// number must not be a node at all; the badge is painted on the bell.
    #[test]
    fn unread_count_is_a_badge_on_the_bell_not_a_separate_label() {
        let mut harness = title_harness(
            app_with_unread(WindowControlStyle::Windows),
            WINDOW_SIZES[0],
        );
        harness.run();
        assert!(
            harness.query_by_label("1").is_none(),
            "the unread number must be painted in the badge, not laid out as a node"
        );
        let bell = harness.get_by_label("Notifications, 1 unread").rect();
        assert!(
            (bell.width() - TITLE_BUTTON).abs() < 0.5,
            "the bell must stay a {TITLE_BUTTON} pt button: {bell:?}"
        );
    }

    /// BUG-074 review: a focused title tab must paint a visible ring.
    #[test]
    fn title_tab_paints_a_focus_ring() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = TitlePalette::for_mode(mode);
            let id = TabId::from_u64(77);
            let tab_id = egui::Id::new(("title-tab", id));
            let render = |focus: bool| {
                let mut app = PdfxiApp::new();
                let mut draw = |ui: &mut egui::Ui, target: &Cell<Option<Rect>>| {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        let rect =
                            Rect::from_min_size(Pos2::new(8.0, 30.0), Vec2::new(200.0, 32.0));
                        app.title_tab(ui, palette, rect, id, "Report", false, false);
                        if focus {
                            ui.memory_mut(|memory| memory.request_focus(tab_id));
                        }
                        target.set(Some(rect));
                    });
                };
                let (frame, rect) =
                    draw_scene(mode, Vec2::new(260.0, 100.0), None, false, 6, &mut draw);
                (frame, rect.expect("the tab was drawn"))
            };
            let (plain, rect) = render(false);
            let (focused, focused_rect) = render(true);
            assert_eq!(rect, focused_rect, "{mode:?}: the tab moved");
            // DESIGN.md 6.13: the ring is inside the tab rect, 2 pt text.
            let x = rect.left() + 2.0;
            let y = rect.center().y;
            let plain_pixel = pixel(&plain, x, y);
            let focus_pixel = pixel(&focused, x, y);
            assert_ne!(
                focus_pixel, plain_pixel,
                "{mode:?}: no focus ring was painted"
            );
            let ratio = contrast_ratio(focus_pixel, plain_pixel);
            assert!(ratio >= 3.0, "{mode:?}: focus ring contrast {ratio}");
        }
    }

    /// D-05 (DESIGN.md 6.3): the active tab carries its 2 pt accent rule and a
    /// modified tab paints a dot after the label, never an asterisk.
    #[test]
    fn the_active_tab_has_an_accent_rule_and_a_modified_dot() {
        use crate::ui::shell::widgets::tests::Frame;
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = TitlePalette::for_mode(mode);
            let id = TabId::from_u64(79);
            let tab_rect =
                Rect::from_min_size(Pos2::new(8.0, 30.0), Vec2::new(220.0, metrics::TAB));
            let render = |active: bool, modified: bool| {
                let mut app = PdfxiApp::new();
                let mut draw = |ui: &mut egui::Ui, _target: &Cell<Option<Rect>>| {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        app.title_tab(ui, palette, tab_rect, id, "Report", active, modified);
                    });
                };
                let (frame, _) =
                    draw_scene(mode, Vec2::new(260.0, 100.0), None, false, 6, &mut draw);
                frame
            };
            let count_accent = |frame: &Frame| {
                let mut count = 0;
                for y in (tab_rect.top() as usize)..(tab_rect.bottom() as usize) {
                    for x in (tab_rect.left() as usize)..(tab_rect.right() as usize) {
                        if pixel(frame, x as f32, y as f32) == palette.accent {
                            count += 1;
                        }
                    }
                }
                count
            };
            let plain = render(false, false);
            let active = render(true, false);
            let modified = render(false, true);
            // The rule is exactly the bottom 2 pt of the active tab.
            let bottom = tab_rect.bottom() as usize;
            for row in [bottom - 1, bottom - 2] {
                assert_eq!(
                    pixel(&active, tab_rect.center().x, row as f32),
                    palette.accent,
                    "{mode:?}: the active tab has no 2 pt accent rule at row {row}"
                );
            }
            assert_ne!(
                pixel(&active, tab_rect.center().x, (bottom - 3) as f32),
                palette.accent,
                "{mode:?}: the active rule is thicker than 2 pt"
            );
            assert_ne!(
                pixel(&plain, tab_rect.center().x, tab_rect.bottom() - 1.0),
                palette.accent,
                "{mode:?}: an inactive tab painted the active rule"
            );
            // The modified dot is the only accent ink on an inactive tab, and
            // it is a round dot of the 4 pt token (never an asterisk).
            assert_eq!(
                count_accent(&plain),
                0,
                "{mode:?}: an unmodified inactive tab painted accent ink"
            );
            assert!(
                count_accent(&modified) > 0,
                "{mode:?}: a modified tab painted no dot"
            );
            let mut dot = Rect::NOTHING;
            for y in (tab_rect.top() as usize)..(tab_rect.bottom() as usize) {
                for x in (tab_rect.left() as usize)..(tab_rect.right() as usize) {
                    if pixel(&modified, x as f32, y as f32) == palette.accent
                        && (y as f32) < tab_rect.bottom() - 3.0
                    {
                        dot = dot.union(Rect::from_min_size(
                            Pos2::new(x as f32, y as f32),
                            Vec2::splat(1.0),
                        ));
                    }
                }
            }
            let dot_size = dot.size();
            let expected = crate::design::components::MODIFIED_DOT;
            // The exact-accent core of a 4 pt disc is 2-3 px; a round mark is
            // square-ish, while an asterisk or other text mark is not.
            assert!(
                dot_size.x >= expected - 2.0
                    && dot_size.x <= expected + 2.0
                    && dot_size.y >= expected - 2.0
                    && dot_size.y <= expected + 2.0
                    && (dot_size.x - dot_size.y).abs() <= 1.5,
                "{mode:?}: the modified mark is {dot_size:?}, not a {expected} pt round dot"
            );
        }
    }

    /// D-04 review: the tab close x is a keyboard stop too. When it holds
    /// focus it must be painted (not only while active or hovered) and carry
    /// the inside 2 pt ring.
    #[test]
    fn a_focused_tab_close_x_is_painted_and_ringed() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = TitlePalette::for_mode(mode);
            let id = TabId::from_u64(78);
            let close_id = egui::Id::new(("tab-close", id));
            let tab_rect = Rect::from_min_size(Pos2::new(8.0, 30.0), Vec2::new(200.0, 32.0));
            let close_rect = Rect::from_center_size(
                Pos2::new(tab_rect.right() - 13.0, tab_rect.center().y),
                Vec2::splat(crate::ui::shell::widgets::MIN_TARGET),
            );
            let render = |focus: bool| {
                let mut app = PdfxiApp::new();
                let mut draw = |ui: &mut egui::Ui, _target: &Cell<Option<Rect>>| {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        app.title_tab(ui, palette, tab_rect, id, "Report", false, false);
                        if focus {
                            ui.memory_mut(|memory| memory.request_focus(close_id));
                        }
                    });
                };
                let (frame, _) =
                    draw_scene(mode, Vec2::new(260.0, 100.0), None, false, 6, &mut draw);
                frame
            };
            let plain = render(false);
            let focused = render(true);
            // The x itself is painted in the text colour.
            let centre = close_rect.center();
            assert_ne!(
                pixel(&focused, centre.x, centre.y),
                pixel(&plain, centre.x, centre.y),
                "{mode:?}: a focused close x must be painted"
            );
            // And the ring sits just inside its 24-point square.
            let x = close_rect.left() + 2.0;
            let y = close_rect.center().y;
            let plain_pixel = pixel(&plain, x, y);
            let focus_pixel = pixel(&focused, x, y);
            assert_ne!(focus_pixel, plain_pixel, "{mode:?}: no close-x ring");
            let ratio = contrast_ratio(focus_pixel, plain_pixel);
            assert!(ratio >= 3.0, "{mode:?}: close-x ring contrast {ratio}");
        }
    }

    /// T-0515: the tab close x and the three macOS traffic lights are 24-point
    /// targets; only the painted glyph stays small.
    #[test]
    fn title_bar_close_targets_meet_the_24_point_target() {
        let size = Vec2::new(1280.0, 64.0);
        let mut windows = title_harness(app_with_tabs(2, WindowControlStyle::Windows), size);
        windows.run_steps(3);
        let title = windows.state().tab_strip_snapshot()[0].1.clone();
        let close = windows.get_by_label(&format!("Close tab {title}")).rect();
        assert!(
            close.width() >= 23.5 && close.height() >= 23.5,
            "the tab close target is {close:?}"
        );

        let mut macos = title_harness(app_with_tabs(1, WindowControlStyle::MacOs), size);
        macos.run_steps(3);
        for label in ["Close", "Minimize", "Maximize"] {
            let rect = macos.get_by_label(label).rect();
            assert!(
                rect.width() >= 23.5 && rect.height() >= 23.5,
                "the {label} traffic light target is {rect:?}"
            );
        }
    }

    /// BUG-076: with an unread count the five right-hand controls keep one
    /// size, one row and equal gaps.
    #[test]
    fn title_bar_controls_are_evenly_spaced_with_an_unread_badge() {
        for style in [WindowControlStyle::Windows, WindowControlStyle::MacOs] {
            let mut harness = title_harness(app_with_unread(style), WINDOW_SIZES[0]);
            harness.run();
            let mut rects: Vec<(&str, Rect)> = [
                "Local display name",
                "Notifications, 1 unread",
                "Help",
                "Switch theme",
                "Settings",
            ]
            .into_iter()
            .map(|label| (label, harness.get_by_label(label).rect()))
            .collect();
            rects.sort_by(|left, right| left.1.left().total_cmp(&right.1.left()));
            for (label, rect) in &rects {
                assert!(
                    (rect.width() - TITLE_BUTTON).abs() < 0.5
                        && (rect.height() - TITLE_BUTTON).abs() < 0.5,
                    "{style:?} {label} is not a {TITLE_BUTTON} pt button: {rect:?}"
                );
            }
            let centre = rects[0].1.center().y;
            for (label, rect) in &rects {
                assert!(
                    (rect.center().y - centre).abs() < 0.5,
                    "{style:?} {label} is off the row: {rect:?}"
                );
            }
            let gaps: Vec<f32> = rects
                .windows(2)
                .map(|pair| pair[1].1.left() - pair[0].1.right())
                .collect();
            for gap in &gaps {
                assert!(
                    (gap - gaps[0]).abs() < 0.5,
                    "{style:?}: unequal title-bar gaps {gaps:?}"
                );
            }
        }
    }

    /// BUG-115: the chrome icon-uniqueness test omitted the title bar. The
    /// New tab button paints the conventional plus and dispatches OpenDialog,
    /// while the Pages panel's Add page also paints Plus. That is the one
    /// documented same-glyph pair; every other title-bar control glyph must be
    /// unique against the command bar (fixed buttons and feature tiles), rail,
    /// tools rows, bottom bar and side-panel actions.
    #[test]
    fn title_bar_icons_share_only_the_documented_plus_with_add_page() {
        use crate::design::Icon;
        use crate::ui::shell::capabilities::{
            Capabilities, command_bar_features, rail_items, tool_rows,
        };

        let mut chrome: Vec<(&str, Icon)> = Vec::new();
        for button in command_bar_features(Capabilities::available()) {
            chrome.push((button.command.label(), button.icon));
        }
        for item in rail_items(Capabilities::available()) {
            chrome.push((item.label(), item.icon()));
        }
        for row in tool_rows() {
            chrome.push((row.command.label(), row.icon));
        }
        chrome.extend([
            (
                "previous-page",
                crate::ui::shell::bottom_bar::ICON_PREVIOUS_PAGE,
            ),
            ("next-page", crate::ui::shell::bottom_bar::ICON_NEXT_PAGE),
            ("zoom-out", crate::ui::shell::bottom_bar::ICON_ZOOM_OUT),
            ("zoom-in", crate::ui::shell::bottom_bar::ICON_ZOOM_IN),
            (
                "toggle-fullscreen",
                crate::ui::shell::bottom_bar::ICON_FULLSCREEN,
            ),
            (
                "start-presentation",
                crate::ui::shell::bottom_bar::ICON_PRESENT,
            ),
            (
                "refresh-library",
                crate::ui::shell::side_panel::ICON_REFRESH,
            ),
            ("page-menu", crate::ui::shell::side_panel::ICON_PAGE_MENU),
            ("add-page", crate::ui::shell::side_panel::ICON_ADD_PAGE),
            (
                "toggle-grid",
                crate::ui::shell::side_panel::ICON_TOGGLE_GRID,
            ),
            // The alternate layout glyph, painted when the panel is in grid
            // view (side_panel.rs). It dispatches the same ToggleGrid command.
            (
                "toggle-grid-list",
                crate::ui::shell::side_panel::ICON_TOGGLE_LIST,
            ),
        ]);
        // The fixed command-bar buttons (Open, Print, Undo, Redo, both
        // rotations, Fit, Actual, Tools, Find). `bar_items` is private to
        // `command_bar.rs`, which this task does not own, so they are repeated
        // here from the same list the full uniqueness test walks in
        // `every_chrome_command_has_one_unique_icon`. The zoom pair is already
        // above through the bottom-bar constants.
        chrome.extend([
            ("open-dialog", Icon::File),
            ("print", Icon::Print),
            ("undo", Icon::Undo),
            ("redo", Icon::Redo),
            ("rotate-counterclockwise", Icon::RotateLeft),
            ("rotate-clockwise", Icon::RotateRight),
            ("fit-page", Icon::FitPage),
            ("actual-size", Icon::ActualSize),
            ("toggle-tools", Icon::Tools),
            ("toggle-find", Icon::Search),
        ]);

        // Every title-bar control glyph: New tab, the bell, Help, the theme
        // toggle in both modes, Settings, the tab close x and the window
        // controls. Window controls are not commands, so they are keyed by
        // their surface, not by an AppCommand label. The title bar reuses Close
        // for the tab x and the close caption on purpose; this test compares
        // title-bar glyphs against chrome commands, not against each other.
        //
        // The product logo and the per-tab document marker also paint
        // `Icon::File`. They are decorations that deliberately reuse the
        // document glyph, not controls, so they are not in this list; they
        // share it with Open's document icon by design.
        let title_bar = [
            ("title:new-tab", Icon::Plus),
            ("title:bell", Icon::Bell),
            ("title:help", Icon::Help),
            ("title:theme-light", theme_glyph(ThemeMode::Light)),
            ("title:theme-dark", theme_glyph(ThemeMode::Dark)),
            ("title:settings", Icon::Gear),
            ("title:tab-close", Icon::Close),
            ("title:close", Icon::Close),
            ("title:minimize", Icon::Minimize),
            ("title:maximize", Icon::Maximize),
        ];
        let mut shared = Vec::new();
        for (title_key, title_icon) in title_bar {
            for (chrome_key, chrome_icon) in &chrome {
                if title_icon == *chrome_icon {
                    shared.push((title_key, *chrome_key, title_icon));
                }
            }
        }
        // Documented exception: New tab and Add page both use the conventional
        // plus for different jobs in different chrome. Any other collision makes
        // this list longer and fails.
        assert_eq!(
            shared,
            vec![("title:new-tab", "add-page", Icon::Plus)],
            "the title bar may share only the documented New tab / Add page plus"
        );
    }

    fn app_with_unread(style: WindowControlStyle) -> PdfxiApp {
        let mut app = app_with_tabs(1, style);
        // Keep the store entirely in memory. The first version wrote a shared
        // `unread-<pid>-<style>.tsv`: two title-bar tests running in parallel
        // in the same process could load each other's file or remove it
        // between the save and the badge read (BUG-074 review flake). A
        // missing path loads an empty store, so `load` here touches no file.
        let mut store =
            crate::ui::shell::notifications::NotificationStore::load(std::path::PathBuf::new());
        store.record("Document saved", "report.pdf");
        app.notifications.store = Some(store);
        assert_eq!(
            app.notification_badge_count(),
            1,
            "the test app must carry one unread notification"
        );
        app
    }

    /// Every tab keeps its full accessible name and close-button name.
    #[test]
    fn tabs_keep_full_accessible_names() {
        for count in TAB_COUNTS {
            let mut harness = title_harness(
                app_with_tabs(count, WindowControlStyle::Windows),
                WINDOW_SIZES[0],
            );
            harness.run();
            let tabs = harness.state().tab_strip_snapshot();
            for (_, title, active) in &tabs {
                harness.get_by_label(title);
                if *active {
                    harness.get_by_label(&format!("Close tab {title}"));
                }
            }
        }
    }

    /// The mouse wheel over the strip scrolls it horizontally.
    #[test]
    fn mouse_wheel_over_the_strip_scrolls_it() {
        let mut harness = title_harness(
            app_with_tabs(30, WindowControlStyle::Windows),
            WINDOW_SIZES[0],
        );
        harness.run();
        let strip = harness.get_by_label("Tab strip").rect();
        let (_, last_title, _) = harness
            .state()
            .tab_strip_snapshot()
            .into_iter()
            .last()
            .expect("30 tabs");
        let before = harness.get_by_label(&last_title).rect();
        harness.hover_at(strip.center());
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 1.0),
            modifiers: egui::Modifiers::NONE,
        });
        // Hovering an elided tab shows a tooltip, which keeps requesting
        // repaints; step a fixed number of frames instead of `run`.
        harness.run_steps(2);
        let after = harness.get_by_label(&last_title).rect();
        assert!(
            after.left() > before.left() + 1.0,
            "wheel up over the strip must reveal earlier tabs and move the last tab right \
             (before {before:?}, after {after:?}, strip {strip:?})"
        );
    }

    /// The window drag area still wins over empty strip space.
    #[test]
    fn window_drag_still_starts_in_free_tab_strip_space() {
        let mut harness = title_harness(
            app_with_tabs(1, WindowControlStyle::Windows),
            WINDOW_SIZES[0],
        );
        harness.run();
        let strip = harness.get_by_label("Tab strip").rect();
        let point = egui::pos2(strip.right() - 20.0, strip.center().y);
        harness.hover_at(point);
        harness.run_steps(1);
        harness.event(egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
        harness.event(egui::Event::PointerMoved(point + egui::vec2(18.0, 0.0)));
        harness.run_steps(1);
        let commands = harness
            .output()
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or_else(Vec::new, |viewport| viewport.commands.clone());
        assert!(
            commands.contains(&egui::ViewportCommand::StartDrag),
            "dragging free tab-strip space must still start a window drag; commands {commands:?}"
        );
    }

    /// An elided label fits the space left of the close button.
    #[test]
    fn elided_tab_label_fits_before_the_close_button() {
        let title = "A very long quarterly report title with plenty of words";
        let mut harness = Harness::builder()
            .with_size(Vec2::new(400.0, 100.0))
            .build_ui_state(
                |ui, out: &mut Option<(String, bool)>| {
                    *out = Some(elide_tab_label(ui, title, 30.0, egui::Color32::WHITE));
                },
                None,
            );
        harness.run();
        let (label, elided) = harness.state().clone().expect("label was measured");
        assert!(elided, "a long title must be marked elided");
        let font = harness
            .ctx
            .style()
            .text_styles
            .get(&TypeRole::Title.text_style())
            .cloned()
            .unwrap_or_else(|| TypeRole::Title.fallback_font_id());
        let width = harness.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(label.clone(), font, egui::Color32::WHITE)
                .size()
                .x
        });
        assert!(
            width <= 30.0,
            "elided label {label:?} is {width} pt wide, over the 30 pt text area"
        );
        assert!(label.ends_with('\u{2026}'));
    }

    #[test]
    fn tab_strip_layout_handles_zero_width() {
        let layout = tab_strip_layout(0.0, &[200.0, 200.0, 200.0], None);
        assert_eq!(layout.widths, vec![TAB_INACTIVE_MIN_WIDTH; 3]);
        assert!(layout.needs_scroll, "zero width can never fit three tabs");
        assert!(
            (layout.content_width - (3.0 * TAB_INACTIVE_MIN_WIDTH + 2.0 * TAB_GAP)).abs() < 0.01
        );

        let empty = tab_strip_layout(500.0, &[], None);
        assert!(empty.widths.is_empty());
        assert_eq!(empty.content_width, 0.0);
        assert!(!empty.needs_scroll);
    }

    #[test]
    fn tab_strip_layout_keeps_one_tab_at_its_natural_width() {
        let layout = tab_strip_layout(300.0, &[180.0], None);
        assert_eq!(layout.widths, vec![180.0]);
        assert_eq!(layout.content_width, 180.0);
        assert!(!layout.needs_scroll);
    }

    #[test]
    fn tab_strip_layout_clamps_natural_widths() {
        assert_eq!(
            tab_strip_layout(400.0, &[999.0], None).widths,
            vec![TAB_MAX_WIDTH]
        );
        assert_eq!(
            tab_strip_layout(400.0, &[1.0], None).widths,
            vec![TAB_INACTIVE_MIN_WIDTH]
        );
    }

    #[test]
    fn tab_strip_layout_shrinks_many_tabs_evenly() {
        let layout = tab_strip_layout(400.0, &[200.0, 200.0, 200.0], None);
        assert!(!layout.needs_scroll);
        assert!((layout.content_width - 400.0).abs() < 0.01);
        for width in &layout.widths {
            assert!(
                *width >= TAB_INACTIVE_MIN_WIDTH,
                "a tab shrank below the minimum"
            );
            assert!(*width <= TAB_MAX_WIDTH, "a tab grew past the maximum");
        }
        let first = layout.widths[0];
        for width in &layout.widths {
            assert!(
                (width - first).abs() < 0.01,
                "equal natural widths must shrink equally"
            );
        }
    }

    #[test]
    fn tab_strip_layout_scrolls_below_the_minimum() {
        let layout = tab_strip_layout(200.0, &[200.0, 200.0, 200.0], None);
        assert_eq!(layout.widths, vec![TAB_INACTIVE_MIN_WIDTH; 3]);
        assert!(layout.needs_scroll);
        assert!(
            (layout.content_width - (3.0 * TAB_INACTIVE_MIN_WIDTH + 2.0 * TAB_GAP)).abs() < 0.01
        );
    }

    #[test]
    fn tab_strip_layout_sanitizes_non_finite_inputs() {
        let layout = tab_strip_layout(f32::NAN, &[f32::NAN, f32::INFINITY, -5.0], None);
        assert_eq!(layout.widths, vec![TAB_INACTIVE_MIN_WIDTH; 3]);
        assert!(layout.needs_scroll);
    }

    /// BUG-057: the minimum widths guarantee the agreed character counts even
    /// for the widest letters, and the close-button inset is only reserved
    /// where the x is shown.
    #[test]
    fn the_minimum_widths_keep_twelve_active_and_five_background_characters() {
        fn sample_width(text: &str, scale: f32) -> f32 {
            let mut harness = Harness::builder()
                .with_size(Vec2::new(400.0, 100.0))
                .with_pixels_per_point(scale)
                .build_ui_state(
                    |ui, out: &mut Option<f32>| {
                        // The viewer's own fonts, not egui's (BUG-194).
                        crate::design::apply(ui.ctx(), ThemeMode::Light);
                        *out = Some(
                            ui.painter()
                                .layout_no_wrap(text.to_owned(), tab_font(ui), egui::Color32::WHITE)
                                .size()
                                .x,
                        );
                    },
                    None,
                );
            harness.run();
            harness.state().expect("the width was measured")
        }

        for scale in [1.0, 1.25, 1.5, 2.0] {
            let twelve = sample_width("mmmmmmmmmmmm\u{2026}", scale);
            let five = sample_width("mmmmm\u{2026}", scale);
            let active_label = TAB_ACTIVE_MIN_WIDTH - TAB_LABEL_LEFT - TAB_LABEL_RIGHT;
            assert!(
                active_label >= twelve,
                "the active tab keeps twelve wide characters: {active_label} pt vs {twelve} pt"
            );
            let background_label = TAB_INACTIVE_MIN_WIDTH - TAB_LABEL_LEFT - TAB_LABEL_RIGHT_HIDDEN;
            assert!(
                background_label >= five,
                "a background tab keeps five characters: {background_label} pt vs {five} pt"
            );
            let hovered_label = TAB_INACTIVE_MIN_WIDTH - TAB_LABEL_LEFT - TAB_LABEL_RIGHT;
            assert!(
                hovered_label >= five,
                "a hovered tab still keeps five characters beside its x: {hovered_label} pt vs {five} pt"
            );
        }
    }

    /// BUG-057: the active tab has a wider floor than a background tab.
    #[test]
    fn the_active_tab_has_a_wider_minimum_than_a_background_tab() {
        let layout = tab_strip_layout(120.0, &[300.0, 300.0], Some(1));
        assert_eq!(
            layout.widths,
            vec![TAB_INACTIVE_MIN_WIDTH, TAB_ACTIVE_MIN_WIDTH]
        );
        assert!(layout.needs_scroll);
    }

    /// BUG-057: the labels actually painted in a crowded strip stay readable.
    #[test]
    fn painted_labels_stay_readable_with_twelve_and_thirty_tabs() {
        for (count, scale) in [(12_usize, 1.0), (30, 1.0), (12, 1.5), (30, 1.5)] {
            // The widest letters, so the promised count is really the least.
            let mut app = PdfxiApp::new();
            app.set_window_controls(WindowControlStyle::Windows);
            for index in 0..count {
                let letter = char::from(b'A' + u8::try_from(index).expect("few") % 26);
                app.state
                    .open_tab(format!("mmmmmmmmmmmm{letter}{index} long title.pdf"));
            }
            let mut harness = title_harness(app, WINDOW_SIZES[0]);
            harness.set_pixels_per_point(scale);
            crate::design::apply(&harness.ctx, ThemeMode::Light);
            harness.run_steps(4);
            let tabs = harness.state().tab_strip_snapshot();
            let active_title = tabs
                .iter()
                .find(|(_, _, active)| *active)
                .map(|(_, title, _)| title.clone())
                .expect("one active tab");
            let titles: Vec<String> = tabs.into_iter().map(|(_, title, _)| title).collect();
            let painted: Vec<String> = harness
                .output()
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                    _ => None,
                })
                .collect();
            let is_label = |text: &str| {
                let visible = text.trim_end_matches('\u{2026}');
                !visible.is_empty()
                    && titles.iter().any(|title| title.starts_with(visible))
                    && !text.starts_with("Close tab ")
            };
            let labels: Vec<&String> = painted.iter().filter(|text| is_label(text)).collect();
            assert!(
                !labels.is_empty(),
                "{count} tabs: the strip painted no tab labels"
            );
            let active_label = labels
                .iter()
                .filter(|text| {
                    let visible = text.trim_end_matches('\u{2026}');
                    active_title.starts_with(visible)
                })
                .max_by_key(|text| text.len())
                .expect("the active tab's painted label");
            let visible = active_label.trim_end_matches('\u{2026}');
            let characters = visible.chars().count();
            assert!(
                characters >= 12 || visible == active_title,
                "{count} tabs: the active label {active_label:?} shows {characters} characters"
            );
            let background: Vec<usize> = labels
                .iter()
                .filter(|text| !std::ptr::eq(**text, *active_label))
                .map(|text| text.trim_end_matches('\u{2026}').chars().count())
                .collect();
            assert!(
                !background.is_empty() && background.iter().all(|shown| *shown >= 5),
                "{count} tabs: a background tab shows under five characters: {labels:?}"
            );
        }
    }

    #[test]
    fn tab_offset_clamps_to_the_scroll_range() {
        assert_eq!(clamp_tab_offset(50.0, 300.0, 100.0), 50.0);
        assert_eq!(clamp_tab_offset(-10.0, 300.0, 100.0), 0.0);
        assert_eq!(clamp_tab_offset(500.0, 300.0, 100.0), 200.0);
        assert_eq!(clamp_tab_offset(f32::NAN, 300.0, 100.0), 0.0);
        assert_eq!(clamp_tab_offset(10.0, 50.0, 100.0), 0.0);
    }

    /// BUG-051 review: the close button now exists on every tab, including tabs
    /// scrolled out of the strip. The strip's clip must still reject a press at
    /// a clipped button's position, so the click cannot close a tab the user
    /// cannot see. The click may legitimately reach a control that sits behind
    /// the strip (New tab, Settings), so only the tab set is asserted.
    #[test]
    fn a_scrolled_out_tabs_close_button_cannot_be_clicked() {
        // Which tab ends beside the caption buttons depends on the tab widths,
        // so the window grows in steps until one does.
        let found = (0..14_u8).find_map(|step| {
            let size = WINDOW_SIZES[0] + Vec2::new(10.0 * f32::from(step), 0.0);
            let screen = screen_rect(size);
            let mut app = app_with_tabs(30, WindowControlStyle::Windows);
            let first = app
                .tab_strip_snapshot()
                .first()
                .map(|(id, ..)| *id)
                .expect("30 tabs");
            app.activate_tab(first);
            let mut harness = title_harness(app, size);
            harness.run();
            let strip = harness.get_by_label("Tab strip").rect();
            let caption: Vec<Rect> = ["Minimize", "Maximize", "Close"]
                .iter()
                .map(|label| harness.get_by_label(label).rect())
                .collect();
            let tabs = harness.state().tab_strip_snapshot();
            let hidden =
                tabs.iter()
                    .rev()
                    .filter(|(_, _, active)| !active)
                    .find_map(|(_, title, _)| {
                        let rect = harness.get_by_label(title).rect();
                        let close = egui::pos2(rect.right() - 13.0, rect.center().y);
                        // A tab wholly past the strip's right edge, whose would-be
                        // close button lands on screen but outside the caption
                        // buttons that would close the window.
                        (rect.left() > strip.right()
                            && screen.contains(close)
                            && !caption.iter().any(|button| button.contains(close)))
                        .then(|| (title.clone(), close))
                    });
            hidden.map(|(title, close)| (harness, title, close, tabs.len()))
        });
        let (mut harness, hidden_title, close_center, count_before) =
            found.expect("a scrolled-out tab with an on-screen close position");

        harness.event(egui::Event::PointerMoved(close_center));
        harness.run();
        harness.event(egui::Event::PointerButton {
            pos: close_center,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        harness.event(egui::Event::PointerButton {
            pos: close_center,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();

        let after = harness.state().tab_strip_snapshot();
        assert!(
            after.iter().any(|(_, title, _)| title == &hidden_title),
            "the scrolled-out tab {hidden_title:?} must still be open"
        );
        assert!(
            after.len() >= count_before,
            "a clipped close button must not remove a tab: {} -> {}",
            count_before,
            after.len()
        );
    }

    /// BUG-051 review: the close widget exists on every tab, so egui itself must
    /// reject a click whose position is outside the strip's clip. Two identical
    /// tabs are drawn: in the first row the strip clip ends before the x, in the
    /// second the x is inside it. Only the second may report a close.
    #[test]
    fn the_tab_close_button_is_clipped_to_the_strip() {
        struct ClipState {
            app: PdfxiApp,
            clipped: bool,
            visible: bool,
        }
        let clipped_id = TabId::from_u64(7);
        let visible_id = TabId::from_u64(8);
        let mut harness = Harness::builder()
            .with_size(Vec2::new(220.0, 90.0))
            .build_state(
                move |ctx, state: &mut ClipState| {
                    let palette = TitlePalette::for_mode(ThemeMode::Light);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let rows = [
                            (
                                egui::Rect::from_min_size(
                                    egui::pos2(10.0, 10.0),
                                    egui::vec2(80.0, 32.0),
                                ),
                                clipped_id,
                            ),
                            (
                                egui::Rect::from_min_size(
                                    egui::pos2(10.0, 50.0),
                                    egui::vec2(200.0, 32.0),
                                ),
                                visible_id,
                            ),
                        ];
                        for (index, (strip, id)) in rows.into_iter().enumerate() {
                            ui.scope_builder(egui::UiBuilder::new().max_rect(strip), |ui| {
                                ui.set_clip_rect(strip);
                                let rect = egui::Rect::from_min_size(
                                    strip.left_top(),
                                    egui::vec2(200.0, 32.0),
                                );
                                if matches!(
                                    state
                                        .app
                                        .title_tab(ui, palette, rect, id, "Report", false, false),
                                    TabAction::Close
                                ) {
                                    if index == 0 {
                                        state.clipped = true;
                                    } else {
                                        state.visible = true;
                                    }
                                }
                            });
                        }
                    });
                },
                ClipState {
                    app: PdfxiApp::new(),
                    clipped: false,
                    visible: false,
                },
            );
        let click = |harness: &mut Harness<'_, ClipState>, pos: egui::Pos2| {
            harness.event(egui::Event::PointerMoved(pos));
            harness.run();
            harness.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run();
            harness.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run();
        };

        click(&mut harness, egui::pos2(197.0, 26.0));
        assert!(
            !harness.state().clipped,
            "a close button outside the strip clip must not fire"
        );
        click(&mut harness, egui::pos2(197.0, 66.0));
        assert!(
            harness.state().visible,
            "the same close button inside the strip clip still fires"
        );
    }

    /// BUG-051 review: at the 72-point minimum width the close button takes the
    /// right side, and the rest of the tab must still activate it.
    #[test]
    fn a_minimum_width_tab_is_activated_by_its_remaining_area() {
        let size = WINDOW_SIZES[0];
        let mut app = app_with_tabs(30, WindowControlStyle::Windows);
        let ids: Vec<TabId> = app
            .tab_strip_snapshot()
            .into_iter()
            .map(|(id, ..)| id)
            .collect();
        let target = ids[10];
        app.activate_tab(target);
        let mut harness = title_harness(app, size);
        harness.run();
        let strip = harness.get_by_label("Tab strip").rect();
        let tabs = harness.state().tab_strip_snapshot();
        let (neighbour_id, neighbour_title) = tabs
            .iter()
            .find_map(|(id, title, active)| {
                let rect = harness.get_by_label(title).rect();
                (!active && strip.contains_rect(rect)).then(|| (*id, title.clone()))
            })
            .expect("a visible background neighbour");
        let rect = harness.get_by_label(&neighbour_title).rect();
        assert!(
            (rect.width() - TAB_INACTIVE_MIN_WIDTH).abs() < 0.5,
            "precondition: 30 tabs compress to the 72-point minimum, got {rect:?}"
        );
        let press_at = egui::pos2(rect.left() + 10.0, rect.center().y);
        harness.event(egui::Event::PointerMoved(press_at));
        harness.run();
        harness.event(egui::Event::PointerButton {
            pos: press_at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        harness.event(egui::Event::PointerButton {
            pos: press_at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        assert!(
            harness
                .state()
                .tab_strip_snapshot()
                .into_iter()
                .any(|(id, _, active)| id == neighbour_id && active),
            "the remaining area of a 72-point tab must activate it"
        );
    }
}
