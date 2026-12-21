//! Product shell design system: themes, layout math, and vector icons.
//!
//! The shell is deliberately data-driven so the look can be unit-tested: the
//! palette is a plain struct, [`shell_layout`] is pure geometry, and
//! [`contrast_ratio`] lets tests enforce readable text on every surface. No
//! widget in this module touches document state.

use egui::{Color32, Rect, Stroke, Vec2, pos2, vec2};

/// Typography: the bundled Geist/JetBrains Mono families and the DESIGN.md
/// type scale.
///
/// Every size is in egui points, so the scale follows the display scaling
/// automatically. The fonts are embedded from `assets/fonts/` through portable
/// relative `include_bytes!` paths: no installed font, absolute path or user
/// directory is involved. Both families are SIL Open Font License 1.1, with
/// their licence texts beside the fonts and in `NOTICE`.
///
/// Geist is the UI sans and JetBrains Mono is the data face. egui selects no
/// weight within a family, so each weight is its own registered family
/// (`Geist Medium`, `Geist SemiBold`, `JetBrains Mono Medium`) and the type
/// roles pick the family that carries their weight. When an embedded file is
/// missing or unreadable the families fall back to egui's default faces and
/// nothing is reported in the UI.
pub mod typography {
    use std::sync::Arc;

    use egui::{FontData, FontDefinitions, FontFamily, FontId};

    /// Embedded Geist Regular face (weight 400).
    const GEIST_REGULAR: &[u8] = include_bytes!("../assets/fonts/Geist-Regular.ttf");
    /// Embedded Geist Medium face (weight 500).
    const GEIST_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Geist-Medium.ttf");
    /// Embedded Geist SemiBold face (weight 600).
    const GEIST_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Geist-SemiBold.ttf");
    /// Embedded JetBrains Mono Regular face (weight 400).
    const JETBRAINS_MONO_REGULAR: &[u8] =
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
    /// Embedded JetBrains Mono Medium face (weight 500).
    const JETBRAINS_MONO_MEDIUM: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf");

    /// Font-data key of the Geist Regular face.
    pub const GEIST_REGULAR_FONT: &str = "Geist-Regular";
    /// Font-data key of the Geist Medium face.
    pub const GEIST_MEDIUM_FONT: &str = "Geist-Medium";
    /// Font-data key of the Geist SemiBold face.
    pub const GEIST_SEMIBOLD_FONT: &str = "Geist-SemiBold";
    /// Font-data key of the JetBrains Mono Regular face.
    pub const JETBRAINS_MONO_REGULAR_FONT: &str = "JetBrainsMono-Regular";
    /// Font-data key of the JetBrains Mono Medium face.
    pub const JETBRAINS_MONO_MEDIUM_FONT: &str = "JetBrainsMono-Medium";

    /// Named family that paints Geist Medium.
    pub const SANS_MEDIUM_FAMILY: &str = "Geist Medium";
    /// Named family that paints Geist SemiBold.
    pub const SANS_SEMIBOLD_FAMILY: &str = "Geist SemiBold";
    /// Named family that paints JetBrains Mono Medium.
    pub const MONO_MEDIUM_FAMILY: &str = "JetBrains Mono Medium";

    /// A static TrueType/OpenType face starts with one of these tags.
    ///
    /// A bundled file is always present at build time, but the runtime keeps
    /// this check so a corrupt or unreadable face degrades to the default
    /// family instead of panicking inside the font loader.
    fn looks_like_font(bytes: &[u8]) -> bool {
        bytes.len() > 12
            && matches!(
                &bytes[..4],
                b"\x00\x01\x00\x00" | b"OTTO" | b"true" | b"ttcf"
            )
    }

    /// Add one embedded face, returning whether it was valid.
    fn insert_font(definitions: &mut FontDefinitions, name: &str, bytes: &'static [u8]) -> bool {
        if !looks_like_font(bytes) {
            return false;
        }
        definitions
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        true
    }

    /// One family list: the chosen primary first, then the default fallbacks.
    fn family_list(primary: Option<&str>, fallbacks: &[String]) -> Vec<String> {
        primary
            .map(str::to_owned)
            .into_iter()
            .chain(fallbacks.iter().cloned())
            .collect()
    }

    /// The shell's font definitions: Geist for UI text, JetBrains Mono for
    /// data, default faces kept as glyph fallbacks.
    #[must_use]
    pub fn font_definitions() -> FontDefinitions {
        let mut definitions = FontDefinitions::default();
        let sans_fallback = definitions
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        let mono_fallback = definitions
            .families
            .get(&FontFamily::Monospace)
            .cloned()
            .unwrap_or_default();

        let geist = insert_font(&mut definitions, GEIST_REGULAR_FONT, GEIST_REGULAR);
        let geist_medium = insert_font(&mut definitions, GEIST_MEDIUM_FONT, GEIST_MEDIUM);
        let geist_semibold = insert_font(&mut definitions, GEIST_SEMIBOLD_FONT, GEIST_SEMIBOLD);
        let mono = insert_font(
            &mut definitions,
            JETBRAINS_MONO_REGULAR_FONT,
            JETBRAINS_MONO_REGULAR,
        );
        let mono_medium = insert_font(
            &mut definitions,
            JETBRAINS_MONO_MEDIUM_FONT,
            JETBRAINS_MONO_MEDIUM,
        );

        definitions.families.insert(
            FontFamily::Proportional,
            family_list(geist.then_some(GEIST_REGULAR_FONT), &sans_fallback),
        );
        definitions.families.insert(
            FontFamily::Monospace,
            family_list(mono.then_some(JETBRAINS_MONO_REGULAR_FONT), &mono_fallback),
        );
        // The named families always exist, even on a failed embed: a
        // `FontFamily::Name` that is missing panics when text is laid out.
        definitions.families.insert(
            FontFamily::Name(SANS_MEDIUM_FAMILY.into()),
            family_list(geist_medium.then_some(GEIST_MEDIUM_FONT), &sans_fallback),
        );
        definitions.families.insert(
            FontFamily::Name(SANS_SEMIBOLD_FAMILY.into()),
            family_list(
                geist_semibold.then_some(GEIST_SEMIBOLD_FONT),
                &sans_fallback,
            ),
        );
        definitions.families.insert(
            FontFamily::Name(MONO_MEDIUM_FAMILY.into()),
            family_list(
                mono_medium.then_some(JETBRAINS_MONO_MEDIUM_FONT),
                &mono_fallback,
            ),
        );
        definitions
    }

    /// Install the shell fonts on a context.
    ///
    /// egui activates a new font set at the start of the next pass, so a
    /// style that names the weight families during the installing pass would
    /// refer to families egui has not bound yet. The installation is
    /// remembered with the pass number from which the fonts are active, so a
    /// later call in the same session does not rebuild the font atlas.
    pub fn install_fonts(ctx: &egui::Context) {
        let installed = ctx.data(|data| {
            data.get_temp::<u64>(egui::Id::new("pdfxi.typography.activate-pass"))
                .is_some()
        });
        if installed {
            return;
        }
        ctx.set_fonts(font_definitions());
        let activate_pass = ctx.cumulative_pass_nr() + 1;
        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::new("pdfxi.typography.activate-pass"),
                activate_pass,
            );
        });
    }

    /// Whether egui has bound the installed font set for the current pass.
    pub(super) fn fonts_active(ctx: &egui::Context) -> bool {
        let activate_pass =
            ctx.data(|data| data.get_temp::<u64>(egui::Id::new("pdfxi.typography.activate-pass")));
        activate_pass.is_some_and(|pass| ctx.cumulative_pass_nr() >= pass)
    }

    /// Record whether the installed style references the weight families.
    pub(super) fn store_settled(ctx: &egui::Context, settled: bool) {
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new("pdfxi.typography.settled"), settled);
        });
    }

    /// Whether the current style references the installed weight families.
    ///
    /// False during the installing pass, because egui swaps the font set in
    /// at the start of the next pass. The shell reapplies the style once this
    /// becomes true.
    #[must_use]
    pub fn is_settled(ctx: &egui::Context) -> bool {
        ctx.data(|data| {
            data.get_temp::<bool>(egui::Id::new("pdfxi.typography.settled"))
                .unwrap_or(false)
        })
    }

    /// The weight a role paints with.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TypeWeight {
        /// 400: body, captions and data.
        Regular,
        /// 500: labels, buttons and micro text.
        Medium,
        /// 600: display, headings, titles and emphasised inline text.
        SemiBold,
    }

    impl TypeWeight {
        /// The sans family for this weight.
        #[must_use]
        pub fn family(self) -> FontFamily {
            match self {
                Self::Regular => FontFamily::Proportional,
                Self::Medium => FontFamily::Name(SANS_MEDIUM_FAMILY.into()),
                Self::SemiBold => FontFamily::Name(SANS_SEMIBOLD_FAMILY.into()),
            }
        }

        /// The mono family for this weight.
        #[must_use]
        pub fn mono_family(self) -> FontFamily {
            match self {
                Self::Regular => FontFamily::Monospace,
                Self::Medium | Self::SemiBold => FontFamily::Name(MONO_MEDIUM_FAMILY.into()),
            }
        }
    }

    /// One row of the DESIGN.md 4.2 type scale.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum TypeRole {
        /// 24/30, 600: the Home empty-state title only.
        Display,
        /// 16/22, 600: card and dialog titles, Home section titles.
        Heading,
        /// 13/18, 600: document tab label, panel header, active tool name.
        Title,
        /// 12/17, 400: panel content, descriptions, menu items, chat.
        Body,
        /// 12/17, 600: emphasised inline text, selected row label.
        BodyStrong,
        /// 11.5/16, 500: buttons, field labels, status text.
        Label,
        /// 10.5/14, 400: helper text, timestamps, secondary metadata.
        Caption,
        /// 9.5/12, 500: rail item labels and section overlines.
        Micro,
        /// 11/15, 400/500 mono: page counts, zoom, dimensions, file sizes.
        MonoData,
        /// 11/16, 400 mono: app log, paths, code excerpts.
        MonoCode,
    }

    impl TypeRole {
        /// Every role, in scale order.
        pub const ALL: [Self; 10] = [
            Self::Display,
            Self::Heading,
            Self::Title,
            Self::Body,
            Self::BodyStrong,
            Self::Label,
            Self::Caption,
            Self::Micro,
            Self::MonoData,
            Self::MonoCode,
        ];

        /// The named text style that carries this role in [`egui::Style`].
        ///
        /// `apply` fills every one of these with the role font for the
        /// current pass. Looking a role up through the style (see
        /// [`Self::font_id_in`]) means a pass whose fonts are not installed
        /// yet degrades to the default face instead of naming a missing
        /// family, which egui would panic on.
        #[must_use]
        pub fn text_style(self) -> egui::TextStyle {
            let name = match self {
                Self::Display => "pdfxi.display",
                Self::Heading => "pdfxi.heading",
                Self::Title => "pdfxi.title",
                Self::Body => "pdfxi.body",
                Self::BodyStrong => "pdfxi.body-strong",
                Self::Label => "pdfxi.label",
                Self::Caption => "pdfxi.caption",
                Self::Micro => "pdfxi.micro",
                Self::MonoData => "pdfxi.mono-data",
                Self::MonoCode => "pdfxi.mono-code",
            };
            egui::TextStyle::Name(name.into())
        }

        /// This role's size with the default fallback family.
        ///
        /// Used only while the bundled fonts are not active in the current
        /// pass; it keeps the design scale without naming a family that is not
        /// bound yet.
        #[must_use]
        pub fn fallback_font_id(self) -> FontId {
            let family = if self.is_mono() {
                FontFamily::Monospace
            } else {
                FontFamily::Proportional
            };
            FontId::new(self.size(), family)
        }

        /// Resolve this role against a style, falling back to the default
        /// family when the style carries no entry for it.
        #[must_use]
        pub fn font_in(self, style: &egui::Style) -> FontId {
            style
                .text_styles
                .get(&self.text_style())
                .cloned()
                .unwrap_or_else(|| self.fallback_font_id())
        }

        /// Resolve this role against the UI's live style.
        #[must_use]
        pub fn font_id_in(self, ui: &egui::Ui) -> FontId {
            self.font_in(ui.style())
        }

        /// This role's family at a caller-chosen size, resolved through the
        /// UI's live style.
        ///
        /// Page content (form fields, signature appearances) scales with the
        /// document zoom, so it needs a role family without the fixed scale
        /// size.
        #[must_use]
        pub fn font_id_sized_in(self, ui: &egui::Ui, size: f32) -> FontId {
            FontId::new(size, self.font_id_in(ui).family)
        }

        /// A rich-text run for this role, resolved against the UI's style.
        ///
        /// Carries the role's line height and tracking where it defines them.
        #[must_use]
        pub fn rich_in(self, ui: &egui::Ui, text: impl Into<String>) -> egui::RichText {
            egui::RichText::new(text)
                .font(self.font_id_in(ui))
                .line_height(Some(self.line_height()))
                .extra_letter_spacing(self.tracking_em() * self.size())
        }

        /// Font size in points.
        #[must_use]
        pub fn size(self) -> f32 {
            match self {
                Self::Display => 24.0,
                Self::Heading => 16.0,
                Self::Title => 13.0,
                Self::Body | Self::BodyStrong => 12.0,
                Self::Label => 11.5,
                Self::Caption => 10.5,
                Self::Micro => 9.5,
                Self::MonoData => 11.0,
                Self::MonoCode => 11.0,
            }
        }

        /// Line height in points (the second number of each DESIGN.md row).
        #[must_use]
        pub fn line_height(self) -> f32 {
            match self {
                Self::Display => 30.0,
                Self::Heading => 22.0,
                Self::Title => 18.0,
                Self::Body | Self::BodyStrong => 17.0,
                Self::Label => 16.0,
                Self::Caption => 14.0,
                Self::Micro => 12.0,
                Self::MonoData => 15.0,
                Self::MonoCode => 16.0,
            }
        }

        /// The weight this role paints with.
        #[must_use]
        pub fn weight(self) -> TypeWeight {
            match self {
                Self::Display | Self::Heading | Self::Title | Self::BodyStrong => {
                    TypeWeight::SemiBold
                }
                Self::Label | Self::Micro => TypeWeight::Medium,
                Self::Body | Self::Caption | Self::MonoData | Self::MonoCode => TypeWeight::Regular,
            }
        }

        /// Whether this role is the data face (JetBrains Mono).
        #[must_use]
        pub fn is_mono(self) -> bool {
            matches!(self, Self::MonoData | Self::MonoCode)
        }

        /// The registered family this role paints with.
        #[must_use]
        pub fn family(self) -> FontFamily {
            if self.is_mono() {
                self.weight().mono_family()
            } else {
                self.weight().family()
            }
        }

        /// Letter spacing in em. Display and headings are slightly tight;
        /// body stays neutral and only Micro overlines go positive, through
        /// [`Self::rich`]'s role tracking.
        #[must_use]
        pub fn tracking_em(self) -> f32 {
            match self {
                Self::Display | Self::Heading => -0.01,
                _ => 0.0,
            }
        }

        /// This role's fully specified font.
        #[must_use]
        pub fn font_id(self) -> FontId {
            FontId::new(self.size(), self.family())
        }

        /// This role's family at a caller-chosen size.
        ///
        /// Page content (form fields, signature appearances) scales with the
        /// document zoom, so it needs a role family without the fixed scale
        /// size.
        #[must_use]
        pub fn font_id_sized(self, size: f32) -> FontId {
            FontId::new(size, self.family())
        }
    }
}

/// Which palette the shell uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    /// Warm, paper-like surfaces with a red accent.
    #[default]
    Light,
    /// Deep charcoal surfaces with a brighter red accent.
    Dark,
}

impl ThemeMode {
    /// The opposite theme, for the title-bar toggle.
    pub fn toggled(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

/// One complete color set for the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Window background behind the panels.
    pub app_bg: Color32,
    /// Panel and card background.
    pub panel: Color32,
    /// Slightly raised surface (inputs, inactive tabs).
    pub surface: Color32,
    /// Hover/pressed surface.
    pub surface_hover: Color32,
    /// Workspace behind the document page.
    pub canvas: Color32,
    /// Hairline borders.
    pub border: Color32,
    /// Fill of text boxes and unticked checkboxes.
    pub field: Color32,
    /// Edge of text boxes, buttons and checkboxes (3:1 on panel and field).
    pub control_border: Color32,
    /// Primary text.
    pub text: Color32,
    /// Secondary text.
    pub text_muted: Color32,
    /// Accent red used for primary actions.
    pub accent: Color32,
    /// Readable danger text for destructive actions (BUG-072).
    ///
    /// This is deliberately a separate token from [`Self::accent`]: the accent
    /// is tuned for fills and rules, and in the light theme it is only 4.12:1
    /// on the soft pink hover fill. Light uses a deeper red; dark uses a
    /// lighter red with a margin over 4.5:1 on the dark hover fill.
    pub danger: Color32,
    /// Soft pink tint used for active selections and cards.
    pub accent_soft: Color32,
    /// Border for soft accent surfaces.
    pub accent_border: Color32,
    /// Page paper color (always near-white).
    pub paper: Color32,
    /// Shadow color under floating cards.
    pub shadow: Color32,
}

impl Palette {
    /// Text color that reads best on the accent fill of a main button.
    #[must_use]
    pub fn on_accent(&self) -> Color32 {
        let dark = Color32::from_rgb(0x12, 0x12, 0x12);
        if contrast_ratio(Color32::WHITE, self.accent) >= 4.5 {
            Color32::WHITE
        } else {
            dark
        }
    }

    /// Neutral, paper-like light theme.
    #[must_use]
    pub fn light() -> Self {
        Self {
            app_bg: Color32::from_rgb(0xf5, 0xf5, 0xf5),
            panel: Color32::from_rgb(0xff, 0xff, 0xff),
            surface: Color32::from_rgb(0xf2, 0xf2, 0xf2),
            surface_hover: Color32::from_rgb(0xe8, 0xe8, 0xe8),
            canvas: Color32::from_rgb(0xf0, 0xf0, 0xf0),
            border: Color32::from_rgb(0xe0, 0xe0, 0xe0),
            field: Color32::from_rgb(0xff, 0xff, 0xff),
            // 3.5:1 on the checkbox fill (0xf2), 3.9:1 on the panel: a 1 pt
            // hairline needs the extra margin to survive anti-aliasing (BUG-072).
            control_border: Color32::from_rgb(0x80, 0x80, 0x80),
            text: Color32::from_rgb(0x1a, 0x1a, 0x1a),
            // 4.69:1 on the hover surface and 4.88:1 on the selection fill in
            // the light theme; the old #6e was 4.16/4.33 there (T-0515).
            text_muted: Color32::from_rgb(0x66, 0x66, 0x66),
            accent: Color32::from_rgb(0xe4, 0x00, 0x2b),
            danger: Color32::from_rgb(0xb0, 0x00, 0x20),
            accent_soft: Color32::from_rgb(0xfc, 0xe8, 0xe8),
            accent_border: Color32::from_rgb(0xf5, 0xc2, 0xc7),
            paper: Color32::from_rgb(0xff, 0xff, 0xff),
            shadow: Color32::from_black_alpha(24),
        }
    }

    /// Neutral charcoal dark theme.
    #[must_use]
    pub fn dark() -> Self {
        Self {
            app_bg: Color32::from_rgb(0x12, 0x12, 0x12),
            panel: Color32::from_rgb(0x1e, 0x1e, 0x1e),
            surface: Color32::from_rgb(0x26, 0x26, 0x26),
            surface_hover: Color32::from_rgb(0x30, 0x30, 0x30),
            canvas: Color32::from_rgb(0x0e, 0x0e, 0x0e),
            border: Color32::from_rgb(0x33, 0x33, 0x33),
            field: Color32::from_rgb(0x12, 0x12, 0x12),
            // 3.8:1 on the checkbox fill (0x26): same 1 pt hairline margin as
            // the light theme (BUG-072).
            control_border: Color32::from_rgb(0x80, 0x80, 0x80),
            text: Color32::from_rgb(0xf5, 0xf5, 0xf5),
            text_muted: Color32::from_rgb(0xa0, 0xa0, 0xa0),
            accent: Color32::from_rgb(0xff, 0x4b, 0x4b),
            danger: Color32::from_rgb(0xff, 0x6b, 0x6b),
            accent_soft: Color32::from_rgb(0x3a, 0x1f, 0x24),
            accent_border: Color32::from_rgb(0x5c, 0x2a, 0x30),
            paper: Color32::from_rgb(0xfa, 0xfa, 0xfa),
            shadow: Color32::from_black_alpha(120),
        }
    }

    /// The palette for a mode.
    #[must_use]
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark => Self::dark(),
        }
    }

    /// The one selection treatment (BUG-076).
    ///
    /// The body palette and the title palette both return the same tokens, so
    /// the rail, thumbnails and tabs cannot drift apart again.
    #[must_use]
    pub fn selection(&self) -> SelectionStyle {
        SelectionStyle::for_mode(if self.is_dark() {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        })
    }

    /// Whether this palette is the dark theme.
    ///
    /// Derived from the canvas, which is the darkest body surface in each
    /// theme and is never a near-white paper value.
    #[must_use]
    pub fn is_dark(&self) -> bool {
        relative_luminance(self.canvas) < 0.2
    }

    /// Fill of a disabled control (BUG-103).
    ///
    /// The old disabled token reused [`Self::surface`], the same fill as an
    /// enabled Normal button, so only the label hinted that a control was
    /// inactive. This steps the surface down (lower luminance in both themes),
    /// giving a second cue before the label is read.
    #[must_use]
    pub fn disabled_fill(&self) -> Color32 {
        if self.is_dark() {
            Color32::from_rgb(0x1a, 0x1a, 0x1a)
        } else {
            Color32::from_rgb(0xe0, 0xe0, 0xe0)
        }
    }

    /// Border of a disabled control (BUG-103).
    ///
    /// It sits between [`Self::control_border`] and [`Self::disabled_fill`], so
    /// the edge stays visible but reads fainter than the 3:1 edge of an active
    /// control. Disabled controls are exempt from WCAG 1.4.11.
    #[must_use]
    pub fn disabled_border(&self) -> Color32 {
        if self.is_dark() {
            Color32::from_rgb(0x4e, 0x4e, 0x4e)
        } else {
            Color32::from_rgb(0xad, 0xad, 0xad)
        }
    }

    /// Text of a disabled control (BUG-103 review, BUG-123 bookmark font).
    ///
    /// The dimmed disabled fill needs a darker label than the enabled muted
    /// text: `#474747` on `#E0E0E0` is 7.03:1, while the old `#666666` was
    /// 4.35:1 and its painted frame measured 3.59:1. Dark keeps `#A0A0A0` on
    /// `#1A1A1A` at 6.66:1.
    ///
    /// The light token was `#4E4E4E` (6.30:1). That cleared the floor at the
    /// default button font, whose glyphs paint a near-full-coverage pixel, but
    /// the bookmark dock's 10.5 pt action font only reached `#646464` on
    /// `#E0E0E0` = 4.48:1, a hair under 4.5. The token is now dark enough that
    /// the smaller painted glyphs clear the floor too (BUG-123).
    #[must_use]
    pub fn disabled_text(&self) -> Color32 {
        if self.is_dark() {
            Color32::from_rgb(0xa0, 0xa0, 0xa0)
        } else {
            Color32::from_rgb(0x47, 0x47, 0x47)
        }
    }

    /// The colours of one button style, for every interaction state.
    #[must_use]
    pub fn button_style(&self, kind: ButtonKind) -> ButtonStyle {
        let disabled = ButtonState {
            fill: self.disabled_fill(),
            text: self.disabled_text(),
            border: self.disabled_border(),
        };
        match kind {
            ButtonKind::Main => {
                // Move the accent away from the label colour: darken it when
                // the label is white, lighten it when the label is near-black.
                // Either direction raises the contrast in hover and pressed.
                let (hover, pressed) = if self.on_accent() == Color32::WHITE {
                    (
                        scale_opaque(self.accent, 0.90),
                        scale_opaque(self.accent, 0.80),
                    )
                } else {
                    (
                        self.accent.gamma_multiply(1.10),
                        self.accent.gamma_multiply(1.20),
                    )
                };
                ButtonStyle {
                    idle: ButtonState {
                        fill: self.accent,
                        text: self.on_accent(),
                        border: self.accent,
                    },
                    hovered: ButtonState {
                        fill: hover,
                        text: self.on_accent(),
                        border: hover,
                    },
                    pressed: ButtonState {
                        fill: pressed,
                        text: self.on_accent(),
                        border: pressed,
                    },
                    disabled,
                }
            }
            ButtonKind::Normal => ButtonStyle {
                idle: ButtonState {
                    fill: self.surface,
                    text: self.text,
                    border: self.control_border,
                },
                hovered: ButtonState {
                    fill: self.surface_hover,
                    text: self.text,
                    border: self.text_muted,
                },
                pressed: ButtonState {
                    fill: self.accent_soft,
                    text: self.text,
                    border: self.accent,
                },
                disabled,
            },
            ButtonKind::Danger => ButtonStyle {
                idle: ButtonState {
                    fill: self.panel,
                    text: self.danger,
                    border: self.accent,
                },
                hovered: ButtonState {
                    fill: self.accent_soft,
                    text: self.danger,
                    border: self.accent,
                },
                pressed: ButtonState {
                    fill: self.accent,
                    text: self.on_accent(),
                    border: self.accent,
                },
                disabled,
            },
        }
    }
}

/// The three button styles the shell uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// The primary action of a card: accent fill with readable text.
    Main,
    /// An ordinary button: the neutral surface look.
    Normal,
    /// A destructive action such as Clear, Delete or Remove.
    Danger,
}

/// Colours for one visual state of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonState {
    /// Background fill.
    pub fill: Color32,
    /// Label colour.
    pub text: Color32,
    /// Outline colour.
    pub border: Color32,
}

/// Colours for every visual state of one button style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonStyle {
    /// At rest.
    pub idle: ButtonState,
    /// Pointer over the button.
    pub hovered: ButtonState,
    /// Pointer held on the button, or keyboard focus.
    pub pressed: ButtonState,
    /// Disabled button.
    pub disabled: ButtonState,
}

/// The interaction state of a button, used by the contrast tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonInteraction {
    /// At rest.
    Idle,
    /// Pointer over the button.
    Hovered,
    /// Pointer held on the button, or keyboard focus.
    Pressed,
    /// Disabled button.
    Disabled,
}

impl ButtonStyle {
    /// The colours for one interaction state.
    #[must_use]
    pub fn state(&self, state: ButtonInteraction) -> ButtonState {
        match state {
            ButtonInteraction::Idle => self.idle,
            ButtonInteraction::Hovered => self.hovered,
            ButtonInteraction::Pressed => self.pressed,
            ButtonInteraction::Disabled => self.disabled,
        }
    }
}

/// Colors for the product title bar.
///
/// The title bar follows the shell theme: light in light mode, charcoal in dark
/// mode, so its contrast is independent of the body palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitlePalette {
    /// Bar background.
    pub background: Color32,
    /// Active tab and raised control surface.
    pub surface: Color32,
    /// Hover surface.
    pub hover: Color32,
    /// Hairline borders.
    pub border: Color32,
    /// Primary title text.
    pub text: Color32,
    /// Secondary title text.
    pub text_muted: Color32,
    /// Accent for the logo, active tab and close hover.
    pub accent: Color32,
    /// Soft accent for the avatar.
    pub accent_soft: Color32,
}

impl TitlePalette {
    /// Text color that reads best on the title-bar accent fill.
    #[must_use]
    pub fn on_accent(&self) -> Color32 {
        if contrast_ratio(Color32::WHITE, self.accent) >= 4.5 {
            Color32::WHITE
        } else {
            Color32::from_rgb(0x12, 0x12, 0x12)
        }
    }

    /// The same selection treatment as the body palette (BUG-076).
    #[must_use]
    pub fn selection(&self) -> SelectionStyle {
        SelectionStyle::for_mode(if self.background.r() < 0x40 {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        })
    }

    /// Title-bar colors for a shell theme.
    #[must_use]
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                background: Color32::from_rgb(0xf5, 0xf5, 0xf5),
                surface: Color32::from_rgb(0xff, 0xff, 0xff),
                hover: Color32::from_rgb(0xe9, 0xe9, 0xe9),
                border: Color32::from_rgb(0xe0, 0xe0, 0xe0),
                text: Color32::from_rgb(0x1a, 0x1a, 0x1a),
                text_muted: Color32::from_rgb(0x66, 0x66, 0x66),
                accent: Color32::from_rgb(0xe4, 0x00, 0x2b),
                accent_soft: Color32::from_rgb(0xfc, 0xe8, 0xe8),
            },
            ThemeMode::Dark => Self {
                background: Color32::from_rgb(0x14, 0x16, 0x1a),
                surface: Color32::from_rgb(0x25, 0x29, 0x30),
                hover: Color32::from_rgb(0x30, 0x35, 0x3e),
                border: Color32::from_rgb(0x31, 0x36, 0x3f),
                text: Color32::from_rgb(0xf3, 0xf1, 0xee),
                text_muted: Color32::from_rgb(0xa3, 0x9d, 0x96),
                accent: Color32::from_rgb(0xf2, 0x55, 0x4a),
                accent_soft: Color32::from_rgb(0x3a, 0x22, 0x21),
            },
        }
    }
}

/// The one selection treatment shared by the rail, the side panel and the
/// title-bar tabs (BUG-076).
///
/// Before this token the rail used the soft accent fill, the thumbnail tile
/// used a hard-coded blue, and an active tab used the plain surface. The page
/// name beside a selected thumbnail was painted in the error red. A selected
/// row is now the soft accent fill with an accent outline and the normal body
/// text colour; red stays an accent, not an error signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionStyle {
    /// Selected row or tile fill.
    pub fill: Color32,
    /// Selected row or tile outline.
    pub border: Color32,
    /// Selected row or tile label.
    pub text: Color32,
}

impl SelectionStyle {
    /// The selection tokens for a shell theme.
    #[must_use]
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                fill: Color32::from_rgb(0xfc, 0xe8, 0xe8),
                border: Color32::from_rgb(0xe4, 0x00, 0x2b),
                text: Color32::from_rgb(0x1a, 0x1a, 0x1a),
            },
            ThemeMode::Dark => Self {
                fill: Color32::from_rgb(0x3a, 0x1f, 0x24),
                border: Color32::from_rgb(0xff, 0x4b, 0x4b),
                text: Color32::from_rgb(0xf5, 0xf5, 0xf5),
            },
        }
    }
}

/// Colors used inside the document page.
///
/// A page is paper, not chrome: its ink and highlights must stay readable in
/// both shell themes, so these values are deliberately independent of
/// [`Palette`]. The dark theme only softens the paper white.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaperPalette {
    /// Paper background.
    pub paper: Color32,
    /// Primary document ink.
    pub ink: Color32,
    /// Secondary document text.
    pub muted: Color32,
    /// Hairline rules inside the page.
    pub rule: Color32,
    /// Highlight behind a marked phrase.
    pub highlight: Color32,
    /// Accent red on paper.
    pub accent: Color32,
    /// Top of the cover gradient.
    pub cover_top: Color32,
    /// Bottom of the cover gradient.
    pub cover_bottom: Color32,
    /// Raised card printed on the page.
    pub card: Color32,
    /// Border around cards printed on the page.
    pub card_border: Color32,
    /// Shadow under cards printed on the page.
    pub shadow: Color32,
}

impl PaperPalette {
    /// Paper colors for a shell theme.
    #[must_use]
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                paper: Color32::from_rgb(0xff, 0xff, 0xff),
                ink: Color32::from_rgb(0x24, 0x1f, 0x1c),
                muted: Color32::from_rgb(0x6f, 0x68, 0x62),
                rule: Color32::from_rgb(0xe4, 0xdd, 0xd6),
                highlight: Color32::from_rgb(0xfb, 0xe3, 0xdf),
                accent: Color32::from_rgb(0xc8, 0x34, 0x2b),
                cover_top: Color32::from_rgb(0xc9, 0x2f, 0x27),
                cover_bottom: Color32::from_rgb(0xf0, 0x8a, 0x7c),
                card: Color32::from_rgb(0xff, 0xff, 0xff),
                card_border: Color32::from_rgb(0xea, 0xdf, 0xd7),
                shadow: Color32::from_black_alpha(20),
            },
            ThemeMode::Dark => Self {
                paper: Color32::from_rgb(0x1c, 0x1c, 0x1c),
                ink: Color32::from_rgb(0xf5, 0xf5, 0xf5),
                muted: Color32::from_rgb(0xa8, 0xa8, 0xa8),
                rule: Color32::from_rgb(0x33, 0x33, 0x33),
                highlight: Color32::from_rgb(0x4a, 0x20, 0x24),
                accent: Color32::from_rgb(0xff, 0x5c, 0x5c),
                cover_top: Color32::from_rgb(0xb8, 0x24, 0x2a),
                cover_bottom: Color32::from_rgb(0x5e, 0x12, 0x18),
                card: Color32::from_rgb(0x26, 0x26, 0x26),
                card_border: Color32::from_rgb(0x36, 0x36, 0x36),
                shadow: Color32::from_black_alpha(90),
            },
        }
    }
}

/// Relative luminance of an sRGB color, per WCAG 2.1.
#[must_use]
pub fn relative_luminance(color: Color32) -> f64 {
    let channel = |value: u8| {
        let c = f64::from(value) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

/// WCAG contrast ratio between two opaque colors.
#[must_use]
pub fn contrast_ratio(first: Color32, second: Color32) -> f64 {
    let a = relative_luminance(first);
    let b = relative_luminance(second);
    let (lighter, darker) = if a >= b { (a, b) } else { (b, a) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Multiply a colour's channels in gamma space and keep it opaque.
///
/// [`Color32::gamma_multiply`] scales alpha too, and `Color32` is
/// premultiplied: a pressed accent at 0.8 painted as a translucent red over
/// the panel, so the white label fell to 4.14:1 on the light frame while the
/// premultiplied token read 7.08:1 (BUG-123 review). Scaling the channels only
/// keeps the painted fill solid and the label's token contrast.
fn scale_opaque(color: Color32, factor: f32) -> Color32 {
    let scale = |channel: u8| (f32::from(channel) * factor + 0.5) as u8;
    Color32::from_rgb(scale(color.r()), scale(color.g()), scale(color.b()))
}

/// Install the shell's fonts, spacing, rounding and visuals on the context.
pub fn apply(ctx: &egui::Context, mode: ThemeMode) {
    // egui binds a new font set at the start of the next pass, so the
    // installing pass must keep referencing the default families. From the
    // pass the fonts are active on, the role families are bound and the style
    // can name them; `is_settled` tells the shell to reapply once that is true.
    typography::install_fonts(ctx);
    let settled = typography::fonts_active(ctx);
    let palette = Palette::for_mode(mode);
    let mut style = (*ctx.style()).clone();

    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 6.0);
    style.spacing.interact_size = vec2(40.0, metrics::CONTROL);
    style.spacing.icon_width = 18.0;
    style.spacing.menu_margin = egui::Margin::same(8);
    // 8-point card margin: enough to keep text and controls off the frame at
    // 800x400, small enough that a card's frame still fits inside the page.
    style.spacing.window_margin = egui::Margin::same(8);
    style.spacing.indent = 16.0;
    // A visible scroll bar that does not claim content width. The default
    // floating bar is transparent at rest, so a card whose body is cut off at
    // 800x400 looked like it had no way to scroll (BUG-071 review). It stays
    // floating (zero allocated width) so rows keep their measured edges.
    let mut scroll = egui::style::ScrollStyle::floating();
    scroll.bar_width = 8.0;
    scroll.floating_width = 6.0;
    scroll.dormant_handle_opacity = 0.45;
    scroll.active_handle_opacity = 0.75;
    scroll.interact_handle_opacity = 1.0;
    scroll.dormant_background_opacity = 0.12;
    scroll.active_background_opacity = 0.28;
    scroll.interact_background_opacity = 0.45;
    style.spacing.scroll = scroll;

    style.visuals = match mode {
        ThemeMode::Light => egui::Visuals::light(),
        ThemeMode::Dark => egui::Visuals::dark(),
    };
    style.visuals.panel_fill = palette.panel;
    style.visuals.window_fill = palette.panel;
    style.visuals.extreme_bg_color = palette.surface;
    style.visuals.text_edit_bg_color = Some(palette.field);
    // Hints must not inherit the text color: a hint that looks like typed text
    // makes an empty box look filled in (BUG-064).
    style.visuals.weak_text_color = Some(palette.text_muted);
    style.visuals.faint_bg_color = palette.surface;
    style.visuals.override_text_color = None;
    style.visuals.window_stroke = Stroke::new(1.0_f32, palette.border);
    style.visuals.selection.bg_fill = palette.accent_soft;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, palette.accent);
    style.visuals.hyperlink_color = palette.accent;
    style.visuals.widgets.noninteractive.bg_fill = palette.panel;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette.text);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, palette.border);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, palette.control_border);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, palette.text_muted);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    style.visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    style.visuals.widgets.open.bg_fill = palette.surface_hover;
    style.visuals.widgets.open.weak_bg_fill = palette.surface_hover;
    style.visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, palette.text);
    style.visuals.widgets.inactive.bg_fill = palette.surface;
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette.text);
    style.visuals.widgets.inactive.weak_bg_fill = palette.surface;
    style.visuals.widgets.hovered.bg_fill = palette.surface_hover;
    style.visuals.widgets.hovered.weak_bg_fill = palette.surface_hover;
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.text);
    style.visuals.widgets.active.bg_fill = palette.accent_soft;
    style.visuals.widgets.active.weak_bg_fill = palette.accent_soft;
    // BUG-072: a pressed button used to paint its label in the accent red,
    // which is hard to read on the soft fill. Keep the normal body colour.
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, palette.text);

    for (corner, radius) in [
        (&mut style.visuals.widgets.inactive.corner_radius, 6u8),
        (&mut style.visuals.widgets.hovered.corner_radius, 6),
        (&mut style.visuals.widgets.active.corner_radius, 6),
        (&mut style.visuals.widgets.noninteractive.corner_radius, 6),
    ] {
        *corner = egui::CornerRadius::same(radius);
    }
    style.visuals.widgets.open.corner_radius = egui::CornerRadius::same(6);
    style.visuals.error_fg_color = palette.accent;
    // The built-in styles carry the type roles, so ordinary widgets inherit
    // Geist at the DESIGN.md scale instead of the generic egui face. Each role
    // also has its own named entry: shell code resolves a role through the
    // style, so a pass whose fonts are not bound yet falls back cleanly.
    for role in typography::TypeRole::ALL {
        let font = if settled {
            role.font_id()
        } else {
            role.fallback_font_id()
        };
        style.text_styles.insert(role.text_style(), font);
    }
    for (text_style, role) in [
        (egui::TextStyle::Small, typography::TypeRole::Caption),
        (egui::TextStyle::Body, typography::TypeRole::Body),
        (egui::TextStyle::Monospace, typography::TypeRole::MonoData),
        (egui::TextStyle::Button, typography::TypeRole::Label),
        (egui::TextStyle::Heading, typography::TypeRole::Heading),
    ] {
        let font = style
            .text_styles
            .get(&role.text_style())
            .cloned()
            .unwrap_or_else(|| role.fallback_font_id());
        style.text_styles.insert(text_style, font);
    }
    typography::store_settled(ctx, settled);

    ctx.set_style(style);
}

/// Icon glyphs drawn with the painter (no icon font dependency).
///
/// Every chrome action has its own glyph (BUG-074). The set is `Hash` so the
/// command-bar tests can prove no two commands share an icon id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    /// House outline.
    Home,
    /// Document outline.
    File,
    /// Folder outline (the library, distinct from Open's document).
    Folder,
    /// Slider rows (document properties, distinct from the settings gear).
    Properties,
    /// Clock outline.
    Recent,
    /// Reload: a circular arrow with a gap and an arrowhead.
    Refresh,
    /// Star outline.
    Star,
    /// Two-person outline.
    Shared,
    /// Grid of pages.
    Pages,
    /// Speech bubble.
    Comment,
    /// Four-point sparkle.
    Sparkle,
    /// Pen nib.
    Edit,
    /// Highlighter marker.
    Highlight,
    /// Signature swoosh.
    Sign,
    /// Stacked squares (organize).
    Organize,
    /// Upload arrow out of a tray (export).
    Export,
    /// Convert arrows.
    Convert,
    /// Two overlapping documents.
    Combine,
    /// Shield.
    Protect,
    /// Magnifier.
    Search,
    /// Bell.
    Bell,
    /// Question mark in a circle.
    Help,
    /// Sun.
    Sun,
    /// Moon.
    Moon,
    /// Chevron pointing left.
    ChevronLeft,
    /// Chevron pointing right.
    ChevronRight,
    /// Chevron pointing down.
    ChevronDown,
    /// Plus.
    Plus,
    /// Minus.
    Minus,
    /// Grid layout toggle.
    Grid,
    /// List layout toggle.
    List,
    /// Zoom in.
    ZoomIn,
    /// Zoom out.
    ZoomOut,
    /// Fit page.
    FitPage,
    /// Full screen corners.
    Fullscreen,
    /// Actual size: the literal `1:1` scale.
    ActualSize,
    /// Presentation play triangle on a screen.
    Present,
    /// Check mark.
    Check,
    /// Arrow left (back).
    ArrowLeft,
    /// Arrow right (forward).
    ArrowRight,
    /// Curved undo arrow.
    Undo,
    /// Curved redo arrow.
    Redo,
    /// Circular arrow counter-clockwise.
    RotateLeft,
    /// Circular arrow clockwise.
    RotateRight,
    /// Toolbox (the tools-panel toggle, distinct from Organize).
    Tools,
    /// Form with a check mark (Fill & Sign).
    Form,
    /// Document with a blacked-out bar (redaction).
    Redact,
    /// Close cross.
    Close,
    /// Minimize dash.
    Minimize,
    /// Maximize square.
    Maximize,
    /// Restore: two overlapping squares.
    Restore,
    /// Settings gear.
    Gear,
    /// Send arrow.
    Send,
    /// Share nodes.
    Share,
    /// Three-dot overflow.
    More,
    /// Padlock.
    Lock,
    /// Chevron pointing up.
    ChevronUp,
    /// Printer.
    Print,
}

/// Draw an [`Icon`] centered in `rect` with a 1.7 pt stroke.
pub fn icon(painter: &egui::Painter, rect: Rect, glyph: Icon, color: Color32) {
    let stroke = Stroke::new(1.7_f32, color);
    let thin = Stroke::new(1.4_f32, color);
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let half = s * 0.5;
    let p = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    match glyph {
        Icon::Home => {
            painter.add(egui::Shape::line(
                vec![p(-0.36, -0.02), p(0.0, -0.34), p(0.36, -0.02)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![
                    p(-0.28, -0.04),
                    p(-0.28, 0.32),
                    p(0.28, 0.32),
                    p(0.28, -0.04),
                ],
                stroke,
            ));
        }
        Icon::File => {
            let r = Rect::from_center_size(c, Vec2::splat(half * 1.25));
            painter.rect_stroke(r, 3.0, stroke, egui::StrokeKind::Inside);
            painter.add(egui::Shape::line(vec![p(-0.16, 0.02), p(0.16, 0.02)], thin));
            painter.add(egui::Shape::line(vec![p(-0.16, 0.14), p(0.10, 0.14)], thin));
        }
        Icon::Folder => {
            painter.add(egui::Shape::closed_line(
                vec![
                    p(-0.36, -0.22),
                    p(-0.12, -0.22),
                    p(-0.02, -0.10),
                    p(0.34, -0.10),
                    p(0.34, 0.28),
                    p(-0.36, 0.28),
                ],
                stroke,
            ));
        }
        Icon::Properties => {
            for (index, (y, start, end)) in [
                (-0.20, -0.30, 0.14),
                (0.0, -0.08, 0.30),
                (0.20, -0.24, 0.08),
            ]
            .into_iter()
            .enumerate()
            {
                painter.add(egui::Shape::line(vec![p(start, y), p(end, y)], thin));
                let knob = if index == 1 { start } else { end };
                painter.circle_filled(p(knob, y), half * 0.10, color);
            }
        }
        Icon::Recent => {
            painter.circle_stroke(c, half * 0.62, stroke);
            painter.add(egui::Shape::line(vec![c, p(0.0, -0.28)], thin));
            painter.add(egui::Shape::line(vec![c, p(0.20, 0.10)], thin));
        }
        Icon::Refresh => {
            // BUG-074 review: the Files panel used the Recent clock for
            // Refresh, so two different commands shared one glyph. A reload
            // arc with a clear gap and arrowhead is distinct from the clock
            // and from the two rotate arrows.
            let radius = half * 0.62;
            let start = 0.22_f32;
            let sweep = 1.55 * std::f32::consts::PI;
            let point = |r: f32, angle: f32| pos2(c.x + angle.cos() * r, c.y + angle.sin() * r);
            let mut points = Vec::with_capacity(23);
            for step in 0..=22 {
                let angle = start + sweep * step as f32 / 22.0;
                points.push(point(radius, angle));
            }
            painter.add(egui::Shape::line(points, stroke));
            let tip_angle = start + sweep;
            let tip = point(radius * 1.28, tip_angle);
            let back = point(radius * 0.62, tip_angle);
            let tangent = (-tip_angle.sin(), tip_angle.cos());
            let wing = 0.26 * half;
            painter.add(egui::Shape::line(
                vec![
                    pos2(back.x + tangent.0 * wing, back.y + tangent.1 * wing),
                    tip,
                    pos2(back.x - tangent.0 * wing, back.y - tangent.1 * wing),
                ],
                stroke,
            ));
        }
        Icon::Star => {
            let mut points = Vec::with_capacity(10);
            for index in 0..10 {
                let angle =
                    -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * 2.0 * index as f32 / 10.0;
                let radius = if index % 2 == 0 { 0.38 } else { 0.16 };
                points.push(pos2(
                    c.x + angle.cos() * radius * s,
                    c.y + angle.sin() * radius * s,
                ));
            }
            painter.add(egui::Shape::closed_line(points, stroke));
        }
        Icon::Shared => {
            painter.circle_stroke(p(-0.16, -0.16), half * 0.22, stroke);
            painter.circle_stroke(p(0.18, -0.16), half * 0.22, stroke);
            painter.add(egui::Shape::line(
                vec![p(-0.34, 0.28), p(-0.16, 0.04), p(0.02, 0.24)],
                thin,
            ));
            painter.add(egui::Shape::line(
                vec![p(0.04, 0.24), p(0.18, 0.04), p(0.36, 0.28)],
                thin,
            ));
        }
        Icon::Pages => {
            for dx in [-0.22, 0.0, 0.22] {
                for dy in [-0.22, 0.22] {
                    let r = Rect::from_center_size(p(dx, dy), Vec2::splat(half * 0.5));
                    painter.rect_filled(r, 1.5, color);
                }
            }
        }
        Icon::Comment => {
            let r = Rect::from_center_size(p(0.0, -0.04), Vec2::new(half * 1.6, half * 1.15));
            painter.rect_stroke(r, 6.0, stroke, egui::StrokeKind::Inside);
            painter.add(egui::Shape::line(
                vec![p(-0.20, 0.46), p(-0.02, 0.24)],
                thin,
            ));
        }
        Icon::Sparkle => {
            let mut points = Vec::with_capacity(8);
            for index in 0..8 {
                let angle = std::f32::consts::PI * 2.0 * index as f32 / 8.0;
                // BUG-074: 0.38 matches the star's outer radius, so the AI
                // Assistant tile no longer looks larger than the rest.
                let radius = if index % 2 == 0 { 0.38 } else { 0.12 };
                points.push(pos2(
                    c.x + angle.cos() * radius * s,
                    c.y + angle.sin() * radius * s,
                ));
            }
            painter.add(egui::Shape::closed_line(points, stroke));
        }
        Icon::Edit => {
            painter.add(egui::Shape::line(
                vec![p(-0.30, 0.30), p(0.20, -0.24)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(0.10, -0.34), p(0.32, -0.12)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(-0.34, 0.34), p(-0.12, 0.30)],
                thin,
            ));
        }
        Icon::Highlight => {
            painter.add(egui::Shape::line(
                vec![p(-0.30, 0.12), p(0.06, -0.26)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(-0.10, 0.30), p(0.26, -0.08)],
                stroke,
            ));
            painter.add(egui::Shape::line(vec![p(-0.34, 0.34), p(0.30, 0.34)], thin));
        }
        Icon::Sign => {
            let mut points = Vec::new();
            for step in 0..=24 {
                let t = step as f32 / 24.0;
                let x = -0.36 + t * 0.72;
                let y = -0.10 + (t * 6.0).sin() * 0.10 + t * 0.18;
                points.push(p(x, y));
            }
            painter.add(egui::Shape::line(points, stroke));
        }
        Icon::Organize => {
            let back = Rect::from_center_size(p(-0.10, -0.10), Vec2::splat(half * 1.2));
            let front = Rect::from_center_size(p(0.10, 0.10), Vec2::splat(half * 1.2));
            painter.rect_stroke(back, 2.0, thin, egui::StrokeKind::Inside);
            painter.rect_stroke(front, 2.0, stroke, egui::StrokeKind::Inside);
        }
        Icon::Export => {
            painter.add(egui::Shape::line(vec![p(0.0, -0.36), p(0.0, 0.10)], stroke));
            painter.add(egui::Shape::line(
                vec![p(-0.20, -0.12), p(0.0, 0.12), p(0.20, -0.12)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(-0.30, 0.20), p(-0.30, 0.34), p(0.30, 0.34), p(0.30, 0.20)],
                thin,
            ));
        }
        Icon::Convert => {
            painter.add(egui::Shape::line(
                vec![p(-0.30, -0.14), p(0.22, -0.14)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(0.06, -0.30), p(0.24, -0.14), p(0.06, 0.02)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(0.30, 0.16), p(-0.22, 0.16)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(-0.06, 0.02), p(-0.24, 0.16), p(-0.06, 0.30)],
                stroke,
            ));
        }
        Icon::Combine => {
            let left = Rect::from_center_size(p(-0.12, 0.0), Vec2::splat(half * 1.1));
            let right = Rect::from_center_size(p(0.12, 0.0), Vec2::splat(half * 1.1));
            painter.rect_filled(left, 2.0, Color32::TRANSPARENT);
            painter.rect_stroke(left, 2.0, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(right, 2.0, thin, egui::StrokeKind::Inside);
        }
        Icon::Protect => {
            painter.add(egui::Shape::closed_line(
                vec![
                    p(0.0, -0.36),
                    p(0.30, -0.22),
                    p(0.30, 0.06),
                    p(0.0, 0.36),
                    p(-0.30, 0.06),
                    p(-0.30, -0.22),
                ],
                stroke,
            ));
        }
        Icon::Search => {
            painter.circle_stroke(p(-0.08, -0.08), half * 0.36, stroke);
            painter.add(egui::Shape::line(
                vec![p(0.14, 0.14), p(0.34, 0.34)],
                stroke,
            ));
        }
        Icon::Bell => {
            painter.add(egui::Shape::line(
                vec![
                    p(-0.28, 0.16),
                    p(-0.20, 0.02),
                    p(-0.20, -0.16),
                    p(0.0, -0.30),
                    p(0.20, -0.16),
                    p(0.20, 0.02),
                    p(0.28, 0.16),
                    p(-0.28, 0.16),
                ],
                stroke,
            ));
            painter.add(egui::Shape::line(vec![p(-0.06, 0.26), p(0.06, 0.26)], thin));
        }
        Icon::Help => {
            painter.circle_stroke(c, half * 0.66, stroke);
            let mut points = Vec::new();
            for step in 0..=12 {
                let angle = -2.2 + step as f32 / 12.0 * 2.4;
                points.push(pos2(
                    c.x + angle.cos() * half * 0.20,
                    c.y - half * 0.10 + angle.sin() * half * 0.20,
                ));
            }
            painter.add(egui::Shape::line(points, thin));
            painter.circle_filled(p(0.0, 0.20), 1.3, color);
        }
        Icon::Sun => {
            painter.circle_stroke(c, half * 0.30, stroke);
            for index in 0..8 {
                let angle = std::f32::consts::PI * 2.0 * index as f32 / 8.0;
                let inner = 0.44;
                let outer = 0.60;
                painter.add(egui::Shape::line(
                    vec![
                        pos2(c.x + angle.cos() * inner * s, c.y + angle.sin() * inner * s),
                        pos2(c.x + angle.cos() * outer * s, c.y + angle.sin() * outer * s),
                    ],
                    thin,
                ));
            }
        }
        Icon::Moon => {
            // A solid crescent: a tapered band between the outer rim and an
            // inner arc opening to the right. Each slice is a convex quad, so
            // the shape fills cleanly at title-bar sizes. (The previous
            // two-arc outline crossed itself and rendered as a scribble.)
            let radius = 0.40_f32;
            let thickness = 0.24_f32;
            let start = 55.0_f32.to_radians();
            let sweep = 250.0_f32.to_radians();
            const SLICES: usize = 20;
            for index in 0..SLICES {
                let a0 = start + sweep * index as f32 / SLICES as f32;
                let a1 = start + sweep * (index + 1) as f32 / SLICES as f32;
                let u0 = index as f32 / SLICES as f32;
                let u1 = (index + 1) as f32 / SLICES as f32;
                let inner0 = radius - thickness * (std::f32::consts::PI * u0).sin();
                let inner1 = radius - thickness * (std::f32::consts::PI * u1).sin();
                let point =
                    |r: f32, angle: f32| pos2(c.x + angle.cos() * r * s, c.y + angle.sin() * r * s);
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        point(radius, a0),
                        point(radius, a1),
                        point(inner1, a1),
                        point(inner0, a0),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        Icon::ChevronLeft => {
            painter.add(egui::Shape::line(
                vec![p(0.12, -0.24), p(-0.12, 0.0), p(0.12, 0.24)],
                stroke,
            ));
        }
        Icon::ChevronRight => {
            painter.add(egui::Shape::line(
                vec![p(-0.12, -0.24), p(0.12, 0.0), p(-0.12, 0.24)],
                stroke,
            ));
        }
        Icon::ChevronDown => {
            painter.add(egui::Shape::line(
                vec![p(-0.24, -0.10), p(0.0, 0.14), p(0.24, -0.10)],
                stroke,
            ));
        }
        Icon::Plus => {
            painter.add(egui::Shape::line(vec![p(0.0, -0.26), p(0.0, 0.26)], stroke));
            painter.add(egui::Shape::line(vec![p(-0.26, 0.0), p(0.26, 0.0)], stroke));
        }
        Icon::Minus => {
            painter.add(egui::Shape::line(vec![p(-0.26, 0.0), p(0.26, 0.0)], stroke));
        }
        Icon::Grid => {
            for dx in [-0.22, 0.22] {
                for dy in [-0.22, 0.22] {
                    painter.rect_stroke(
                        Rect::from_center_size(p(dx, dy), Vec2::splat(half * 0.62)),
                        1.5,
                        thin,
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        Icon::List => {
            for dy in [-0.22, 0.0, 0.22] {
                painter.add(egui::Shape::line(vec![p(-0.28, dy), p(0.28, dy)], thin));
            }
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            painter.circle_stroke(p(-0.06, -0.06), half * 0.34, stroke);
            painter.add(egui::Shape::line(
                vec![p(0.14, 0.14), p(0.34, 0.34)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(-0.20, -0.06), p(0.08, -0.06)],
                thin,
            ));
            if glyph == Icon::ZoomIn {
                painter.add(egui::Shape::line(
                    vec![p(-0.06, -0.20), p(-0.06, 0.08)],
                    thin,
                ));
            }
        }
        Icon::FitPage => {
            let r = Rect::from_center_size(c, Vec2::splat(half * 1.30));
            painter.rect_stroke(r, 3.0, thin, egui::StrokeKind::Inside);
            for (x, y, sx, sy) in [
                (-0.25, -0.25, -1.0, -1.0),
                (0.25, -0.25, 1.0, -1.0),
                (-0.25, 0.25, -1.0, 1.0),
                (0.25, 0.25, 1.0, 1.0),
            ] {
                painter.add(egui::Shape::line(
                    vec![p(x, y), p(x + sx * 0.10, y), p(x, y + sy * 0.10)],
                    thin,
                ));
            }
        }
        Icon::Fullscreen => {
            for (x, y, sx, sy) in [
                (-0.32, -0.32, 1.0, 1.0),
                (0.32, -0.32, -1.0, 1.0),
                (-0.32, 0.32, 1.0, -1.0),
                (0.32, 0.32, -1.0, -1.0),
            ] {
                painter.add(egui::Shape::line(
                    vec![p(x, y), p(x + sx * 0.16, y), p(x, y + sy * 0.16)],
                    stroke,
                ));
            }
        }
        Icon::ActualSize => {
            // BUG-074 review: Actual size used the Fullscreen corners, so it
            // read as a fullscreen control beside the real one in the bottom
            // bar. The literal ratio is unambiguous and unique.
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "1:1",
                egui::FontId::proportional(s * 0.58),
                color,
            );
        }
        Icon::Present => {
            let r = Rect::from_center_size(c, Vec2::splat(half * 1.40));
            painter.rect_stroke(r, 2.0, thin, egui::StrokeKind::Inside);
            painter.add(egui::Shape::line(
                vec![
                    p(-0.10, -0.18),
                    p(0.16, 0.0),
                    p(-0.10, 0.18),
                    p(-0.10, -0.18),
                ],
                stroke,
            ));
        }
        Icon::Check => {
            painter.add(egui::Shape::line(
                vec![p(-0.26, 0.02), p(-0.06, 0.22), p(0.28, -0.20)],
                Stroke::new(2.2_f32, color),
            ));
        }
        Icon::ArrowLeft => {
            painter.add(egui::Shape::line(
                vec![p(0.18, -0.28), p(-0.18, 0.0), p(0.18, 0.28)],
                stroke,
            ));
            painter.add(egui::Shape::line(vec![p(-0.18, 0.0), p(0.34, 0.0)], thin));
        }
        Icon::ArrowRight => {
            painter.add(egui::Shape::line(
                vec![p(-0.18, -0.28), p(0.18, 0.0), p(-0.18, 0.28)],
                stroke,
            ));
            painter.add(egui::Shape::line(vec![p(-0.34, 0.0), p(0.18, 0.0)], thin));
        }
        Icon::Undo => {
            painter.add(egui::Shape::line(
                vec![
                    p(0.30, -0.24),
                    p(0.02, -0.24),
                    p(-0.22, -0.08),
                    p(-0.10, 0.20),
                    p(0.20, 0.30),
                ],
                thin,
            ));
            painter.add(egui::Shape::line(
                vec![p(-0.06, -0.38), p(-0.30, -0.24), p(-0.06, -0.10)],
                stroke,
            ));
        }
        Icon::Redo => {
            painter.add(egui::Shape::line(
                vec![
                    p(-0.30, -0.24),
                    p(-0.02, -0.24),
                    p(0.22, -0.08),
                    p(0.10, 0.20),
                    p(-0.20, 0.30),
                ],
                thin,
            ));
            painter.add(egui::Shape::line(
                vec![p(0.06, -0.38), p(0.30, -0.24), p(0.06, -0.10)],
                stroke,
            ));
        }
        Icon::RotateLeft | Icon::RotateRight => {
            // BUG-074 review: the old 0.60 radius and tiny two-point head read
            // as a squiggle. A nearly full 0.72-radius arc and a wide V-head
            // are legible at 16 points.
            let direction = if glyph == Icon::RotateLeft { 1.0 } else { -1.0 };
            let start = 0.40_f32;
            let sweep = 1.72 * std::f32::consts::PI;
            let radius = half * 0.72;
            let point = |r: f32, angle: f32| pos2(c.x + angle.cos() * r, c.y + angle.sin() * r);
            let mut points = Vec::with_capacity(25);
            for step in 0..=24 {
                let angle = start + direction * sweep * step as f32 / 24.0;
                points.push(point(radius, angle));
            }
            painter.add(egui::Shape::line(points, stroke));
            let tip_angle = start + direction * sweep;
            let tip = point(radius * 1.18, tip_angle);
            let back = point(radius * 0.66, tip_angle);
            let tangent = (-tip_angle.sin() * direction, tip_angle.cos() * direction);
            let wing = 0.30 * half;
            painter.add(egui::Shape::line(
                vec![
                    pos2(back.x + tangent.0 * wing, back.y + tangent.1 * wing),
                    tip,
                    pos2(back.x - tangent.0 * wing, back.y - tangent.1 * wing),
                ],
                stroke,
            ));
        }
        Icon::Tools => {
            painter.rect_stroke(
                Rect::from_center_size(p(0.0, 0.04), Vec2::new(half * 1.16, half * 0.66)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.add(egui::Shape::line(
                vec![
                    p(-0.18, -0.24),
                    p(-0.18, -0.36),
                    p(0.18, -0.36),
                    p(0.18, -0.24),
                ],
                thin,
            ));
            painter.add(egui::Shape::line(
                vec![p(-0.02, -0.12), p(-0.02, 0.22)],
                thin,
            ));
        }
        Icon::Form => {
            painter.rect_stroke(
                Rect::from_center_size(p(0.0, 0.0), Vec2::new(half * 1.18, half * 1.30)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.add(egui::Shape::line(
                vec![p(-0.22, -0.18), p(0.20, -0.18)],
                thin,
            ));
            painter.add(egui::Shape::line(
                vec![p(-0.22, -0.02), p(0.08, -0.02)],
                thin,
            ));
            painter.add(egui::Shape::line(
                vec![p(0.02, 0.20), p(0.12, 0.30), p(0.30, 0.10)],
                Stroke::new(2.0_f32, color),
            ));
        }
        Icon::Redact => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(half * 1.24)),
                2.0,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.add(egui::Shape::line(
                vec![p(-0.18, -0.16), p(0.16, -0.16)],
                thin,
            ));
            painter.rect_filled(
                Rect::from_min_max(p(-0.24, 0.02), p(0.18, 0.18)),
                0.0,
                color,
            );
            painter.add(egui::Shape::line(vec![p(-0.18, 0.28), p(0.12, 0.28)], thin));
        }
        Icon::Close => {
            painter.add(egui::Shape::line(
                vec![p(-0.22, -0.22), p(0.22, 0.22)],
                thin,
            ));
            painter.add(egui::Shape::line(
                vec![p(0.22, -0.22), p(-0.22, 0.22)],
                thin,
            ));
        }
        Icon::Minimize => {
            painter.add(egui::Shape::line(vec![p(-0.24, 0.0), p(0.24, 0.0)], thin));
        }
        Icon::Maximize => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(half * 1.1)),
                1.0,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Restore => {
            // Back window: top and right edges only, so the front square
            // reads as overlapping it rather than as a second closed box.
            painter.add(egui::Shape::line(
                vec![
                    p(-0.04, -0.32),
                    p(0.32, -0.32),
                    p(0.32, 0.04),
                    p(0.08, 0.04),
                ],
                thin,
            ));
            painter.rect_stroke(
                Rect::from_min_max(p(-0.32, -0.06), p(0.06, 0.32)),
                0.5,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Gear => {
            // Simple outline cog: ring, six separated teeth, and a wide centre
            // hole, all at the same hairline weight as the Find magnifier.
            let ring = half * 0.56;
            painter.circle_stroke(c, ring, thin);
            painter.circle_stroke(c, half * 0.28, thin);
            for index in 0..6 {
                let angle = std::f32::consts::TAU * index as f32 / 6.0;
                painter.add(egui::Shape::line(
                    vec![
                        pos2(c.x + angle.cos() * ring, c.y + angle.sin() * ring),
                        pos2(
                            c.x + angle.cos() * half * 0.80,
                            c.y + angle.sin() * half * 0.80,
                        ),
                    ],
                    thin,
                ));
            }
        }
        Icon::Send => {
            painter.add(egui::Shape::closed_line(
                vec![p(-0.30, -0.28), p(0.34, 0.0), p(-0.30, 0.28), p(-0.18, 0.0)],
                stroke,
            ));
        }
        Icon::Share => {
            painter.circle_filled(p(0.24, -0.24), half * 0.15, color);
            painter.circle_filled(p(-0.28, 0.0), half * 0.15, color);
            painter.circle_filled(p(0.24, 0.24), half * 0.15, color);
            painter.add(egui::Shape::line(
                vec![p(-0.16, -0.04), p(0.12, -0.18)],
                thin,
            ));
            painter.add(egui::Shape::line(vec![p(-0.16, 0.04), p(0.12, 0.18)], thin));
        }
        Icon::More => {
            for dy in [-0.22, 0.0, 0.22] {
                painter.circle_filled(p(0.0, dy), half * 0.12, color);
            }
        }
        Icon::Lock => {
            let body = Rect::from_center_size(p(0.0, 0.12), Vec2::new(half * 1.0, half * 0.82));
            painter.rect_stroke(body, 3.0, stroke, egui::StrokeKind::Inside);
            let mut points = Vec::new();
            for step in 0..=16 {
                let angle = std::f32::consts::PI + step as f32 / 16.0 * std::f32::consts::PI;
                points.push(pos2(
                    c.x + angle.cos() * half * 0.32,
                    c.y + 0.06 * s + angle.sin() * half * 0.32,
                ));
            }
            painter.add(egui::Shape::line(points, thin));
            painter.circle_filled(p(0.0, 0.12), 1.4, color);
        }
        Icon::ChevronUp => {
            painter.add(egui::Shape::line(
                vec![p(-0.24, 0.10), p(0.0, -0.14), p(0.24, 0.10)],
                stroke,
            ));
        }
        Icon::Print => {
            painter.rect_stroke(
                Rect::from_center_size(p(0.0, 0.10), Vec2::new(half * 1.15, half * 0.62)),
                3.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_center_size(p(0.0, -0.26), Vec2::new(half * 0.78, half * 0.42)),
                2.0,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_center_size(p(0.0, 0.30), Vec2::new(half * 0.78, half * 0.34)),
                2.0,
                thin,
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// Fixed chrome sizes shared by the layout and the widgets.
pub mod metrics {
    /// Title bar height.
    pub const TITLE_BAR: f32 = 46.0;
    /// One icon box for the rail, tool panel and both toolbar layouts
    /// (BUG-074: the AI Assistant tile used to look larger than the rest).
    pub const GLYPH: f32 = 16.0;
    /// Height of every text box, button and drop-down.
    pub const CONTROL: f32 = 32.0;
    /// Find bar: one control with room above and below.
    pub const FIND_BAR: f32 = 48.0;
    /// Command toolbar height.
    pub const TOOL_BAR: f32 = 56.0;
    /// Left icon rail width.
    pub const RAIL: f32 = 78.0;
    /// Pages panel width.
    pub const PAGES: f32 = 206.0;
    /// Tools panel width.
    pub const TOOLS: f32 = 206.0;
    /// Bottom document bar height.
    pub const STATUS_BAR: f32 = 44.0;
    /// Status message strip above the document bar.
    pub const STATUS_LINE: f32 = 26.0;
    /// Minimum canvas width before panels collapse.
    pub const MIN_CANVAS: f32 = 320.0;
}

/// Rectangles for every chrome region at one window size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellLayout {
    /// Application title bar.
    pub title: Rect,
    /// Command toolbar below the title bar.
    pub tools_bar: Rect,
    /// Icon rail on the far left.
    pub rail: Rect,
    /// Pages thumbnails panel.
    pub pages: Rect,
    /// Document canvas.
    pub canvas: Rect,
    /// Right-hand tools panel.
    pub tools: Rect,
    /// Bottom control bar.
    pub status: Rect,
}

/// Compute the shell rectangles.
///
/// Panels keep their nominal width until the canvas would fall below
/// [`metrics::MIN_CANVAS`]; then the pages panel collapses first, followed by
/// the tools panel. The title bar, toolbar, rail and status bar are always
/// present.
#[must_use]
pub fn shell_layout(available: Rect, show_pages: bool, show_tools: bool) -> ShellLayout {
    let width = available.width().max(0.0);
    let height = available.height().max(0.0);
    let title = Rect::from_min_size(available.min, vec2(width, metrics::TITLE_BAR.min(height)));
    let tools_bar = Rect::from_min_size(
        pos2(available.min.x, title.max.y),
        vec2(
            width,
            metrics::TOOL_BAR.min((height - title.height()).max(0.0)),
        ),
    );
    let status_height =
        metrics::STATUS_BAR.min((height - title.height() - tools_bar.height()).max(0.0));
    let status = Rect::from_min_size(
        pos2(available.min.x, available.max.y - status_height),
        vec2(width, status_height),
    );
    let body_top = tools_bar.max.y;
    let body_bottom = status.min.y.max(body_top);
    let body_height = (body_bottom - body_top).max(0.0);

    let rail_width = metrics::RAIL.min(width);
    let rail = Rect::from_min_size(
        pos2(available.min.x, body_top),
        vec2(rail_width, body_height),
    );

    let mut pages_width = if show_pages { metrics::PAGES } else { 0.0 };
    let mut tools_width = if show_tools { metrics::TOOLS } else { 0.0 };

    if width - rail_width - pages_width - tools_width < metrics::MIN_CANVAS {
        pages_width = 0.0;
    }
    if width - rail_width - pages_width - tools_width < metrics::MIN_CANVAS {
        tools_width = 0.0;
    }

    let pages = Rect::from_min_size(pos2(rail.max.x, body_top), vec2(pages_width, body_height));
    let tools = Rect::from_min_size(
        pos2(available.max.x - tools_width, body_top),
        vec2(tools_width, body_height),
    );
    let canvas_width = (tools.min.x - pages.max.x).max(0.0);
    let canvas = Rect::from_min_size(pos2(pages.max.x, body_top), vec2(canvas_width, body_height));

    ShellLayout {
        title,
        tools_bar,
        rail,
        pages,
        canvas,
        tools,
        status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(width: f32, height: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height))
    }

    #[test]
    fn layout_regions_are_ordered_and_do_not_overlap() {
        let layout = shell_layout(window(1440.0, 900.0), true, true);
        assert_eq!(layout.title.min, pos2(0.0, 0.0));
        assert_eq!(layout.title.height(), metrics::TITLE_BAR);
        assert_eq!(layout.tools_bar.min.y, layout.title.max.y);
        assert_eq!(layout.rail.min.y, layout.tools_bar.max.y);
        assert_eq!(layout.pages.min.x, layout.rail.max.x);
        assert_eq!(layout.canvas.min.x, layout.pages.max.x);
        assert_eq!(layout.tools.max.x, 1440.0);
        assert_eq!(layout.canvas.max.x, layout.tools.min.x);
        assert_eq!(layout.status.max.y, 900.0);
        assert_eq!(layout.canvas.max.y, layout.status.min.y);
        assert!(layout.canvas.width() >= metrics::MIN_CANVAS);
    }

    #[test]
    fn collapsing_rules_keep_a_usable_canvas() {
        let narrow = shell_layout(window(700.0, 700.0), true, true);
        assert_eq!(narrow.pages.width(), 0.0, "pages collapse first");
        assert!(narrow.canvas.width() >= metrics::MIN_CANVAS);

        let tiny = shell_layout(window(500.0, 600.0), true, true);
        assert_eq!(tiny.pages.width(), 0.0);
        assert_eq!(tiny.tools.width(), 0.0, "tools collapse second");
        assert!(tiny.canvas.width() >= 0.0);
    }

    #[test]
    fn layout_survives_degenerate_window_sizes() {
        for (width, height) in [(0.0, 0.0), (1.0, 1.0), (320.0, 200.0)] {
            let layout = shell_layout(window(width, height), true, true);
            assert!(layout.title.width() >= 0.0);
            assert!(layout.canvas.width() >= 0.0);
            assert!(layout.canvas.height() >= 0.0);
        }
    }

    #[test]
    fn light_theme_text_is_readable_on_every_surface() {
        let palette = Palette::light();
        for surface in [
            palette.panel,
            palette.surface,
            palette.canvas,
            palette.accent_soft,
        ] {
            assert!(
                contrast_ratio(palette.text, surface) >= 7.0,
                "light text contrast {} on {surface:?}",
                contrast_ratio(palette.text, surface)
            );
        }
        assert!(contrast_ratio(palette.text_muted, palette.panel) >= 4.5);
        assert!(contrast_ratio(palette.accent, palette.panel) >= 3.0);
    }

    #[test]
    fn dark_theme_text_is_readable_on_every_surface() {
        let palette = Palette::dark();
        for surface in [
            palette.panel,
            palette.surface,
            palette.canvas,
            palette.accent_soft,
        ] {
            assert!(
                contrast_ratio(palette.text, surface) >= 7.0,
                "dark text contrast {} on {surface:?}",
                contrast_ratio(palette.text, surface)
            );
        }
        assert!(contrast_ratio(palette.text_muted, palette.panel) >= 4.5);
        assert!(contrast_ratio(palette.accent, palette.panel) >= 3.0);
    }

    /// BUG-064 and BUG-072: text boxes and checkboxes have a visible edge.
    #[test]
    fn control_edges_are_visible_in_both_themes() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let ctx = egui::Context::default();
            apply(&ctx, mode);
            let style = ctx.style();
            let palette = Palette::for_mode(mode);
            let edge = style.visuals.widgets.inactive.bg_stroke;
            assert!(edge.width >= 1.0, "{mode:?}: edge width {}", edge.width);
            for behind in [palette.panel, style.visuals.text_edit_bg_color()] {
                let ratio = contrast_ratio(edge.color, behind);
                assert!(ratio >= 3.0, "{mode:?}: edge contrast {ratio}");
            }
            // A checkbox is filled with the inactive surface, so its 1 pt edge
            // must clear 3:1 against that fill, not only the panel. Anti-
            // aliasing eats part of a hairline, so keep a small margin
            // (BUG-072; the light theme sat exactly at 3.00 before).
            let checkbox_fill = style.visuals.widgets.inactive.bg_fill;
            assert_eq!(checkbox_fill, palette.surface);
            let checkbox_edge = contrast_ratio(edge.color, checkbox_fill);
            assert!(
                checkbox_edge >= 3.5,
                "{mode:?}: checkbox edge contrast {checkbox_edge}"
            );
            assert!(style.spacing.interact_size.y >= 32.0);
            // A checkbox whose corners reach its middle looks like a radio button.
            let corner = f32::from(style.visuals.widgets.inactive.corner_radius.nw);
            assert!(
                corner <= style.spacing.icon_width / 3.0,
                "checkbox corner {corner}"
            );
            let error = contrast_ratio(style.visuals.error_fg_color, palette.panel);
            assert!(error >= 4.5, "{mode:?}: error text contrast {error}");
        }
    }

    #[test]
    fn button_styles_keep_text_readable_in_every_state() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(mode);
            for kind in [ButtonKind::Main, ButtonKind::Normal, ButtonKind::Danger] {
                let style = palette.button_style(kind);
                for state in [
                    ButtonInteraction::Idle,
                    ButtonInteraction::Hovered,
                    ButtonInteraction::Pressed,
                    ButtonInteraction::Disabled,
                ] {
                    let colors = style.state(state);
                    let ratio = contrast_ratio(colors.text, colors.fill);
                    // Every state keeps the 4.5:1 label floor, including the
                    // dimmed disabled fill (BUG-103 review).
                    assert!(
                        ratio >= 4.5,
                        "{mode:?} {kind:?} {state:?}: text {:?} on {:?} is {ratio}",
                        colors.text,
                        colors.fill
                    );
                    // A translucent fill is composited over the panel, so the
                    // painted label contrast differs from the token pair. The
                    // 0.8 gamma-multiplied pressed fill made white 4.14:1 on
                    // the light frame while its premultiplied token read 7.08
                    // (BUG-123 review). Every button fill stays opaque.
                    assert_eq!(
                        colors.fill.a(),
                        255,
                        "{mode:?} {kind:?} {state:?}: the fill is translucent"
                    );
                }
            }
        }
    }

    /// BUG-103: a disabled Normal button used the same fill and border as an
    /// enabled one, so only the label hinted that it was inactive. The disabled
    /// tokens now dim both the fill and the edge, and every kind shares them.
    #[test]
    fn disabled_buttons_have_a_second_cue_beyond_the_label() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(mode);
            let normal = palette.button_style(ButtonKind::Normal);
            assert_ne!(
                normal.disabled.fill, normal.idle.fill,
                "{mode:?}: a disabled Normal still has the enabled fill"
            );
            assert_ne!(
                normal.disabled.border, normal.idle.border,
                "{mode:?}: a disabled Normal still has the enabled border"
            );
            // "Dimmer" means lower luminance in both themes; a lighter or
            // equally light fill would read as a raised, enabled control.
            assert!(
                relative_luminance(normal.disabled.fill) < relative_luminance(normal.idle.fill),
                "{mode:?}: the disabled fill is not dimmer than the enabled fill"
            );
            let fill_cue = contrast_ratio(normal.disabled.fill, normal.idle.fill);
            assert!(
                fill_cue >= 1.15,
                "{mode:?}: the disabled fill cue is only {fill_cue}"
            );
            // "Dimmer" for the edge means fainter against its own fill, not
            // lower luminance: on the light theme the fainter edge is lighter.
            let active_edge = contrast_ratio(normal.idle.border, normal.idle.fill);
            let disabled_edge = contrast_ratio(normal.disabled.border, normal.disabled.fill);
            assert!(
                disabled_edge < active_edge,
                "{mode:?}: the disabled edge is as strong as the active edge \
                 ({disabled_edge} vs {active_edge})"
            );
            assert!(
                disabled_edge <= 2.4,
                "{mode:?}: the disabled edge is still an active-strength edge ({disabled_edge})"
            );
            // Every kind paints the same disabled tokens, so Main, Normal and
            // Danger controls look equally inactive. The dimmed fill must not
            // hide an unreadable label: keep the 4.5:1 floor.
            for kind in [ButtonKind::Main, ButtonKind::Normal, ButtonKind::Danger] {
                let disabled = palette.button_style(kind).disabled;
                assert_eq!(disabled, normal.disabled, "{mode:?} {kind:?}");
                let ratio = contrast_ratio(disabled.text, disabled.fill);
                assert!(
                    ratio >= 4.5,
                    "{mode:?} {kind:?}: disabled label on the dimmed fill is {ratio}"
                );
            }
        }
    }

    /// BUG-103: the focus/hover ring is painted in `palette.text`, including
    /// where it meets the accent Main fill. Assert the 3:1 component floor on
    /// both themes instead of only documenting the number.
    #[test]
    fn ring_text_clears_three_to_one_on_the_accent_fill() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(mode);
            let ratio = contrast_ratio(palette.text, palette.accent);
            assert!(
                ratio >= 3.0,
                "{mode:?}: the ring colour on the accent fill is {ratio}"
            );
        }
    }

    #[test]
    fn button_styles_have_distinct_fills() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(mode);
            let main = palette.button_style(ButtonKind::Main).idle.fill;
            let normal = palette.button_style(ButtonKind::Normal).idle.fill;
            let danger = palette.button_style(ButtonKind::Danger).idle.fill;
            assert_ne!(main, normal, "{mode:?}: main and normal share a fill");
            assert_ne!(normal, danger, "{mode:?}: normal and danger share a fill");
            assert_ne!(main, danger, "{mode:?}: main and danger share a fill");
        }
    }

    #[test]
    fn main_and_danger_are_colour_coded() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(mode);
            let main = palette.button_style(ButtonKind::Main);
            let danger = palette.button_style(ButtonKind::Danger);
            assert_eq!(main.idle.fill, palette.accent, "{mode:?}: main fill");
            assert_eq!(main.idle.text, palette.on_accent(), "{mode:?}: main text");
            assert_eq!(
                danger.idle.border, palette.accent,
                "{mode:?}: danger outline"
            );
            assert!(
                contrast_ratio(danger.idle.text, palette.panel) >= 4.5,
                "{mode:?}: danger label on the panel"
            );
        }
    }

    /// BUG-072: the reported bug was a pressed button whose label turned red.
    /// Render a real egui button, hover it, hold the primary pointer on it and
    /// assert the colour egui would paint is the normal body text colour.
    #[test]
    fn pressed_or_hovered_button_keeps_the_normal_text_colour() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let ctx = egui::Context::default();
            apply(&ctx, mode);
            let palette = Palette::for_mode(mode);
            let pointer = egui::pos2(60.0, 24.0);
            let mut hovered = None;
            let mut pressed = None;
            for step in 0..4 {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(240.0, 80.0),
                    )),
                    time: Some(f64::from(step) * 0.1),
                    focused: true,
                    ..Default::default()
                };
                if step >= 1 {
                    input.events.push(egui::Event::PointerMoved(pointer));
                }
                if step >= 2 {
                    input.events.push(egui::Event::PointerButton {
                        pos: pointer,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let response = ui.add(egui::Button::new("Pressed"));
                        let visuals = ui.style().interact(&response);
                        if response.is_pointer_button_down_on() {
                            pressed = Some(visuals.text_color());
                        } else if response.hovered() {
                            hovered = Some(visuals.text_color());
                        }
                    });
                });
            }
            assert_eq!(hovered, Some(palette.text), "{mode:?}: hovered label");
            assert_eq!(pressed, Some(palette.text), "{mode:?}: pressed label");
        }
    }

    #[test]
    fn paper_ink_stays_readable_in_both_themes() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let paper = PaperPalette::for_mode(mode);
            assert!(
                contrast_ratio(paper.ink, paper.paper) >= 12.0,
                "paper ink contrast {} in {mode:?}",
                contrast_ratio(paper.ink, paper.paper)
            );
            assert!(contrast_ratio(paper.muted, paper.paper) >= 4.5);
            assert!(contrast_ratio(paper.accent, paper.paper) >= 3.0);
        }
    }

    /// BUG-076: the rail, the side-panel tile and the active tab must use the
    /// same selection tokens, and the label must stay readable on the fill.
    #[test]
    fn rail_panel_and_tab_selection_share_one_style() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let body = Palette::for_mode(mode).selection();
            let title = TitlePalette::for_mode(mode).selection();
            assert_eq!(
                body, title,
                "{mode:?}: the rail/side panel and the title-bar tab disagree"
            );
            let text = contrast_ratio(body.text, body.fill);
            assert!(
                text >= 7.0,
                "{mode:?}: selection label {text} on the selection fill"
            );
            let border = contrast_ratio(body.border, body.fill);
            assert!(
                border >= 3.0,
                "{mode:?}: selection outline {border} on the selection fill"
            );
            // The old page label used the error red. The body text token is not
            // the accent or the danger red, so a selection does not read as an
            // error.
            assert_ne!(
                body.text, body.border,
                "{mode:?}: label must not be the accent"
            );
            assert_ne!(body.text, body.fill, "{mode:?}: label must not vanish");
        }
    }

    #[test]
    fn title_bar_text_is_readable_on_the_dark_bar() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = TitlePalette::for_mode(mode);
            assert!(
                contrast_ratio(palette.text, palette.background) >= 7.0,
                "title text contrast {} in {mode:?}",
                contrast_ratio(palette.text, palette.background)
            );
            assert!(contrast_ratio(palette.text_muted, palette.background) >= 4.5);
            assert!(contrast_ratio(palette.accent, palette.background) >= 3.0);
        }
    }

    /// T-0515: secondary text is painted on every shell surface, not only the
    /// panel. A 4.5:1 requirement on the panel alone left the light theme's
    /// muted metadata at 4.16 on the hover surface and 4.33 on the selection
    /// fill.
    #[test]
    fn secondary_text_clears_4_5_on_every_shell_surface() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Palette::for_mode(mode);
            for (name, surface) in [
                ("panel", palette.panel),
                ("surface", palette.surface),
                ("surface_hover", palette.surface_hover),
                ("canvas", palette.canvas),
                ("selection", palette.accent_soft),
                ("app_bg", palette.app_bg),
            ] {
                let muted = contrast_ratio(palette.text_muted, surface);
                assert!(
                    muted >= 4.5,
                    "{mode:?}: secondary text on {name} is {muted}"
                );
            }
        }
    }

    /// D-01: Geist is the UI sans and JetBrains Mono the data face, the
    /// default faces stay as glyph fallbacks, and every named weight family
    /// exists so a role can always be laid out.
    #[test]
    fn fonts_register_geist_and_jetbrains_mono_with_fallbacks() {
        use egui::FontFamily;
        use typography::{
            GEIST_MEDIUM_FONT, GEIST_REGULAR_FONT, GEIST_SEMIBOLD_FONT, JETBRAINS_MONO_MEDIUM_FONT,
            JETBRAINS_MONO_REGULAR_FONT, MONO_MEDIUM_FAMILY, SANS_MEDIUM_FAMILY,
            SANS_SEMIBOLD_FAMILY,
        };

        let definitions = typography::font_definitions();
        let family = |name: &FontFamily| {
            definitions
                .families
                .get(name)
                .cloned()
                .unwrap_or_else(|| panic!("{name:?} is not registered"))
        };

        let proportional = family(&FontFamily::Proportional);
        assert_eq!(
            proportional.first().map(String::as_str),
            Some(GEIST_REGULAR_FONT),
            "the UI sans is Geist first: {proportional:?}"
        );
        assert!(
            proportional.iter().any(|font| font == "NotoEmoji-Regular"),
            "the default glyph fallbacks are kept: {proportional:?}"
        );
        let monospace = family(&FontFamily::Monospace);
        assert_eq!(
            monospace.first().map(String::as_str),
            Some(JETBRAINS_MONO_REGULAR_FONT),
            "the data face is JetBrains Mono first: {monospace:?}"
        );

        for (name, expected) in [
            (SANS_MEDIUM_FAMILY, GEIST_MEDIUM_FONT),
            (SANS_SEMIBOLD_FAMILY, GEIST_SEMIBOLD_FONT),
            (MONO_MEDIUM_FAMILY, JETBRAINS_MONO_MEDIUM_FONT),
        ] {
            let faces = family(&FontFamily::Name(name.into()));
            assert_eq!(faces.first().map(String::as_str), Some(expected), "{name}");
            assert!(faces.len() > 1, "{name} keeps the fallback faces");
        }

        // Every embedded face is registered and is a real, non-trivial font.
        for key in [
            GEIST_REGULAR_FONT,
            GEIST_MEDIUM_FONT,
            GEIST_SEMIBOLD_FONT,
            JETBRAINS_MONO_REGULAR_FONT,
            JETBRAINS_MONO_MEDIUM_FONT,
        ] {
            let data = definitions
                .font_data
                .get(key)
                .unwrap_or_else(|| panic!("{key} is not embedded"));
            let bytes = data.font.as_ref();
            assert!(bytes.len() > 10_000, "{key} is only {} bytes", bytes.len());
            assert!(
                matches!(
                    &bytes[..4],
                    b"\x00\x01\x00\x00" | b"OTTO" | b"true" | b"ttcf"
                ),
                "{key} is not a TrueType/OpenType face"
            );
        }
    }

    /// D-01: the ten roles are exactly the DESIGN.md 4.2 scale, with its line
    /// heights, weights and the 11 pt body floor.
    #[test]
    fn type_scale_matches_the_design_contract() {
        use typography::{TypeRole, TypeWeight};

        assert_eq!(TypeRole::ALL.len(), 10, "one role per DESIGN.md row");
        let expected = [
            (TypeRole::Display, 24.0, 30.0, TypeWeight::SemiBold),
            (TypeRole::Heading, 16.0, 22.0, TypeWeight::SemiBold),
            (TypeRole::Title, 13.0, 18.0, TypeWeight::SemiBold),
            (TypeRole::Body, 12.0, 17.0, TypeWeight::Regular),
            (TypeRole::BodyStrong, 12.0, 17.0, TypeWeight::SemiBold),
            (TypeRole::Label, 11.5, 16.0, TypeWeight::Medium),
            (TypeRole::Caption, 10.5, 14.0, TypeWeight::Regular),
            (TypeRole::Micro, 9.5, 12.0, TypeWeight::Medium),
            (TypeRole::MonoData, 11.0, 15.0, TypeWeight::Regular),
            (TypeRole::MonoCode, 11.0, 16.0, TypeWeight::Regular),
        ];
        for (role, size, line_height, weight) in expected {
            assert_eq!(role.size(), size, "{role:?} size");
            assert_eq!(role.line_height(), line_height, "{role:?} line height");
            assert_eq!(role.weight(), weight, "{role:?} weight");
            assert!(
                role.line_height() > role.size(),
                "{role:?} leading must be positive"
            );
        }
        assert!(
            TypeRole::Body.size() >= 11.0,
            "body copy never drops below 11 pt"
        );
        assert_eq!(TypeRole::Display.tracking_em(), -0.01);
        assert_eq!(TypeRole::Heading.tracking_em(), -0.01);
        assert_eq!(TypeRole::Body.tracking_em(), 0.0);
    }

    /// D-01: weights resolve through the registered families and the mono
    /// roles are the data face only.
    #[test]
    fn roles_resolve_to_the_expected_families() {
        use egui::FontFamily;
        use typography::{SANS_MEDIUM_FAMILY, SANS_SEMIBOLD_FAMILY, TypeRole};

        assert_eq!(TypeRole::Body.family(), FontFamily::Proportional);
        assert_eq!(TypeRole::Caption.family(), FontFamily::Proportional);
        assert_eq!(
            TypeRole::Label.family(),
            FontFamily::Name(SANS_MEDIUM_FAMILY.into())
        );
        for role in [
            TypeRole::Display,
            TypeRole::Heading,
            TypeRole::Title,
            TypeRole::BodyStrong,
        ] {
            assert_eq!(
                role.family(),
                FontFamily::Name(SANS_SEMIBOLD_FAMILY.into()),
                "{role:?}"
            );
        }
        for role in [TypeRole::MonoData, TypeRole::MonoCode] {
            assert!(role.is_mono(), "{role:?}");
            assert_eq!(role.family(), FontFamily::Monospace, "{role:?}");
        }
        assert!(!TypeRole::Body.is_mono());
    }

    /// D-01: after `apply`, the built-in egui text styles carry the roles, so
    /// ordinary widgets inherit Geist at the scale instead of egui defaults.
    #[test]
    fn text_styles_map_to_the_type_roles() {
        use egui::{FontFamily, TextStyle};
        use typography::TypeRole;

        let ctx = egui::Context::default();
        // `apply` only names the weight families once the installed font set
        // is active. egui binds fonts at the start of the pass after
        // `set_fonts`, so run one installing pass and one settled pass.
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            apply(ctx, ThemeMode::Light)
        });
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            apply(ctx, ThemeMode::Light)
        });
        assert!(typography::is_settled(&ctx), "the second pass is settled");
        let style = ctx.style();
        let resolve = |text_style: TextStyle| {
            style
                .text_styles
                .get(&text_style)
                .cloned()
                .unwrap_or_else(|| panic!("{text_style:?} has no font"))
        };
        for (text_style, role) in [
            (TextStyle::Small, TypeRole::Caption),
            (TextStyle::Body, TypeRole::Body),
            (TextStyle::Monospace, TypeRole::MonoData),
            (TextStyle::Button, TypeRole::Label),
            (TextStyle::Heading, TypeRole::Heading),
        ] {
            assert_eq!(
                resolve(text_style.clone()),
                role.font_id(),
                "{text_style:?}"
            );
        }
        assert_eq!(resolve(TextStyle::Body).family, FontFamily::Proportional);
        assert_eq!(
            resolve(TextStyle::Button).family,
            FontFamily::Name("Geist Medium".into())
        );
        assert_eq!(
            resolve(TextStyle::Heading).family,
            FontFamily::Name("Geist SemiBold".into())
        );
        assert_eq!(resolve(TextStyle::Monospace).family, FontFamily::Monospace);
        for role in TypeRole::ALL {
            let font = style
                .text_styles
                .get(&role.text_style())
                .unwrap_or_else(|| panic!("{role:?} has no settled style entry"));
            assert_eq!(font.size, role.size(), "{role:?} size");
            assert_eq!(font.family, role.family(), "{role:?} family");
            assert!(
                !matches!(role.fallback_font_id().family, FontFamily::Name(_)),
                "{role:?} fallback must not name an unbound family"
            );
        }
    }

    /// D-01: a first `apply` during an already-running context still uses
    /// default families for its installing pass, then settles on the next
    /// pass. This is the shell's reapply trigger and keeps egui from naming a
    /// family it has not bound yet.
    #[test]
    fn late_apply_falls_back_for_the_installing_pass_then_settles() {
        use egui::FontFamily;
        use typography::{TypeRole, is_settled};

        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            apply(ctx, ThemeMode::Dark);
        });
        assert!(!is_settled(&ctx), "the installing pass is not settled");
        let fallback = ctx
            .style()
            .text_styles
            .get(&TypeRole::Label.text_style())
            .cloned()
            .expect("role entry for the installing pass");
        assert_eq!(fallback.family, FontFamily::Proportional);
        assert_eq!(fallback.size, TypeRole::Label.size());

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            if !is_settled(ctx) {
                apply(ctx, ThemeMode::Dark);
            }
        });
        assert!(is_settled(&ctx), "the second pass is settled");
        let settled = ctx
            .style()
            .text_styles
            .get(&TypeRole::Label.text_style())
            .cloned()
            .expect("role entry after settling");
        assert_eq!(
            settled.family,
            FontFamily::Name(typography::SANS_MEDIUM_FAMILY.into())
        );
        assert_eq!(settled.size, TypeRole::Label.size());
    }

    /// D-01: sizes are logical points, so a higher DPI scales the whole scale
    /// up and can never shrink the body floor.
    #[test]
    fn type_scale_follows_dpi_and_keeps_the_body_floor() {
        use typography::TypeRole;

        for pixels_per_point in [1.0_f32, 1.5, 2.0] {
            for role in TypeRole::ALL {
                let physical = role.size() * pixels_per_point;
                assert!(
                    physical >= role.size(),
                    "{role:?} shrinks at {pixels_per_point}x"
                );
            }
            assert!(
                TypeRole::Body.size() * pixels_per_point >= 11.0 * pixels_per_point,
                "the 11 pt body floor holds at {pixels_per_point}x"
            );
            assert!(
                TypeRole::Micro.size() * pixels_per_point >= 9.5,
                "micro stays legible at {pixels_per_point}x"
            );
        }
    }
}
