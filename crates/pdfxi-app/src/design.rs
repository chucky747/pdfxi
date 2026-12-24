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
/// roles pick the family that carries their weight. The files are part of the
/// program, so a missing file stops the build. A damaged file is refused at
/// start: its family falls back to egui's default faces and nothing is reported
/// in the UI.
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

    /// Whether egui can use this face; it panics on one that it cannot.
    ///
    /// The parser egui uses has the last word, because a table can have a
    /// correct entry and broken contents (BUG-148). egui also needs a unit
    /// size in the range the parser reports. The directory check comes first:
    /// the parser accepts a face without some of the tables text needs.
    fn looks_like_font(bytes: &[u8]) -> bool {
        use ab_glyph::Font;
        has_text_tables(bytes)
            && ab_glyph::FontRef::try_from_slice(bytes)
                .is_ok_and(|face| face.units_per_em().is_some())
    }

    /// Check the offset table, a sane table count, every table record's bounds
    /// against the file, and the tables text needs. A TrueType collection is
    /// accepted through its first font.
    fn has_text_tables(bytes: &[u8]) -> bool {
        let Some(magic) = bytes.get(..4) else {
            return false;
        };
        let directory_offset = match magic {
            b"ttcf" => {
                // Collection header: tag, major/minor version, font count,
                // then one offset per font.
                let Some(header) = bytes.get(..12) else {
                    return false;
                };
                let num_fonts = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
                if num_fonts == 0 || num_fonts > 64 {
                    return false;
                }
                let Some(first) = bytes.get(12..16) else {
                    return false;
                };
                u32::from_be_bytes([first[0], first[1], first[2], first[3]]) as usize
            }
            b"\x00\x01\x00\x00" | b"OTTO" | b"true" => 0,
            _ => return false,
        };
        sfnt_directory_is_sane(bytes, directory_offset)
    }

    /// Tables text layout needs before epaint can shape a face.
    const REQUIRED_TABLES: [&[u8; 4]; 4] = [b"head", b"hhea", b"maxp", b"cmap"];

    /// Whether the sfnt table directory at `start` fits `bytes` and carries
    /// the required text tables.
    fn sfnt_directory_is_sane(bytes: &[u8], start: usize) -> bool {
        let Some(header) = start.checked_add(12).and_then(|end| bytes.get(start..end)) else {
            return false;
        };
        let num_tables = u16::from_be_bytes([header[4], header[5]]) as usize;
        if num_tables == 0 || num_tables > 512 {
            return false;
        }
        let Some(directory) = num_tables
            .checked_mul(16)
            .and_then(|records| records.checked_add(12))
            .and_then(|len| start.checked_add(len))
            .and_then(|end| bytes.get(start..end))
        else {
            return false;
        };
        let mut found = [false; REQUIRED_TABLES.len()];
        for record in directory[12..].as_chunks::<16>().0 {
            let tag = &record[..4];
            // Every real table tag is four printable ASCII characters.
            if !tag
                .iter()
                .all(|byte| byte.is_ascii_graphic() || *byte == b' ')
            {
                return false;
            }
            let offset =
                u32::from_be_bytes([record[8], record[9], record[10], record[11]]) as usize;
            let length =
                u32::from_be_bytes([record[12], record[13], record[14], record[15]]) as usize;
            let Some(end) = offset.checked_add(length) else {
                return false;
            };
            if end > bytes.len() {
                return false;
            }
            for (index, required) in REQUIRED_TABLES.iter().enumerate() {
                if tag == *required {
                    found[index] = true;
                }
            }
        }
        found.iter().all(|present| *present)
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

    /// Test-only: run a face through the same header check and insertion the
    /// real font set uses, and report whether it was accepted.
    #[cfg(test)]
    pub(crate) fn face_is_accepted(bytes: &'static [u8]) -> bool {
        let mut definitions = FontDefinitions::default();
        insert_font(&mut definitions, "test-face", bytes)
    }

    /// Test-only: the structural check alone, for non-static byte slices.
    #[cfg(test)]
    pub(crate) fn face_is_valid(bytes: &[u8]) -> bool {
        looks_like_font(bytes)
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
        definitions_with([
            GEIST_REGULAR,
            GEIST_MEDIUM,
            GEIST_SEMIBOLD,
            JETBRAINS_MONO_REGULAR,
            JETBRAINS_MONO_MEDIUM,
        ])
    }

    /// [`font_definitions`] from the given files: Geist Regular, Medium and
    /// SemiBold, then JetBrains Mono Regular and Medium.
    pub(crate) fn definitions_with(faces: [&'static [u8]; 5]) -> FontDefinitions {
        let [geist, geist_medium, geist_semibold, mono, mono_medium] = faces;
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

        let geist = insert_font(&mut definitions, GEIST_REGULAR_FONT, geist);
        let geist_medium = insert_font(&mut definitions, GEIST_MEDIUM_FONT, geist_medium);
        let geist_semibold = insert_font(&mut definitions, GEIST_SEMIBOLD_FONT, geist_semibold);
        let mono = insert_font(&mut definitions, JETBRAINS_MONO_REGULAR_FONT, mono);
        let mono_medium = insert_font(&mut definitions, JETBRAINS_MONO_MEDIUM_FONT, mono_medium);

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

        /// A rich-text run for emphasised inline text at this role's size.
        ///
        /// egui's [`egui::RichText::strong`] only changes the text colour, so
        /// it never gives the SemiBold face DESIGN.md 4.2 asks of emphasised
        /// inline copy. This keeps the role's size, line height and tracking
        /// and swaps the family for the SemiBold one; mono roles use the
        /// Medium mono face, the heaviest mono face registered. Before the
        /// bundled fonts are active it falls back to the default family,
        /// exactly like [`Self::rich_in`].
        #[must_use]
        pub fn strong_in(self, ui: &egui::Ui, text: impl Into<String>) -> egui::RichText {
            let family = if is_settled(ui.ctx()) {
                if self.is_mono() {
                    TypeWeight::SemiBold.mono_family()
                } else {
                    TypeWeight::SemiBold.family()
                }
            } else if self.is_mono() {
                egui::FontFamily::Monospace
            } else {
                egui::FontFamily::Proportional
            };
            egui::RichText::new(text)
                .font(egui::FontId::new(self.size(), family))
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

    /// One label that mixes type roles, such as prose followed by a mono count.
    ///
    /// Returning a single [`egui::text::LayoutJob`] keeps the line as one
    /// widget, so its accessible text is exactly the concatenation of the runs
    /// while each run keeps its own face, size and line height. This is how a
    /// sentence carries a tabular numeral without splitting into two labels.
    #[must_use]
    pub fn mixed_line_in(
        ui: &egui::Ui,
        runs: &[(TypeRole, String)],
        color: egui::Color32,
    ) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::default();
        for (role, text) in runs {
            job.append(
                text,
                0.0,
                egui::TextFormat {
                    font_id: role.font_id_in(ui),
                    line_height: Some(role.line_height()),
                    extra_letter_spacing: role.tracking_em() * role.size(),
                    color,
                    ..Default::default()
                },
            );
        }
        job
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

/// One complete color set for the shell (DESIGN.md section 3).
///
/// Light and dark are the same warm neutral family at different lightness:
/// every neutral keeps red >= green >= blue, the title bar shares these
/// tokens, and the document paper is [`PaperPalette`], never a shell value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Window background behind the panels; title bar body.
    pub app_bg: Color32,
    /// Panel, toolbar, status bar and card background.
    pub panel: Color32,
    /// Raised/inactive surface: inputs at rest, inactive tabs, chips.
    pub surface: Color32,
    /// Hover wash for rows, tabs and icon buttons.
    pub surface_hover: Color32,
    /// Recessed workspace behind the document page.
    pub canvas: Color32,
    /// Hairline structural borders and dividers.
    pub border: Color32,
    /// Quieter separator between rows and sections.
    pub divider: Color32,
    /// Fill of text boxes and unticked checkboxes.
    pub field: Color32,
    /// Edge of text boxes, buttons and checkboxes (3:1 on panel and field).
    pub control_border: Color32,
    /// Primary text.
    pub text: Color32,
    /// Secondary text, metadata and passive icons.
    pub text_muted: Color32,
    /// The one crimson accent: primary action fill, selection outline, rule.
    pub accent: Color32,
    /// Accent on hover: a derived shade of the same crimson.
    pub accent_hover: Color32,
    /// Accent while pressed: a derived shade of the same crimson.
    pub accent_active: Color32,
    /// Readable danger text for destructive actions and errors (BUG-072).
    ///
    /// This is deliberately a separate token from [`Self::accent`]: the accent
    /// is tuned for fills and rules, and in the light theme it is only 6.42:1
    /// on the soft accent hover fill. Light uses a deeper red; dark uses a
    /// lighter red with a margin over 4.5:1 on the dark hover fill.
    pub danger: Color32,
    /// Selection fill and pressed/accent wash.
    pub accent_soft: Color32,
    /// Decorative border on soft accent surfaces.
    pub accent_border: Color32,
    /// Warm-tinted floating shadow (e2).
    pub shadow: Color32,
    /// Deeper warm shadow for dialogs (e3) and the question scrim.
    pub shadow_strong: Color32,
    /// Modal scrim: the warm shadow at a higher alpha.
    pub scrim: Color32,
    /// Inner top rim of a raised accent mark (the double-bezel highlight).
    pub inset_highlight: Color32,
}

impl Palette {
    /// Text color on the accent fill (DESIGN.md 3.6).
    ///
    /// The label is an explicit token, not a contrast guess: white on the
    /// light crimson (5.16:1) and the dark warm-charcoal on the dark crimson
    /// (4.92:1). Both stay readable on the hover and pressed shades.
    #[must_use]
    pub fn on_accent(&self) -> Color32 {
        if self.is_dark() {
            Color32::from_rgb(0x16, 0x13, 0x10)
        } else {
            Color32::WHITE
        }
    }

    /// Warm paper-neutral light theme (DESIGN.md 3.2).
    #[must_use]
    pub fn light() -> Self {
        Self {
            app_bg: Color32::from_rgb(0xf3, 0xf0, 0xec),
            panel: Color32::from_rgb(0xfb, 0xfa, 0xf8),
            surface: Color32::from_rgb(0xf0, 0xed, 0xe8),
            surface_hover: Color32::from_rgb(0xe7, 0xe2, 0xdb),
            canvas: Color32::from_rgb(0xed, 0xe9, 0xe3),
            border: Color32::from_rgb(0xdd, 0xd7, 0xcf),
            divider: Color32::from_rgb(0xe8, 0xe3, 0xdc),
            field: Color32::from_rgb(0xff, 0xfd, 0xfb),
            // 3.53:1 on the checkbox fill (0xf0ede8) and 3.95:1 on the panel:
            // a 1 pt hairline needs the margin to survive anti-aliasing
            // (BUG-072).
            control_border: Color32::from_rgb(0x83, 0x7c, 0x74),
            text: Color32::from_rgb(0x20, 0x1c, 0x18),
            text_muted: Color32::from_rgb(0x66, 0x5f, 0x57),
            accent: Color32::from_rgb(0xc2, 0x40, 0x2f),
            accent_hover: Color32::from_rgb(0xb0, 0x3a, 0x2b),
            accent_active: Color32::from_rgb(0x9c, 0x33, 0x25),
            danger: Color32::from_rgb(0x9f, 0x1d, 0x1d),
            accent_soft: Color32::from_rgb(0xf7, 0xe4, 0xe0),
            accent_border: Color32::from_rgb(0xe9, 0xbd, 0xb3),
            shadow: Color32::from_rgba_unmultiplied(46, 35, 26, 41),
            shadow_strong: Color32::from_rgba_unmultiplied(46, 35, 26, 66),
            // The question scrim needs more dimming than a shadow: the same
            // warm hue at 0.35 alpha (the previous painted darkness).
            scrim: Color32::from_rgba_unmultiplied(46, 35, 26, 89),
            inset_highlight: Color32::from_rgba_unmultiplied(255, 255, 255, 166),
        }
    }

    /// Warm charcoal dark theme (DESIGN.md 3.3).
    #[must_use]
    pub fn dark() -> Self {
        Self {
            app_bg: Color32::from_rgb(0x16, 0x13, 0x10),
            panel: Color32::from_rgb(0x1e, 0x1a, 0x16),
            surface: Color32::from_rgb(0x27, 0x22, 0x1d),
            surface_hover: Color32::from_rgb(0x33, 0x2d, 0x26),
            canvas: Color32::from_rgb(0x10, 0x0e, 0x0c),
            border: Color32::from_rgb(0x3b, 0x34, 0x2c),
            divider: Color32::from_rgb(0x2c, 0x26, 0x20),
            field: Color32::from_rgb(0x17, 0x13, 0x0f),
            // 4.12:1 on the checkbox fill (0x27221d): same 1 pt hairline
            // margin as the light theme (BUG-072).
            control_border: Color32::from_rgb(0x8a, 0x81, 0x78),
            text: Color32::from_rgb(0xf2, 0xed, 0xe7),
            text_muted: Color32::from_rgb(0xa6, 0x9c, 0x91),
            accent: Color32::from_rgb(0xd4, 0x60, 0x4f),
            accent_hover: Color32::from_rgb(0xdf, 0x72, 0x63),
            // Pressed stays >=4.5:1 for the dark on-accent label: the
            // #cd5a4b fill under #161310 is 4.55:1 (DESIGN.md 3.7).
            accent_active: Color32::from_rgb(0xcd, 0x5a, 0x4b),
            danger: Color32::from_rgb(0xff, 0x9b, 0x90),
            accent_soft: Color32::from_rgb(0x3a, 0x22, 0x1c),
            accent_border: Color32::from_rgb(0x5c, 0x33, 0x2a),
            shadow: Color32::from_rgba_unmultiplied(10, 6, 3, 140),
            shadow_strong: Color32::from_rgba_unmultiplied(10, 6, 3, 179),
            scrim: Color32::from_rgba_unmultiplied(10, 6, 3, 150),
            inset_highlight: Color32::from_rgba_unmultiplied(242, 237, 231, 20),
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
            ButtonKind::Main => ButtonStyle {
                idle: ButtonState {
                    fill: self.accent,
                    text: self.on_accent(),
                    border: self.accent,
                },
                hovered: ButtonState {
                    fill: self.accent_hover,
                    text: self.on_accent(),
                    border: self.accent_hover,
                },
                pressed: ButtonState {
                    fill: self.accent_active,
                    text: self.on_accent(),
                    border: self.accent_active,
                },
                disabled,
            },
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
/// The title bar is part of the shell (DESIGN.md 3.4), so every token is the
/// body palette of its mode: `app_bg` background, `panel` for raised controls,
/// `surface_hover` for hover, hairlines and the one accent. It never carries a
/// second palette; the retired cool blue-grey dark bar is gone.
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
    /// Inner top rim of a raised accent mark (the double-bezel highlight).
    pub inset_highlight: Color32,
}

impl TitlePalette {
    /// Text color on the title-bar accent fill (same explicit token as the
    /// body palette, DESIGN.md 3.6).
    #[must_use]
    pub fn on_accent(&self) -> Color32 {
        Palette::for_mode(self.mode()).on_accent()
    }

    /// The mode this title palette belongs to, derived from its background
    /// luminance (the bar is `app_bg` in both modes).
    #[must_use]
    pub fn mode(&self) -> ThemeMode {
        if relative_luminance(self.background) < 0.2 {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        }
    }

    /// The same selection treatment as the body palette (BUG-076).
    #[must_use]
    pub fn selection(&self) -> SelectionStyle {
        SelectionStyle::for_mode(self.mode())
    }

    /// Title-bar colors for a shell theme: the body tokens of that mode.
    #[must_use]
    pub fn for_mode(mode: ThemeMode) -> Self {
        let palette = Palette::for_mode(mode);
        Self {
            background: palette.app_bg,
            surface: palette.panel,
            hover: palette.surface_hover,
            border: palette.border,
            text: palette.text,
            text_muted: palette.text_muted,
            accent: palette.accent,
            accent_soft: palette.accent_soft,
            inset_highlight: palette.inset_highlight,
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
    /// The selection tokens for a shell theme (DESIGN.md 3.6).
    ///
    /// Fill is `accent_soft`, outline is `accent`, label is `text`: a
    /// selection is never an error, so the label is never the accent red.
    #[must_use]
    pub fn for_mode(mode: ThemeMode) -> Self {
        let palette = Palette::for_mode(mode);
        Self {
            fill: palette.accent_soft,
            border: palette.accent,
            text: palette.text,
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
    /// Paper colors for a shell theme (DESIGN.md 3.5).
    ///
    /// Independent of [`Palette`] by design: a page is paper, not chrome.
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
                shadow: Color32::from_rgba_unmultiplied(46, 35, 26, 20),
            },
            ThemeMode::Dark => Self {
                paper: Color32::from_rgb(0x1c, 0x1b, 0x18),
                ink: Color32::from_rgb(0xf5, 0xf2, 0xee),
                muted: Color32::from_rgb(0xa8, 0xa2, 0x9b),
                rule: Color32::from_rgb(0x33, 0x30, 0x2b),
                highlight: Color32::from_rgb(0x4a, 0x20, 0x24),
                accent: Color32::from_rgb(0xff, 0x5c, 0x5c),
                cover_top: Color32::from_rgb(0xb8, 0x24, 0x2a),
                cover_bottom: Color32::from_rgb(0x5e, 0x12, 0x18),
                card: Color32::from_rgb(0x26, 0x23, 0x21),
                card_border: Color32::from_rgb(0x36, 0x30, 0x28),
                shadow: Color32::from_rgba_unmultiplied(10, 6, 3, 89),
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
    // One 16 pt glyph box everywhere (DESIGN.md 5.2, 7): checkbox and
    // collapsing-header marks inherit the same box and 8 pt icon gap.
    style.spacing.icon_width = components::GLYPH;
    style.spacing.icon_width_inner = 10.0;
    style.spacing.icon_spacing = space::ICON_LABEL;
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.menu_spacing = space::S4;
    // The default combo is 100 pt; the shell's pickers (zoom, layout, split,
    // level filter) carry longer labels, so the shared floor is a little wider.
    style.spacing.combo_width = 120.0;
    // Tooltips: 500 ms (DESIGN.md 10), pinned here rather than inherited.
    style.interaction.tooltip_delay = components::TOOLTIP_DELAY;
    // 8-point card margin: enough to keep text and controls off the frame at
    // 800x400, small enough that a card's frame still fits inside the page.
    style.spacing.window_margin = egui::Margin::same(8);
    style.spacing.indent = 16.0;
    // DESIGN.md 9: egui's own animations (window and popup fade, scroll
    // smoothing) use the base token, and reduced motion collapses it to zero.
    style.animation_time = motion::duration(ctx, motion::Token::Base);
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
    // Materiality (DESIGN.md 5.3-5.5): concentric radii, warm tinted shadows
    // and the recessed canvas. egui paints popup and window shadows itself, so
    // they are set here from the elevation tokens instead of a generic black.
    style.visuals.window_corner_radius = radii::corner(radii::R4);
    style.visuals.menu_corner_radius = radii::corner(radii::R3);
    style.visuals.window_shadow = elevation::shadow(elevation::Level::E3, &palette);
    style.visuals.popup_shadow = elevation::shadow(elevation::Level::E2, &palette);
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
        (&mut style.visuals.widgets.inactive.corner_radius, radii::R2),
        (&mut style.visuals.widgets.hovered.corner_radius, radii::R2),
        (&mut style.visuals.widgets.active.corner_radius, radii::R2),
        (
            &mut style.visuals.widgets.noninteractive.corner_radius,
            radii::R2,
        ),
    ] {
        *corner = radii::corner(radius);
    }
    style.visuals.widgets.open.corner_radius = radii::corner(radii::R2);
    // Error text is the danger token, not the accent: the accent means
    // "action or selected", a red label means failure (DESIGN.md 3.6).
    style.visuals.error_fg_color = palette.danger;
    // The design has no second accent; the words say that it is a warning.
    style.visuals.warn_fg_color = palette.text;
    style.visuals.code_bg_color = palette.surface;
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
    /// Horizontal three-dot overflow (toolbar overflow menu, distinct from
    /// the vertical [`Self::More`] page menu).
    Ellipsis,
    /// Padlock.
    Lock,
    /// Chevron pointing up.
    ChevronUp,
    /// Printer.
    Print,
}

impl Icon {
    /// Every glyph, in declaration order.
    ///
    /// The icon contract tests walk this list: distinct geometry per command,
    /// one 16 pt box, the three stroke weights and the documented colour
    /// roles. A new glyph is added here with its variant.
    pub const ALL: [Self; 59] = [
        Self::Home,
        Self::File,
        Self::Folder,
        Self::Properties,
        Self::Recent,
        Self::Refresh,
        Self::Star,
        Self::Shared,
        Self::Pages,
        Self::Comment,
        Self::Sparkle,
        Self::Edit,
        Self::Highlight,
        Self::Sign,
        Self::Organize,
        Self::Export,
        Self::Convert,
        Self::Combine,
        Self::Protect,
        Self::Search,
        Self::Bell,
        Self::Help,
        Self::Sun,
        Self::Moon,
        Self::ChevronLeft,
        Self::ChevronRight,
        Self::ChevronDown,
        Self::Plus,
        Self::Minus,
        Self::Grid,
        Self::List,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::FitPage,
        Self::Fullscreen,
        Self::ActualSize,
        Self::Present,
        Self::Check,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::Undo,
        Self::Redo,
        Self::RotateLeft,
        Self::RotateRight,
        Self::Tools,
        Self::Form,
        Self::Redact,
        Self::Close,
        Self::Minimize,
        Self::Maximize,
        Self::Restore,
        Self::Gear,
        Self::Send,
        Self::Share,
        Self::More,
        Self::Ellipsis,
        Self::Lock,
        Self::ChevronUp,
        Self::Print,
    ];
}

// T-0583: every stroke the icon painter creates, so a test can prove the
// stroke weights and colour roles of every glyph instead of eyeballing a few.
#[cfg(test)]
thread_local! {
    static GLYPH_STROKES: std::cell::RefCell<Vec<(Icon, f32, Color32)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// One icon stroke from a design token, recorded in tests.
fn glyph_stroke(glyph: Icon, width: f32, color: Color32) -> Stroke {
    #[cfg(test)]
    GLYPH_STROKES.with(|strokes| strokes.borrow_mut().push((glyph, width, color)));
    #[cfg(not(test))]
    let _ = glyph;
    Stroke::new(width, color)
}

/// Take the strokes recorded since the last call (tests only).
#[cfg(test)]
fn take_glyph_strokes() -> Vec<(Icon, f32, Color32)> {
    GLYPH_STROKES.with(|strokes| std::mem::take(&mut *strokes.borrow_mut()))
}

/// The 0.5 pt icon lattice of one glyph box, relative to its centre.
///
/// DESIGN.md 7: shapes are built on a 0.5 pt grid. The grid is relative to the
/// glyph centre, so the same glyph is identical at any box size or position.
#[derive(Clone, Copy, Debug)]
struct GlyphGrid {
    center: egui::Pos2,
}

impl GlyphGrid {
    fn new(center: egui::Pos2) -> Self {
        Self { center }
    }

    /// Snap one offset from the centre, in points, to the lattice.
    fn offset(&self, value: f32) -> f32 {
        (value / components::ICON_GRID).round() * components::ICON_GRID
    }

    /// Snap an absolute point around the box centre.
    fn point(&self, point: egui::Pos2) -> egui::Pos2 {
        egui::pos2(
            self.center.x + self.offset(point.x - self.center.x),
            self.center.y + self.offset(point.y - self.center.y),
        )
    }

    /// Snap a length (radius, extent) to the lattice.
    fn length(&self, value: f32) -> f32 {
        (value / components::ICON_GRID).round() * components::ICON_GRID
    }

    /// Snap a rectangle's centre and size.
    fn rect(&self, rect: egui::Rect) -> egui::Rect {
        egui::Rect::from_center_size(
            self.point(rect.center()),
            egui::vec2(self.length(rect.width()), self.length(rect.height())),
        )
    }
}

/// One primitive the icon pen emitted, recorded in tests.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
enum GlyphPrimitive {
    /// A stroked polyline.
    Path {
        points: Vec<egui::Pos2>,
        closed: bool,
        width: f32,
    },
    /// The round caps/joins drawn for a path: one disc per vertex.
    RoundJoin {
        points: Vec<egui::Pos2>,
        radius: f32,
    },
    /// A filled polygon.
    FilledPath { points: Vec<egui::Pos2> },
    /// A stroked or filled circle.
    Circle {
        center: egui::Pos2,
        radius: f32,
        width: Option<f32>,
    },
    /// A stroked or filled rectangle.
    Rect {
        rect: egui::Rect,
        radius: u8,
        width: Option<f32>,
    },
    /// Text (only ActualSize draws it).
    Text { pos: egui::Pos2 },
}

#[cfg(test)]
thread_local! {
    static GLYPH_PRIMITIVES: std::cell::RefCell<Vec<(Icon, GlyphPrimitive)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The one drawing surface inside [`icon`].
///
/// It shadows the real painter, so the glyph body cannot bypass it: every
/// point, centre, extent and radius is snapped to the 0.5 pt lattice at
/// emission, every polyline is stroked segment by segment and gets a filled
/// disc of half the stroke width at every vertex and endpoint (round caps and
/// joins - epaint 0.33 only tessellates miter joins), and tests record the
/// emitted primitives.
struct Pen<'a> {
    painter: &'a egui::Painter,
    /// Only the test recorder reads it.
    #[cfg(test)]
    glyph: Icon,
    grid: GlyphGrid,
}

impl<'a> Pen<'a> {
    fn new(painter: &'a egui::Painter, glyph: Icon, center: egui::Pos2) -> Self {
        #[cfg(not(test))]
        let _ = glyph;
        Self {
            painter,
            #[cfg(test)]
            glyph,
            grid: GlyphGrid::new(center),
        }
    }

    #[cfg(test)]
    fn record(&self, primitive: GlyphPrimitive) {
        GLYPH_PRIMITIVES.with(|primitives| primitives.borrow_mut().push((self.glyph, primitive)));
    }

    /// Stroke a polyline with round caps and joins after snapping it.
    fn path(&self, points: Vec<egui::Pos2>, stroke: Stroke, closed: bool) {
        if points.len() < 2 {
            return;
        }
        let points: Vec<egui::Pos2> = points
            .into_iter()
            .map(|point| self.grid.point(point))
            .collect();
        self.snapped_path(points, stroke, closed);
    }

    /// Stroke an already snapped polyline with round caps and joins.
    fn snapped_path(&self, points: Vec<egui::Pos2>, stroke: Stroke, closed: bool) {
        #[cfg(test)]
        self.record(GlyphPrimitive::Path {
            points: points.clone(),
            closed,
            width: stroke.width,
        });
        for index in 0..points.len() {
            let next = (index + 1) % points.len();
            if closed || index + 1 < points.len() {
                self.painter
                    .line_segment([points[index], points[next]], stroke);
            }
        }
        // Round caps and joins: epaint has no join style, so the disc at each
        // vertex is the join (and the endpoint cap).
        let radius = stroke.width * 0.5;
        #[cfg(test)]
        self.record(GlyphPrimitive::RoundJoin {
            points: points.clone(),
            radius,
        });
        for point in points {
            self.painter.circle_filled(point, radius, stroke.color);
        }
    }

    fn add(&self, shape: egui::Shape) {
        match shape {
            egui::Shape::Path(path) => {
                let fill = path.fill;
                let width = path.stroke.width;
                let stroke_color = match path.stroke.color {
                    egui::epaint::ColorMode::Solid(color) => Some(color),
                    egui::epaint::ColorMode::UV(_) => None,
                };
                let points: Vec<egui::Pos2> = path
                    .points
                    .into_iter()
                    .map(|point| self.grid.point(point))
                    .collect();
                if fill != Color32::TRANSPARENT && points.len() >= 3 {
                    #[cfg(test)]
                    self.record(GlyphPrimitive::FilledPath {
                        points: points.clone(),
                    });
                    self.painter.add(egui::Shape::convex_polygon(
                        points.clone(),
                        fill,
                        Stroke::NONE,
                    ));
                }
                if let Some(color) = stroke_color
                    && width > 0.0
                    && color.a() > 0
                {
                    self.snapped_path(points, Stroke::new(width, color), path.closed);
                }
            }
            egui::Shape::LineSegment { points, stroke } => {
                self.path(points.to_vec(), stroke, false);
            }
            other => {
                self.painter.add(other);
            }
        }
    }

    fn circle_stroke(&self, center: egui::Pos2, radius: f32, stroke: Stroke) {
        let center = self.grid.point(center);
        let radius = self.grid.length(radius);
        #[cfg(test)]
        self.record(GlyphPrimitive::Circle {
            center,
            radius,
            width: Some(stroke.width),
        });
        self.painter.circle_stroke(center, radius, stroke);
    }

    fn circle_filled(&self, center: egui::Pos2, radius: f32, color: Color32) {
        let center = self.grid.point(center);
        let radius = self.grid.length(radius);
        #[cfg(test)]
        self.record(GlyphPrimitive::Circle {
            center,
            radius,
            width: None,
        });
        self.painter.circle_filled(center, radius, color);
    }

    fn rect_stroke(
        &self,
        rect: egui::Rect,
        radius: impl Into<egui::CornerRadius>,
        stroke: impl Into<Stroke>,
        kind: egui::StrokeKind,
    ) {
        let rect = self.grid.rect(rect);
        let stroke = stroke.into();
        let corner = radius.into();
        let corner = egui::CornerRadius::same(self.grid.length(f32::from(corner.nw)).round() as u8);
        #[cfg(test)]
        self.record(GlyphPrimitive::Rect {
            rect,
            radius: corner.nw,
            width: Some(stroke.width),
        });
        self.painter.rect_stroke(rect, corner, stroke, kind);
    }

    fn rect_filled(&self, rect: egui::Rect, radius: impl Into<egui::CornerRadius>, color: Color32) {
        let rect = self.grid.rect(rect);
        let corner = radius.into();
        let corner = egui::CornerRadius::same(self.grid.length(f32::from(corner.nw)).round() as u8);
        #[cfg(test)]
        self.record(GlyphPrimitive::Rect {
            rect,
            radius: corner.nw,
            width: None,
        });
        self.painter.rect_filled(rect, corner, color);
    }

    fn text(
        &self,
        pos: egui::Pos2,
        anchor: egui::Align2,
        text: impl ToString,
        font_id: egui::FontId,
        color: Color32,
    ) {
        let pos = self.grid.point(pos);
        #[cfg(test)]
        self.record(GlyphPrimitive::Text { pos });
        self.painter.text(pos, anchor, text, font_id, color);
    }
}

/// Draw an [`Icon`] centered in `rect` with the design stroke weights.
///
/// Points snap to the 0.5 pt icon grid (DESIGN.md 7): at a 16 pt box every
/// coordinate lands on a half point, and a different glyph size keeps the same
/// half-point lattice relative to its centre.
pub fn icon(painter: &egui::Painter, rect: Rect, glyph: Icon, color: Color32) {
    let stroke = glyph_stroke(glyph, components::ICON_STROKE, color);
    let thin = glyph_stroke(glyph, components::ICON_DETAIL, color);
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let half = s * 0.5;
    let grid = components::ICON_GRID;
    let p = |x: f32, y: f32| {
        let snap = |value: f32, origin: f32| origin + (value * s / grid).round() * grid;
        pos2(snap(x, c.x), snap(y, c.y))
    };
    // Shadow the painter: every primitive below goes through the pen, which
    // snaps to the grid and applies round caps/joins.
    let painter = Pen::new(painter, glyph, c);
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
            let point = |r: f32, angle: f32| p(angle.cos() * r / s, angle.sin() * r / s);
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
                // 0.30 keeps the sharp outer points (a miter join reaches past
                // the stroke) inside the 16 pt box's 1 pt safe margin.
                let radius = if index % 2 == 0 { 0.30 } else { 0.16 };
                points.push(p(angle.cos() * radius, angle.sin() * radius));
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
            // The tail pulls the painted bounds down, so the bubble sits a
            // little above the box centre to stay optically centred.
            let r = Rect::from_center_size(p(0.0, -0.15), Vec2::new(half * 1.6, half * 1.15));
            painter.rect_stroke(r, 6.0, stroke, egui::StrokeKind::Inside);
            painter.add(egui::Shape::line(
                vec![p(-0.20, 0.35), p(-0.02, 0.13)],
                thin,
            ));
        }
        Icon::Sparkle => {
            let mut points = Vec::with_capacity(8);
            for index in 0..8 {
                let angle = std::f32::consts::PI * 2.0 * index as f32 / 8.0;
                // BUG-074: the sparkle matches the star's outer radius, so the
                // AI Assistant tile no longer looks larger than the rest.
                let radius = if index % 2 == 0 { 0.30 } else { 0.12 };
                points.push(p(angle.cos() * radius, angle.sin() * radius));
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
                // The rays stay inside the 16 pt box's 1 pt safe margin: the
                // old 0.60 outer radius painted 10.6 pt from the centre.
                let inner = 0.28;
                let outer = 0.38;
                painter.add(egui::Shape::line(
                    vec![
                        p(angle.cos() * inner, angle.sin() * inner),
                        p(angle.cos() * outer, angle.sin() * outer),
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
                glyph_stroke(glyph, components::ICON_CHECK, color),
            ));
        }
        Icon::ArrowLeft => {
            painter.add(egui::Shape::line(
                vec![p(0.11, -0.28), p(-0.25, 0.0), p(0.11, 0.28)],
                stroke,
            ));
            painter.add(egui::Shape::line(vec![p(-0.25, 0.0), p(0.27, 0.0)], thin));
        }
        Icon::ArrowRight => {
            painter.add(egui::Shape::line(
                vec![p(-0.11, -0.28), p(0.25, 0.0), p(-0.11, 0.28)],
                stroke,
            ));
            painter.add(egui::Shape::line(vec![p(-0.27, 0.0), p(0.25, 0.0)], thin));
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
            let radius = half * 0.70;
            let point = |r: f32, angle: f32| p(angle.cos() * r / s, angle.sin() * r / s);
            let mut points = Vec::with_capacity(25);
            for step in 0..=24 {
                let angle = start + direction * sweep * step as f32 / 24.0;
                points.push(point(radius, angle));
            }
            painter.add(egui::Shape::line(points, stroke));
            let tip_angle = start + direction * sweep;
            let tip = point(radius * 1.10, tip_angle);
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
                Rect::from_center_size(p(0.0, 0.13), Vec2::new(half * 1.16, half * 0.66)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.add(egui::Shape::line(
                vec![
                    p(-0.18, -0.15),
                    p(-0.18, -0.27),
                    p(0.18, -0.27),
                    p(0.18, -0.15),
                ],
                thin,
            ));
            painter.add(egui::Shape::line(
                vec![p(-0.02, -0.03), p(-0.02, 0.31)],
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
                glyph_stroke(glyph, components::ICON_CHECK_MIN, color),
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
            // Shorter and lighter than the zoom-out minus, so the two commands
            // never share one painted glyph (DESIGN.md 7, T-0583 audit).
            painter.add(egui::Shape::line(vec![p(-0.20, 0.0), p(0.20, 0.0)], thin));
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
                            c.x + angle.cos() * half * 0.74,
                            c.y + angle.sin() * half * 0.74,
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
        Icon::Ellipsis => {
            // Horizontal dots, the toolbar-overflow affordance, visibly
            // distinct from the vertical page menu's More glyph.
            for dx in [-0.22, 0.0, 0.22] {
                painter.circle_filled(p(dx, 0.0), half * 0.12, color);
            }
        }
        Icon::Lock => {
            let body = Rect::from_center_size(p(0.0, 0.04), Vec2::new(half * 1.0, half * 0.82));
            painter.rect_stroke(body, 3.0, stroke, egui::StrokeKind::Inside);
            let mut points = Vec::new();
            for step in 0..=16 {
                let angle = std::f32::consts::PI + step as f32 / 16.0 * std::f32::consts::PI;
                points.push(p(angle.cos() * 0.16, -0.02 + angle.sin() * 0.16));
            }
            painter.add(egui::Shape::line(points, thin));
            painter.circle_filled(p(0.0, 0.04), 1.4, color);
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

/// Fixed chrome sizes shared by the layout and the widgets (DESIGN.md 5.2).
///
/// Every region size the shell lays out comes from here; spacing between
/// regions comes from [`space`]. A new structural size is added to DESIGN.md
/// 5.2 and this module together, never as a literal in a shell file.
pub mod metrics {
    /// Title bar height.
    pub const TITLE_BAR: f32 = 46.0;
    /// One icon box for the rail, tool panel and both toolbar layouts
    /// (BUG-074: the AI Assistant tile used to look larger than the rest).
    pub const GLYPH: f32 = 16.0;
    /// Height of every text box, button and drop-down.
    pub const CONTROL: f32 = 32.0;
    /// Dense tool rows, chips and menu items.
    pub const COMPACT: f32 = 28.0;
    /// One tool row: icon, label and optional shortcut.
    pub const TOOL_ROW: f32 = 28.0;
    /// Title-bar document tab height.
    pub const TAB: f32 = 30.0;
    /// Find bar: one control with room above and below (`CONTROL` + 8 + 8).
    pub const FIND_BAR: f32 = CONTROL + 2.0 * super::space::S8;
    /// Command toolbar height.
    pub const TOOL_BAR: f32 = 56.0;
    /// Left icon rail width: one 56 pt item plus 8 pt on each side.
    pub const RAIL: f32 = 72.0;
    /// Rail item target, square.
    pub const RAIL_ITEM: f32 = 56.0;
    /// Pages panel width.
    pub const PAGES: f32 = 224.0;
    /// Tools panel width.
    pub const TOOLS: f32 = 224.0;
    /// Bottom document bar height.
    pub const STATUS_BAR: f32 = 44.0;
    /// Status message strip above the document bar.
    pub const STATUS_LINE: f32 = 24.0;
    /// Minimum canvas width before panels collapse.
    pub const MIN_CANVAS: f32 = 320.0;
    /// Product minimum window width, in points.
    pub const MIN_WINDOW_WIDTH: f32 = 800.0;
    /// Product minimum window height, in points.
    pub const MIN_WINDOW_HEIGHT: f32 = 400.0;
}

/// Corner radii from DESIGN.md 5.3, concentric by rule.
///
/// `r-full` is 999 in the contract; egui clamps a corner radius to half the
/// rectangle, so [`FULL`] is the largest `u8` and renders as a pill.
pub mod radii {
    /// Checkboxes, tiny chips, swatches.
    pub const R1: u8 = 3;
    /// Buttons, inputs, tabs, tool rows, thumbnails.
    pub const R2: u8 = 6;
    /// Cards, popovers, panels, floating pills.
    pub const R3: u8 = 8;
    /// Dialogs and large floating cards.
    pub const R4: u8 = 12;
    /// Badges and status pills only (999 in the contract; egui clamps).
    pub const FULL: u8 = u8::MAX;

    /// An egui corner radius from a token.
    #[must_use]
    pub fn corner(radius: u8) -> egui::CornerRadius {
        egui::CornerRadius::same(radius)
    }

    /// The radius of a surface nested inside `outer` with `padding` between
    /// them: `outer - padding`, clamped at [`R1`].
    #[must_use]
    pub fn inner(outer: u8, padding: f32) -> u8 {
        let inset = padding.round().max(0.0) as u8;
        outer.saturating_sub(inset).max(R1)
    }

    /// The radius of a ring painted `offset` outside a control of radius
    /// `control`: the same concentric rule read outwards.
    #[must_use]
    pub fn ring(control: u8, offset: f32) -> u8 {
        control.saturating_add(offset.round().max(0.0) as u8)
    }
}

/// Paint the restrained double-bezel rim on a raised accent mark.
///
/// A flat accent rectangle reads as printed; a 1 pt inner rim in the warm
/// inset-highlight token makes it read as a machined plate (the nested-surface
/// treatment from the design skills, adapted to a native desktop painter).
/// Paint-only: no layout or hit area changes, and the rim follows the
/// concentric rule inside `radius`.
pub fn bezel(painter: &egui::Painter, rect: Rect, radius: u8, highlight: egui::Color32) {
    painter.rect_stroke(
        rect.shrink(0.5),
        radii::corner(radii::inner(radius, 1.0)),
        Stroke::new(1.0_f32, highlight),
        egui::StrokeKind::Inside,
    );
}

/// The 4/8 spacing scale from DESIGN.md 5.1.
///
/// Every padding, gap and inset is one of these values. The shell's fixed
/// chrome sizes stay in [`metrics`]; this scale governs spacing.
pub mod space {
    /// Optical nudge only.
    pub const S2: f32 = 2.0;
    /// Text-to-icon alignment and tight stacks.
    pub const S4: f32 = 4.0;
    /// The default rhythm.
    pub const S8: f32 = 8.0;
    /// Panel padding.
    pub const S12: f32 = 12.0;
    /// Section gap and card padding.
    pub const S16: f32 = 16.0;
    /// Dialog padding.
    pub const S20: f32 = 20.0;
    /// Large section gap.
    pub const S24: f32 = 24.0;
    /// Hero grouping.
    pub const S32: f32 = 32.0;
    /// The widest gap.
    pub const S40: f32 = 40.0;

    /// Every token, in ascending order.
    pub const SCALE: [f32; 9] = [S2, S4, S8, S12, S16, S20, S24, S32, S40];

    /// Panel padding (DESIGN.md 5.1 standard uses).
    pub const PANEL_PADDING: f32 = S12;
    /// Gap between sections in a panel or card.
    pub const SECTION_GAP: f32 = S16;
    /// Padding inside a floating card.
    pub const CARD_PADDING: f32 = S16;
    /// Padding inside a dialog.
    pub const DIALOG_PADDING: f32 = S20;
    /// Horizontal inner padding of a control.
    pub const CONTROL_PADDING_X: f32 = S8;
    /// Vertical inner padding of a control.
    pub const CONTROL_PADDING_Y: f32 = S4;
    /// Inset of a row's content from the row edge.
    pub const ROW_INSET: f32 = S8;
    /// Gap between an icon and its label.
    pub const ICON_LABEL: f32 = S8;
    /// Gap between a label and its field.
    pub const LABEL_FIELD: f32 = S4;
    /// Gap between a field and its error text (DESIGN.md 5.1: the same 4 pt
    /// stack as label-to-field).
    pub const FIELD_ERROR: f32 = S4;
}

/// The shared component language from DESIGN.md section 6.
///
/// One place owns every component metric, radius, stroke, inset and type role,
/// so a button, a tab, a row, a pill, an input, a card, a dialog and a menu
/// cannot drift apart with one-off values. Shell widgets paint through these
/// helpers instead of repeating literals.
pub mod components {
    use super::typography::TypeRole;
    use super::{Palette, metrics, radii, space};

    /// Standard control height: buttons and inputs (6.2, 6.7).
    pub const CONTROL_HEIGHT: f32 = metrics::CONTROL;
    /// Compact control height: dense rows and chips (6.2).
    pub const COMPACT_HEIGHT: f32 = metrics::COMPACT;
    /// One glyph box everywhere (5.2, 7).
    pub const GLYPH: f32 = metrics::GLYPH;
    /// Primary icon outline stroke (7).
    pub const ICON_STROKE: f32 = 1.7;
    /// Secondary icon detail stroke (7).
    pub const ICON_DETAIL: f32 = 1.4;
    /// Short check-mark strokes may be heavier (7).
    pub const ICON_CHECK: f32 = 2.2;
    /// The lightest allowed check stroke (7).
    pub const ICON_CHECK_MIN: f32 = 2.0;
    /// The icon grid step in points (7).
    pub const ICON_GRID: f32 = 0.5;
    /// Safe margin inside the glyph box (7).
    pub const ICON_SAFE: f32 = 1.0;
    /// Radius of buttons, inputs, tabs, tool rows and thumbnails (5.3).
    pub const CONTROL_RADIUS: u8 = radii::R2;
    /// Focus ring stroke (6.13).
    pub const FOCUS_RING: f32 = 2.0;
    /// Focus ring offset inside the control (6.13).
    pub const FOCUS_OFFSET: f32 = 1.0;

    /// Title-bar document tab height (5.2, 6.3).
    pub const TAB_HEIGHT: f32 = metrics::TAB;
    /// Active-tab accent rule thickness (6.3).
    pub const TAB_RULE: f32 = 2.0;
    /// The close affordance glyph box on a tab (6.3).
    pub const TAB_CLOSE_GLYPH: f32 = GLYPH;
    /// Diameter of the modified-state dot after a tab label (6.3).
    pub const MODIFIED_DOT: f32 = 4.0;
    /// Gap between a tab label and its modified dot.
    pub const MODIFIED_DOT_GAP: f32 = 4.0;

    /// Gap between rail items (6.4).
    pub const RAIL_GAP: f32 = space::S4;
    /// One tool row / list row height (6.5).
    pub const ROW_HEIGHT: f32 = metrics::TOOL_ROW;
    /// Inset of row content from the row edge (6.5).
    pub const ROW_INSET: f32 = space::ROW_INSET;
    /// Row label role (6.5).
    pub const ROW_LABEL: TypeRole = TypeRole::Body;
    /// Row shortcut role, right-aligned in muted ink (6.5).
    pub const ROW_SHORTCUT: TypeRole = TypeRole::MonoData;

    /// Pill/badge radius is full (6.6).
    pub const PILL_RADIUS: u8 = radii::FULL;
    /// Pill label size (6.6).
    pub const PILL_LABEL: f32 = 10.5;
    /// Pill padding, horizontal by vertical (6.6).
    pub const PILL_PADDING: egui::Vec2 = egui::vec2(space::S8, space::S4);
    /// Minimum height of a standard pill: one caption line plus its padding.
    pub const PILL_HEIGHT: f32 = 22.0;
    /// Compact count badge height where it overlays a small icon (6.4).
    pub const BADGE_HEIGHT: f32 = 16.0;
    /// Compact badge horizontal padding.
    pub const BADGE_PADDING_X: f32 = space::S4;

    /// Input height (6.7).
    pub const INPUT_HEIGHT: f32 = metrics::CONTROL;
    /// Input radius (6.7).
    pub const INPUT_RADIUS: u8 = radii::R2;
    /// Input inner padding, horizontal by vertical (6.7).
    pub const INPUT_PADDING: egui::Vec2 =
        egui::vec2(space::CONTROL_PADDING_X, space::CONTROL_PADDING_Y);

    /// Card radius (6.8).
    pub const CARD_RADIUS: u8 = radii::R4;
    /// Card padding (6.8).
    pub const CARD_PADDING: f32 = space::CARD_PADDING;
    /// Dialog padding (6.8).
    pub const DIALOG_PADDING: f32 = space::DIALOG_PADDING;
    /// Dialog maximum width: `min(560, page - 32)` (6.8).
    pub const DIALOG_MAX_WIDTH: f32 = 560.0;

    /// Menu/popover radius (6.9).
    pub const MENU_RADIUS: u8 = radii::R3;
    /// Menu vertical padding (6.9).
    pub const MENU_PADDING_Y: f32 = space::S4;
    /// Menu item height (6.9).
    pub const MENU_ITEM_HEIGHT: f32 = metrics::COMPACT;
    /// Menu item horizontal inset (6.9).
    pub const MENU_ITEM_INSET: f32 = space::S8;

    /// Tooltip delay in seconds (10).
    pub const TOOLTIP_DELAY: f32 = 0.5;
    /// Tooltip type role (10).
    pub const TOOLTIP_ROLE: TypeRole = TypeRole::Caption;

    /// The tab corner: `r-2` on the top corners only (6.3).
    #[must_use]
    pub fn tab_corner() -> egui::CornerRadius {
        egui::CornerRadius {
            nw: radii::R2,
            ne: radii::R2,
            sw: 0,
            se: 0,
        }
    }

    /// A card frame: panel fill, `r-4`, a 1 pt border, the e3 shadow and 16 pt
    /// padding (6.8).
    pub fn card_frame(palette: &Palette) -> egui::Frame {
        egui::Frame::new()
            .fill(palette.panel)
            .stroke(egui::Stroke::new(1.0_f32, palette.border))
            .corner_radius(radii::corner(CARD_RADIUS))
            .shadow(super::elevation::shadow(
                super::elevation::Level::E3,
                palette,
            ))
            .inner_margin(egui::Margin::same(CARD_PADDING as i8))
    }

    /// The width a dialog may claim on a page: `min(560, page - 32)` (6.8).
    #[must_use]
    pub fn dialog_width(page_width: f32) -> f32 {
        (page_width - 2.0 * space::S16).clamp(0.0, DIALOG_MAX_WIDTH)
    }

    /// The shared focus-ring rectangle: 1 pt inside the control (6.13).
    #[must_use]
    pub fn focus_ring_rect(rect: egui::Rect) -> egui::Rect {
        rect.shrink(FOCUS_OFFSET)
    }

    /// The focus-ring radius for a control of `control` radius (6.13).
    #[must_use]
    pub fn focus_ring_radius(control: u8) -> u8 {
        radii::inner(control, FOCUS_OFFSET)
    }

    /// Paint the shared 2 pt focus ring inside `rect` (6.13).
    pub fn paint_focus_ring(
        painter: &egui::Painter,
        rect: egui::Rect,
        control: u8,
        color: egui::Color32,
    ) {
        painter.rect_stroke(
            focus_ring_rect(rect),
            radii::corner(focus_ring_radius(control)),
            egui::Stroke::new(FOCUS_RING, color),
            egui::StrokeKind::Inside,
        );
    }

    /// Tooltip text at the caption role (10).
    #[must_use]
    pub fn tooltip_text(ui: &egui::Ui, label: &str) -> egui::RichText {
        egui::RichText::new(label).font(TOOLTIP_ROLE.font_id_in(ui))
    }

    /// The three roles a pill or badge may carry (6.6).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum BadgeKind {
        /// Status and metadata: `surface` fill, muted label, `border` edge.
        Neutral,
        /// Counts: `accent` fill with on-accent mono numerals.
        Accent,
        /// A blocking count: soft accent fill with `danger` ink.
        Danger,
    }

    impl BadgeKind {
        /// Fill, label and edge for this role.
        #[must_use]
        pub fn colors(
            self,
            palette: &Palette,
        ) -> (egui::Color32, egui::Color32, Option<egui::Color32>) {
            match self {
                Self::Neutral => (palette.surface, palette.text_muted, Some(palette.border)),
                Self::Accent => (palette.accent, palette.on_accent(), None),
                Self::Danger => (palette.accent_soft, palette.danger, Some(palette.danger)),
            }
        }

        /// The label role: counts are mono, status text is caption (6.6).
        #[must_use]
        pub fn role(self) -> TypeRole {
            match self {
                Self::Neutral | Self::Danger => TypeRole::Caption,
                Self::Accent => TypeRole::MonoData,
            }
        }

        /// The label font: the role at the 10.5 pt pill size (6.6).
        #[must_use]
        pub fn font(self, ui: &egui::Ui) -> egui::FontId {
            self.role().font_id_sized_in(ui, PILL_LABEL)
        }
    }

    /// The size a standard pill needs for `label`.
    #[must_use]
    pub fn pill_size(ui: &egui::Ui, label: &str, kind: BadgeKind) -> egui::Vec2 {
        let font = kind.font(ui);
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font, egui::Color32::WHITE);
        egui::vec2(
            galley.size().x + 2.0 * PILL_PADDING.x,
            (galley.size().y + 2.0 * PILL_PADDING.y).max(PILL_HEIGHT),
        )
    }

    /// Paint a standard pill/badge centred in `rect` (6.6).
    ///
    /// Returns the pill rectangle, which is never smaller than the requested
    /// content and never taller than `rect`.
    pub fn paint_pill(
        ui: &egui::Ui,
        rect: egui::Rect,
        label: &str,
        kind: BadgeKind,
        palette: &Palette,
    ) -> egui::Rect {
        let size = pill_size(ui, label, kind);
        let rect = egui::Rect::from_center_size(rect.center(), size.min(rect.size()));
        let (fill, text, edge) = kind.colors(palette);
        ui.painter()
            .rect_filled(rect, radii::corner(PILL_RADIUS), fill);
        if let Some(edge) = edge {
            ui.painter().rect_stroke(
                rect,
                radii::corner(PILL_RADIUS),
                egui::Stroke::new(1.0_f32, edge),
                egui::StrokeKind::Inside,
            );
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            kind.font(ui),
            text,
        );
        rect
    }

    /// Paint the compact count badge whose top-right corner is `top_right`.
    ///
    /// The rail badge is this form: a 16 pt pill with mono numerals, the
    /// accepted mockup's size inside a 56 pt item (6.4). It uses `r-full`, the
    /// accent fill and on-accent ink like the standard badge, with a 4 pt
    /// horizontal inset so it clears the glyph in a narrow item.
    pub fn paint_badge(
        ui: &egui::Ui,
        top_right: egui::Pos2,
        label: &str,
        palette: &Palette,
    ) -> egui::Rect {
        let font = TypeRole::MonoData.font_id_sized_in(ui, 9.5);
        let galley =
            ui.painter()
                .layout_no_wrap(label.to_owned(), font.clone(), palette.on_accent());
        let width = (galley.size().x + 2.0 * BADGE_PADDING_X).max(BADGE_HEIGHT);
        let rect = egui::Rect::from_min_max(
            egui::pos2(top_right.x - width, top_right.y),
            egui::pos2(top_right.x, top_right.y + BADGE_HEIGHT),
        );
        ui.painter()
            .rect_filled(rect, radii::corner(PILL_RADIUS), palette.accent);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font,
            palette.on_accent(),
        );
        rect
    }

    /// Paint a horizontal edge fade over a scrolling strip (6.3).
    ///
    /// `toward_start` fades out to the left edge, otherwise to the right. The
    /// fade is `color` at the outer edge and transparent 24 pt inside, so the
    /// tab strip reads as continuing under the chrome instead of being cut.
    pub fn edge_fade(
        painter: &egui::Painter,
        rect: egui::Rect,
        toward_start: bool,
        color: egui::Color32,
    ) {
        let width = 24.0_f32.min(rect.width());
        if width <= 0.0 {
            return;
        }
        let clear = color.gamma_multiply(0.0);
        let (outer_x, inner_x) = if toward_start {
            (rect.left(), rect.left() + width)
        } else {
            (rect.right(), rect.right() - width)
        };
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(egui::pos2(outer_x, rect.top()), color);
        mesh.colored_vertex(egui::pos2(outer_x, rect.bottom()), color);
        mesh.colored_vertex(egui::pos2(inner_x, rect.bottom()), clear);
        mesh.colored_vertex(egui::pos2(inner_x, rect.top()), clear);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Motion tokens and the reduced-motion contract (DESIGN.md section 9).
///
/// Motion exists only to explain a state change. Every duration comes from
/// this module, nothing exceeds [`MAX`] (240 ms), and when reduced motion is
/// on every token collapses to [`INSTANT`]. Animations use egui's own
/// [`egui::Context::animate_bool_with_time`] /
/// [`egui::Context::animate_value_with_time`] state so paint properties are
/// interpolated across frames without hand-rolled per-frame state and without
/// triggering a relayout.
///
/// The operating system's animation preference is not exposed by egui or
/// eframe on this stack, so reduced motion is an in-app preference
/// ([`ShellPreferences::reduce_motion`](crate::ui::shell::preferences::ShellPreferences))
/// published here for the frame; that host limit is documented in
/// `docs/book/src/gui.md`.
pub mod motion {
    use egui::{Color32, Context, Id};

    /// No motion: the reduced-motion duration.
    pub const INSTANT: f32 = 0.0;
    /// Hover wash, press and focus ring, in seconds.
    pub const FAST: f32 = 0.090;
    /// Tab switch, dialog fade and tooltip fade, in seconds.
    pub const BASE: f32 = 0.140;
    /// Drawer/panel slide and toast slide, in seconds.
    pub const SLOW: f32 = 0.200;
    /// Modal scrim fade and card settle, in seconds.
    pub const OVERLAY: f32 = 0.240;
    /// The longest allowed animation (DESIGN.md 9.3 bans anything longer).
    pub const MAX: f32 = OVERLAY;

    /// One named duration token.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Token {
        /// Reduced-motion duration, 0.
        Instant,
        /// 90 ms.
        Fast,
        /// 140 ms.
        Base,
        /// 200 ms.
        Slow,
        /// 240 ms.
        Overlay,
    }

    impl Token {
        /// Every token, in ascending duration order.
        pub const ALL: [Self; 5] = [
            Self::Instant,
            Self::Fast,
            Self::Base,
            Self::Slow,
            Self::Overlay,
        ];

        /// The token's duration in seconds (DESIGN.md 9.1).
        #[must_use]
        pub fn seconds(self) -> f32 {
            match self {
                Self::Instant => INSTANT,
                Self::Fast => FAST,
                Self::Base => BASE,
                Self::Slow => SLOW,
                Self::Overlay => OVERLAY,
            }
        }

        /// Short name used in tests and evidence.
        #[must_use]
        pub fn label(self) -> &'static str {
            match self {
                Self::Instant => "m-instant",
                Self::Fast => "m-fast",
                Self::Base => "m-base",
                Self::Slow => "m-slow",
                Self::Overlay => "m-overlay",
            }
        }
    }

    /// The duration a token really uses, folding in reduced motion.
    ///
    /// Pure so the mapping is testable without an egui context.
    #[must_use]
    pub fn duration_for(token: Token, reduced: bool) -> f32 {
        if reduced { INSTANT } else { token.seconds() }
    }

    /// Id under which the frame's reduced-motion preference is stored.
    fn reduced_id() -> Id {
        Id::new("pdfxi.motion.reduced")
    }

    /// Publish the frame's reduced-motion preference for every widget helper.
    pub fn set_reduced(ctx: &Context, reduced: bool) {
        ctx.data_mut(|data| data.insert_temp(reduced_id(), reduced));
    }

    /// Whether reduced motion is on for this frame.
    ///
    /// Defaults to off, so a widget drawn outside the shell (a unit-test
    /// harness, a card) keeps the standard durations.
    #[must_use]
    pub fn reduced(ctx: &Context) -> bool {
        ctx.data(|data| data.get_temp(reduced_id()))
            .unwrap_or(false)
    }

    /// [`Token::seconds`] after the reduced-motion mapping.
    #[must_use]
    pub fn duration(ctx: &Context, token: Token) -> f32 {
        duration_for(token, reduced(ctx))
    }

    /// Animate a boolean state to `target` with the token's duration.
    ///
    /// Returns 0..1. egui keeps the value across frames; the first call for an
    /// id jumps to the target (egui's own contract), so callers that need an
    /// entrance animation keep calling it while the target is false too.
    pub fn animate(ctx: &Context, id: Id, target: bool, token: Token) -> f32 {
        ctx.animate_bool_with_time_and_easing(
            id,
            target,
            duration(ctx, token),
            egui::emath::easing::cubic_out,
        )
    }

    /// Animate a scalar value with the token's duration.
    pub fn animate_value(ctx: &Context, id: Id, target: f32, token: Token) -> f32 {
        ctx.animate_value_with_time(id, target, duration(ctx, token))
    }

    /// Animate an element in each time `shown` changes: that call starts at zero
    /// and later ones move toward one.
    ///
    /// Going back to an earlier value starts again too (BUG-190).
    ///
    /// egui's [`Context::animate_bool_with_time`] returns the target on its
    /// first call for an id, which makes a new element pop at its end state.
    /// This seeds the animation at zero (a zero-duration step to `false`)
    /// before starting it, so a tab switch really crossfades. Reduced motion
    /// still returns the target immediately.
    pub fn animate_in(ctx: &Context, id: Id, shown: Id, token: Token) -> f32 {
        let last = id.with("shown");
        if ctx.data(|data| data.get_temp::<Id>(last)) != Some(shown) {
            ctx.animate_bool_with_time_and_easing(id, false, 0.0, egui::emath::easing::cubic_out);
            ctx.data_mut(|data| data.insert_temp(last, shown));
        }
        animate(ctx, id, true, token)
    }

    /// Linear blend of two colours in sRGB space, including alpha.
    ///
    /// Used to paint a token transition (hover, press, focus) from the values
    /// returned by [`animate`]. `t` is clamped to 0..=1.
    #[must_use]
    pub fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
        let t = t.clamp(0.0, 1.0);
        let channel = |a: u8, b: u8| {
            (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Color32::from_rgba_unmultiplied(
            channel(from.r(), to.r()),
            channel(from.g(), to.g()),
            channel(from.b(), to.b()),
            channel(from.a(), to.a()),
        )
    }
}

/// Viewport classes and panel presentation from DESIGN.md 8.1.
///
/// Widths are egui points. The class decides whether a panel is docked (it
/// takes layout width) or a drawer (it floats over the canvas), so the canvas
/// never drops below [`metrics::MIN_CANVAS`] because chrome squeezed it.
pub mod viewport {
    use super::metrics;

    /// Below this width the shell is in its degenerate Compact class.
    pub const MINIMUM_WIDTH: f32 = metrics::MIN_WINDOW_WIDTH;
    /// Start of the Narrow class.
    pub const NARROW_WIDTH: f32 = 992.0;
    /// Start of the Standard class (full chrome).
    pub const STANDARD_WIDTH: f32 = 1280.0;
    /// Start of the Wide class.
    pub const WIDE_WIDTH: f32 = 1600.0;

    /// One responsive band from DESIGN.md 8.1.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ViewportClass {
        /// Below the product minimum: harness and degenerate sizes only.
        Compact,
        /// 800-991: rail plus canvas; panels are drawers.
        Minimum,
        /// 992-1279: one docked panel, the second a drawer.
        Narrow,
        /// 1280-1599: full chrome.
        Standard,
        /// 1600 and above: full chrome, canvas absorbs the extra width.
        Wide,
    }

    impl ViewportClass {
        /// The class for a window width in points.
        ///
        /// Non-finite and negative widths degrade to [`Self::Compact`] instead
        /// of producing a NaN threshold decision.
        #[must_use]
        pub fn from_width(width: f32) -> Self {
            let width = if width.is_finite() {
                width.max(0.0)
            } else {
                0.0
            };
            if width < MINIMUM_WIDTH {
                Self::Compact
            } else if width < NARROW_WIDTH {
                Self::Minimum
            } else if width < STANDARD_WIDTH {
                Self::Narrow
            } else if width < WIDE_WIDTH {
                Self::Standard
            } else {
                Self::Wide
            }
        }

        /// Short name used in tests and evidence.
        #[must_use]
        pub fn label(self) -> &'static str {
            match self {
                Self::Compact => "Compact",
                Self::Minimum => "Minimum",
                Self::Narrow => "Narrow",
                Self::Standard => "Standard",
                Self::Wide => "Wide",
            }
        }
    }

    /// How one panel is presented in a viewport class.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum PanelPlacement {
        /// Not drawn.
        Hidden,
        /// Takes layout width beside the canvas.
        Docked,
        /// Floats over the canvas as an overlay drawer.
        Drawer,
    }

    /// Presentation of both side panels for one viewport class.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PanelPresentation {
        /// Left pages/rail panel.
        pub pages: PanelPlacement,
        /// Right tools panel.
        pub tools: PanelPlacement,
    }

    /// Decide how the two side panels are presented at `width`.
    ///
    /// Compact and Minimum never dock a panel, so the canvas keeps the whole
    /// width beside the rail (DESIGN.md 8.1; this resolves the T-0572 tools
    /// clipping at 1200x768 physical). Narrow docks at most one panel: pages
    /// when it is open, otherwise tools; the other open panel becomes a
    /// drawer. Standard and Wide dock every open panel.
    #[must_use]
    pub fn panel_presentation(
        width: f32,
        pages_visible: bool,
        tools_open: bool,
    ) -> PanelPresentation {
        let requested = |visible: bool, open: PanelPlacement| {
            if visible {
                open
            } else {
                PanelPlacement::Hidden
            }
        };
        match ViewportClass::from_width(width) {
            ViewportClass::Compact | ViewportClass::Minimum => PanelPresentation {
                pages: requested(pages_visible, PanelPlacement::Drawer),
                tools: requested(tools_open, PanelPlacement::Drawer),
            },
            ViewportClass::Narrow => {
                if pages_visible {
                    PanelPresentation {
                        pages: PanelPlacement::Docked,
                        tools: requested(tools_open, PanelPlacement::Drawer),
                    }
                } else {
                    PanelPresentation {
                        pages: PanelPlacement::Hidden,
                        tools: requested(tools_open, PanelPlacement::Docked),
                    }
                }
            }
            ViewportClass::Standard | ViewportClass::Wide => PanelPresentation {
                pages: requested(pages_visible, PanelPlacement::Docked),
                tools: requested(tools_open, PanelPlacement::Docked),
            },
        }
    }

    /// Width a drawer may take beside the canvas.
    ///
    /// The panel's nominal width, shrunk only when the window itself is
    /// narrower than that (Compact harness sizes). A drawer floats over the
    /// canvas, so it does not reduce the canvas layout width; the panel body
    /// keeps its nominal width and its controls are never squeezed into a
    /// sliver.
    #[must_use]
    pub fn drawer_width(available: f32) -> f32 {
        drawer_width_for(available, metrics::PAGES)
    }

    /// [`drawer_width`] for a panel with its own nominal width (the AI
    /// Assistant panel is wider than the pages panel).
    #[must_use]
    pub fn drawer_width_for(available: f32, nominal: f32) -> f32 {
        let available = if available.is_finite() {
            available.max(0.0)
        } else {
            0.0
        };
        let nominal = if nominal.is_finite() {
            nominal.max(0.0)
        } else {
            0.0
        };
        nominal.min(available)
    }
}

/// Elevation levels from DESIGN.md 5.4.
///
/// e0 and e1 are flat (hairline or fill+edge, no shadow); e2 and e3 carry the
/// warm tinted shadow; e4 is e3 over the question scrim. Egui applies the
/// shadow through [`egui::Visuals::popup_shadow`] and
/// [`egui::Visuals::window_shadow`]; the shell never paints a generic black
/// shadow of its own.
pub mod elevation {
    use egui::epaint::Shadow;

    use super::Palette;

    /// One elevation step.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Level {
        /// Canvas, toolbar, rail, panels, status bar: hairline, no shadow.
        E0,
        /// Raised control: fill and edge, no shadow.
        E1,
        /// Popover, menu, tooltip: `0 4 16` warm shadow.
        E2,
        /// Floating card or dialog: `0 8 32` warm shadow.
        E3,
        /// Modal question: e3 plus the scrim.
        E4,
    }

    impl Level {
        /// The shadow for this level, or `None` when the level is flat.
        #[must_use]
        pub fn shadow(self, palette: &Palette) -> Option<Shadow> {
            match self {
                Self::E0 | Self::E1 => None,
                Self::E2 => Some(Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: palette.shadow,
                }),
                Self::E3 | Self::E4 => Some(Shadow {
                    offset: [0, 8],
                    blur: 32,
                    spread: 0,
                    color: palette.shadow_strong,
                }),
            }
        }
    }

    /// The shadow for a level, defaulting to none for the flat levels.
    #[must_use]
    pub fn shadow(level: Level, palette: &Palette) -> Shadow {
        level.shadow(palette).unwrap_or_default()
    }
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

    /// Every chrome metric is the DESIGN.md 5.2 target, and the derived ones
    /// stay on the spacing scale.
    #[test]
    fn chrome_metrics_match_the_design_contract() {
        assert_eq!(metrics::TITLE_BAR, 46.0);
        assert_eq!(metrics::TOOL_BAR, 56.0);
        assert_eq!(metrics::RAIL, 72.0);
        assert_eq!(metrics::RAIL_ITEM, 56.0);
        assert_eq!(
            metrics::RAIL,
            metrics::RAIL_ITEM + 2.0 * space::S8,
            "the 56 pt rail item sits in a 72 pt rail with 8 pt side padding"
        );
        assert_eq!(metrics::PAGES, 224.0);
        assert_eq!(metrics::TOOLS, 224.0);
        assert_eq!(metrics::STATUS_BAR, 44.0);
        assert_eq!(metrics::STATUS_LINE, 24.0);
        assert_eq!(metrics::CONTROL, 32.0);
        assert_eq!(metrics::COMPACT, 28.0);
        assert_eq!(metrics::TOOL_ROW, 28.0);
        assert_eq!(metrics::TAB, 30.0);
        assert_eq!(metrics::GLYPH, 16.0);
        assert_eq!(metrics::MIN_CANVAS, 320.0);
        assert_eq!(metrics::MIN_WINDOW_WIDTH, 800.0);
        assert_eq!(metrics::MIN_WINDOW_HEIGHT, 400.0);
        assert_eq!(metrics::FIND_BAR, metrics::CONTROL + 2.0 * space::S8);
    }

    /// The DESIGN.md 5.1 standard uses are named tokens on the scale, not
    /// ad-hoc literals.
    #[test]
    fn spacing_standard_uses_match_the_design_contract() {
        for (name, value, expected) in [
            ("panel padding", space::PANEL_PADDING, 12.0),
            ("section gap", space::SECTION_GAP, 16.0),
            ("card padding", space::CARD_PADDING, 16.0),
            ("dialog padding", space::DIALOG_PADDING, 20.0),
            ("control padding x", space::CONTROL_PADDING_X, 8.0),
            ("control padding y", space::CONTROL_PADDING_Y, 4.0),
            ("row inset", space::ROW_INSET, 8.0),
            ("icon to label", space::ICON_LABEL, 8.0),
            ("label to field", space::LABEL_FIELD, 4.0),
            ("field to error", space::FIELD_ERROR, 4.0),
        ] {
            assert_eq!(value, expected, "{name}");
            assert!(
                space::SCALE.contains(&value),
                "{name} {value} is not on the 4/8 scale"
            );
        }
    }

    /// DESIGN.md 9.1/9.3: the motion tokens are exactly the contract values,
    /// ordered, and no animation may exceed 240 ms.
    #[test]
    fn motion_tokens_match_the_design_contract() {
        use motion::Token;

        let expected = [
            (Token::Instant, 0.0, "m-instant"),
            (Token::Fast, 0.090, "m-fast"),
            (Token::Base, 0.140, "m-base"),
            (Token::Slow, 0.200, "m-slow"),
            (Token::Overlay, 0.240, "m-overlay"),
        ];
        assert_eq!(Token::ALL.len(), expected.len());
        for (index, (token, seconds, label)) in expected.into_iter().enumerate() {
            assert_eq!(Token::ALL[index], token, "{label} order");
            assert_eq!(token.seconds(), seconds, "{label} duration");
            assert_eq!(token.label(), label);
            assert!(
                token.seconds() <= motion::MAX,
                "{label} is longer than the 240 ms cap"
            );
        }
        assert_eq!(motion::MAX, 0.240);
    }

    /// DESIGN.md 9.4: reduced motion maps every token to m-instant, so the
    /// drawer, dialog and busy indicator have no duration to animate.
    #[test]
    fn reduced_motion_collapses_every_duration() {
        use motion::Token;

        for token in Token::ALL {
            assert_eq!(motion::duration_for(token, true), 0.0, "{token:?}");
            assert_eq!(motion::duration_for(token, false), token.seconds());
        }
    }

    /// The reduced-motion preference published for a frame is read back and an
    /// animation under it returns its target immediately, while a normal
    /// animation starts at zero.
    #[test]
    fn motion_animation_respects_reduced_motion() {
        use motion::Token;

        let ctx = egui::Context::default();
        assert!(!motion::reduced(&ctx), "reduced motion defaults to off");
        let id = egui::Id::new("motion-test");
        assert_eq!(motion::animate(&ctx, id, true, Token::Slow), 1.0);

        let reduced = egui::Context::default();
        motion::set_reduced(&reduced, true);
        assert!(motion::reduced(&reduced));
        assert_eq!(motion::duration(&reduced, Token::Overlay), 0.0);
        assert_eq!(motion::animate(&reduced, id, true, Token::Slow), 1.0);
        assert_eq!(motion::animate_value(&reduced, id, 8.0, Token::Slow), 8.0);
        assert_eq!(
            motion::animate_in(
                &reduced,
                egui::Id::new("reduced-fade"),
                egui::Id::new(1),
                Token::Base
            ),
            1.0
        );

        // A new element fades in from zero instead of popping at its end.
        let fresh = egui::Context::default();
        let fade = motion::animate_in(
            &fresh,
            egui::Id::new("fresh-fade"),
            egui::Id::new(1),
            Token::Base,
        );
        assert!(
            fade > 0.0 && fade < 1.0,
            "the first fade frame must be mid-animation, got {fade}"
        );
    }

    /// Colour mixing spans both endpoints and clamps outside 0..=1.
    #[test]
    fn motion_colour_mix_spans_the_endpoints() {
        use motion::mix;

        let from = Color32::from_rgb(10, 20, 30);
        let to = Color32::from_rgb(110, 220, 250);
        assert_eq!(mix(from, to, 0.0), from);
        assert_eq!(mix(from, to, 1.0), to);
        assert_eq!(mix(from, to, -5.0), from);
        assert_eq!(mix(from, to, 5.0), to);
        assert_eq!(mix(from, to, 0.5), Color32::from_rgb(60, 120, 140));
    }

    /// The DESIGN.md 8.1 thresholds: each class starts exactly at its width and
    /// a hostile width degrades instead of panicking.
    #[test]
    fn viewport_classes_cover_the_design_thresholds() {
        use viewport::{PanelPlacement, ViewportClass, panel_presentation};

        assert_eq!(ViewportClass::from_width(f32::NAN), ViewportClass::Compact);
        assert_eq!(ViewportClass::from_width(-40.0), ViewportClass::Compact);
        assert_eq!(ViewportClass::from_width(0.0), ViewportClass::Compact);
        assert_eq!(ViewportClass::from_width(799.9), ViewportClass::Compact);
        assert_eq!(ViewportClass::from_width(800.0), ViewportClass::Minimum);
        assert_eq!(ViewportClass::from_width(991.9), ViewportClass::Minimum);
        assert_eq!(ViewportClass::from_width(992.0), ViewportClass::Narrow);
        assert_eq!(ViewportClass::from_width(1279.9), ViewportClass::Narrow);
        assert_eq!(ViewportClass::from_width(1280.0), ViewportClass::Standard);
        assert_eq!(ViewportClass::from_width(1599.9), ViewportClass::Standard);
        assert_eq!(ViewportClass::from_width(1600.0), ViewportClass::Wide);

        // The 8.2 reference windows in logical points.
        assert_eq!(ViewportClass::from_width(1280.0), ViewportClass::Standard);
        assert_eq!(ViewportClass::from_width(800.0), ViewportClass::Minimum);
        assert_eq!(ViewportClass::from_width(533.0), ViewportClass::Compact);
        assert_eq!(ViewportClass::from_width(1024.0), ViewportClass::Narrow);

        // No panel docks where the class forbids it.
        let both = panel_presentation(800.0, true, true);
        assert_eq!(both.pages, PanelPlacement::Drawer);
        assert_eq!(both.tools, PanelPlacement::Drawer);
        let narrow = panel_presentation(1024.0, true, true);
        assert_eq!(narrow.pages, PanelPlacement::Docked);
        assert_eq!(narrow.tools, PanelPlacement::Drawer);
        let narrow_tools_only = panel_presentation(1024.0, false, true);
        assert_eq!(narrow_tools_only.tools, PanelPlacement::Docked);
        let full = panel_presentation(1280.0, true, true);
        assert_eq!(full.pages, PanelPlacement::Docked);
        assert_eq!(full.tools, PanelPlacement::Docked);
    }

    /// Across the whole shipped width range, the presentation never leaves the
    /// canvas below 320 points, and panels are docked only where allowed.
    #[test]
    fn panel_presentation_never_squeezes_the_canvas() {
        use viewport::{PanelPlacement, ViewportClass, panel_presentation};

        let docked = |placement: PanelPlacement, width: f32| {
            if placement == PanelPlacement::Docked {
                width
            } else {
                0.0
            }
        };
        for step in 0..=2000_u16 {
            let width = f32::from(step);
            let class = ViewportClass::from_width(width);
            for (pages_visible, tools_open) in
                [(false, false), (true, false), (false, true), (true, true)]
            {
                let presentation = panel_presentation(width, pages_visible, tools_open);
                assert_eq!(
                    presentation.pages == PanelPlacement::Hidden,
                    !pages_visible,
                    "{width}: pages visibility"
                );
                assert_eq!(
                    presentation.tools == PanelPlacement::Hidden,
                    !tools_open,
                    "{width}: tools visibility"
                );
                let docked_width = docked(presentation.pages, metrics::PAGES)
                    + docked(presentation.tools, metrics::TOOLS);
                match class {
                    ViewportClass::Compact | ViewportClass::Minimum => assert_eq!(
                        docked_width, 0.0,
                        "{width}: {class:?} must not dock a panel"
                    ),
                    ViewportClass::Narrow => assert!(
                        docked_width <= metrics::PAGES,
                        "{width}: Narrow docks at most one panel, got {docked_width}"
                    ),
                    ViewportClass::Standard | ViewportClass::Wide => {}
                }
                if width >= metrics::MIN_WINDOW_WIDTH {
                    let canvas = width - metrics::RAIL - docked_width;
                    assert!(
                        canvas >= metrics::MIN_CANVAS,
                        "{width}: canvas {canvas} below the 320 pt minimum"
                    );
                }
            }
        }
    }

    /// A drawer keeps its nominal width and never eats the canvas minimum on
    /// a shipped window.
    #[test]
    fn drawer_width_keeps_the_canvas_minimum() {
        for width in [533.0_f32, 800.0, 992.0, 1024.0, 1200.0, 1280.0, 1920.0] {
            let available = width - metrics::RAIL;
            let drawer = viewport::drawer_width(available);
            assert!(
                (0.0..=metrics::PAGES).contains(&drawer),
                "{width}: {drawer}"
            );
            assert_eq!(drawer, metrics::PAGES, "{width}: the nominal width is kept");
            if width >= metrics::MIN_WINDOW_WIDTH {
                assert!(
                    available - drawer >= metrics::MIN_CANVAS - 0.01,
                    "{width}: the drawer leaves {} pt of canvas",
                    available - drawer
                );
            }
        }
        assert_eq!(viewport::drawer_width(f32::NAN), 0.0);
        assert_eq!(viewport::drawer_width(100.0), 100.0);
        assert_eq!(viewport::drawer_width_for(500.0, 300.0), 300.0);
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
            // A checkbox whose corners reach its middle looks like a radio
            // button. The default widget radius is the button/input r-2; the
            // checkbox is painted by the shared choice row at r-1 (6.7), so this
            // pins the checkbox token against the 16 pt box, not the button.
            assert_eq!(style.spacing.icon_width, metrics::GLYPH);
            let corner = f32::from(radii::corner(radii::R1).nw);
            assert!(
                corner <= style.spacing.icon_width / 3.0,
                "checkbox corner {corner}"
            );
            let warning = contrast_ratio(style.visuals.warn_fg_color, palette.panel);
            assert!(warning >= 4.5, "warning text contrast is {warning}");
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
            // The DESIGN.md 3.6 disabled tokens are fixed neutral greys; measured
            // against the warm surfaces they are 1.13:1 (light) and 1.10:1
            // (dark) - a visible step, deliberately not an active-strength one.
            // The old 1.15 floor was calibrated to the pre-D-02 cool surfaces.
            assert!(
                fill_cue >= 1.10,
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

    /// A context with the shell typography installed and settled: egui binds a
    /// new font set at the start of the pass after `set_fonts`, so two passes
    /// are needed before the weight families resolve.
    fn settled_typography_context() -> egui::Context {
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                apply(ctx, ThemeMode::Light);
            });
        }
        assert!(
            typography::is_settled(&ctx),
            "the typography must be settled for this test"
        );
        ctx
    }

    /// D-01 follow-up: corrupt or truncated font bytes never reach the font
    /// loader. The runtime sfnt check rejects them, the default UI and mono
    /// families stay defined, and a real pass lays text out in both.
    #[test]
    fn corrupt_font_bytes_are_rejected_and_fall_back() {
        use egui::FontFamily;
        use typography::{TypeRole, face_is_accepted, face_is_valid};

        // (a) At least 13 bytes with a bad magic: only the tag guard rejects
        // these, so removing it turns the test red.
        assert!(!face_is_valid(b"NotAFontAtAll!!"), "bad magic");
        assert!(
            !face_is_valid(b"\x00\x02\x00\x00 not sfnt"),
            "bad version tag"
        );

        // (b) At least 13 bytes with a valid magic but no usable table
        // directory: only the directory check rejects these.
        assert!(
            !face_is_valid(b"\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00"),
            "valid magic, zero tables"
        );
        assert!(
            !face_is_valid(b"\x00\x01\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00"),
            "valid magic, a table count but no table records"
        );

        // (c) A complete directory whose records point outside the file.
        let mut out_of_range = vec![
            0x00, 0x01, 0x00, 0x00, // sfnt version
            0x00, 0x04, // numTables
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // search fields
        ];
        for tag in [b"head", b"hhea", b"maxp", b"cmap"] {
            out_of_range.extend_from_slice(tag);
            out_of_range.extend_from_slice(&0_u32.to_be_bytes()); // checksum
            out_of_range.extend_from_slice(&4096_u32.to_be_bytes()); // offset
            out_of_range.extend_from_slice(&16_u32.to_be_bytes()); // length
        }
        assert!(
            !face_is_valid(&out_of_range),
            "the table records point outside the file"
        );

        // A structurally valid directory behind a bad magic: only the tag
        // guard rejects it.
        let payload_start = 12 + 4 * 16;
        let mut bad_magic = vec![
            b'X', b'X', b'X', b'X', // not an sfnt version
            0x00, 0x04, // numTables
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        for tag in [b"head", b"hhea", b"maxp", b"cmap"] {
            bad_magic.extend_from_slice(tag);
            bad_magic.extend_from_slice(&0_u32.to_be_bytes());
            bad_magic.extend_from_slice(&(payload_start as u32).to_be_bytes());
            bad_magic.extend_from_slice(&16_u32.to_be_bytes());
        }
        bad_magic.resize(payload_start + 64, 0);
        assert!(
            !face_is_valid(&bad_magic),
            "a bad magic is rejected even with a valid directory"
        );

        // A valid directory whose records carry none of the required tables.
        let mut no_required = vec![
            0x00, 0x01, 0x00, 0x00, // sfnt version
            0x00, 0x04, // numTables
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        for _ in 0..4 {
            no_required.extend_from_slice(b"junk");
            no_required.extend_from_slice(&0_u32.to_be_bytes());
            no_required.extend_from_slice(&(payload_start as u32).to_be_bytes());
            no_required.extend_from_slice(&16_u32.to_be_bytes());
        }
        no_required.resize(payload_start + 64, 0);
        assert!(
            !face_is_valid(&no_required),
            "a face without head/hhea/maxp/cmap is rejected"
        );

        // The real embedded faces pass the same check through the actual
        // insertion path.
        for real in [
            &include_bytes!("../assets/fonts/Geist-Regular.ttf")[..],
            &include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")[..],
        ] {
            assert!(face_is_accepted(real), "the bundled faces are valid");
        }

        let definitions = typography::font_definitions();
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let faces = definitions
                .families
                .get(&family)
                .unwrap_or_else(|| panic!("{family:?} must stay defined"));
            assert!(!faces.is_empty(), "{family:?} must keep a usable face");
        }

        let ctx = egui::Context::default();
        ctx.set_fonts(definitions);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (text, role) in [
                    ("Shared review", TypeRole::BodyStrong),
                    ("0.0 MB of 10.0 GB", TypeRole::MonoData),
                ] {
                    let galley = ui.fonts_mut(|fonts| {
                        fonts.layout_no_wrap(text.to_owned(), role.font_id(), egui::Color32::WHITE)
                    });
                    assert!(
                        galley.size().x > 0.0,
                        "{role:?} must lay out {text:?} on the fallback families"
                    );
                }
            });
        });
    }

    /// BUG-148: a bundled font with a correct table list and a broken table
    /// panicked in the first frame. It is refused and the window still draws.
    #[test]
    fn a_damaged_bundled_font_falls_back_in_a_complete_frame() {
        use egui::{FontFamily, FontId};
        use typography::{
            MONO_MEDIUM_FAMILY, SANS_MEDIUM_FAMILY, SANS_SEMIBOLD_FAMILY, definitions_with,
            face_is_accepted,
        };

        let good: [&'static [u8]; 5] = [
            include_bytes!("../assets/fonts/Geist-Regular.ttf"),
            include_bytes!("../assets/fonts/Geist-Medium.ttf"),
            include_bytes!("../assets/fonts/Geist-SemiBold.ttf"),
            include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
            include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
        ];
        // `head`: no length, and a unit size of zero.
        let entry = |bytes: &[u8]| {
            (12..)
                .step_by(16)
                .find(|at| &bytes[*at..*at + 4] == b"head")
                .expect("head")
        };
        let no_length = |bytes: &[u8]| {
            let at = entry(bytes);
            let mut bytes = bytes.to_vec();
            bytes[at + 12..at + 16].fill(0);
            bytes
        };
        let no_units = |bytes: &[u8]| {
            let at = entry(bytes) + 8;
            let table = u32::from_be_bytes(bytes[at..at + 4].try_into().expect("four")) as usize;
            let mut bytes = bytes.to_vec();
            bytes[table + 18..table + 20].fill(0);
            bytes
        };
        let families = [
            FontFamily::Proportional,
            FontFamily::Name(SANS_MEDIUM_FAMILY.into()),
            FontFamily::Name(SANS_SEMIBOLD_FAMILY.into()),
            FontFamily::Monospace,
            FontFamily::Name(MONO_MEDIUM_FAMILY.into()),
        ];
        for index in 0..good.len() {
            for damaged in [no_length(good[index]), no_units(good[index])] {
                let damaged: &'static [u8] = damaged.leak();
                assert!(!face_is_accepted(damaged), "face {index} is refused");
                let mut faces = good;
                faces[index] = damaged;
                let ctx = egui::Context::default();
                ctx.set_fonts(definitions_with(faces));
                for _ in 0..2 {
                    let output = ctx.run(egui::RawInput::default(), |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            for family in &families {
                                let font = FontId::new(14.0, family.clone());
                                let text = egui::RichText::new("Open 12 files").font(font);
                                assert!(ui.label(text).rect.width() > 20.0, "{family:?}");
                            }
                        });
                    });
                    let shapes = ctx.tessellate(output.shapes, 1.5);
                    assert!(!shapes.is_empty(), "face {index}: the frame is drawn");
                }
            }
        }
    }

    /// D-01 follow-up: a real egui pass at 1.5 and 2.0 pixels per point
    /// resolves the roles through the actual font system, and the body floor
    /// is checked from laid-out metrics rather than by multiplying constants.
    #[test]
    fn dpi_pass_resolves_real_font_metrics_and_the_body_floor() {
        use egui::FontFamily;
        use typography::{SANS_SEMIBOLD_FAMILY, TypeRole};

        for pixels_per_point in [1.5_f32, 2.0] {
            let ctx = egui::Context::default();
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .expect("the root viewport")
                .native_pixels_per_point = Some(pixels_per_point);

            let mut observed = Vec::new();
            for pass in 0..3 {
                let mut seen = Vec::new();
                let _ = ctx.run(input.clone(), |ctx| {
                    apply(ctx, ThemeMode::Light);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        assert_eq!(ui.ctx().pixels_per_point(), pixels_per_point);
                        for role in [TypeRole::Body, TypeRole::MonoData, TypeRole::BodyStrong] {
                            let font = role.font_id_in(ui);
                            let galley = ui.fonts_mut(|fonts| {
                                fonts.layout_no_wrap(
                                    "Hg 0123".to_owned(),
                                    font.clone(),
                                    egui::Color32::WHITE,
                                )
                            });
                            let mono_widths = if role == TypeRole::MonoData {
                                let width = |digits: &str| {
                                    ui.fonts_mut(|fonts| {
                                        fonts
                                            .layout_no_wrap(
                                                digits.to_owned(),
                                                font.clone(),
                                                egui::Color32::WHITE,
                                            )
                                            .size()
                                            .x
                                    })
                                };
                                Some((width("0000"), width("1111")))
                            } else {
                                None
                            };
                            seen.push((role, font, galley.size().y, galley.size().x, mono_widths));
                        }
                    });
                });
                if pass == 2 {
                    observed = seen;
                }
            }
            assert_eq!(
                ctx.pixels_per_point(),
                pixels_per_point,
                "the pass kept the requested DPI"
            );
            for (role, font, height, width, mono_widths) in &observed {
                assert_eq!(font.size, role.size(), "{role:?} resolved size");
                assert!(
                    *height >= role.size(),
                    "{role:?} laid out only {height} points tall"
                );
                assert!(*width > 0.0, "{role:?} painted no width");
                // Galley sizes are in points; egui multiplies them by the
                // pixels-per-point when painting. The floor is 11 pt, so the
                // resolved laid-out height is what matters - multiplying both
                // sides by ppp would cancel it out.
                assert!(
                    *height >= 11.0,
                    "{role:?} laid out {height} points tall at {pixels_per_point}x, \
                     below the 11 pt floor"
                );
                if let Some((zero, one)) = *mono_widths {
                    assert!(
                        (zero - one).abs() < 0.01,
                        "the data face must use tabular figures: {zero} vs {one}"
                    );
                }
            }
            let families: Vec<(TypeRole, FontFamily)> = observed
                .iter()
                .map(|(role, font, ..)| (*role, font.family.clone()))
                .collect();
            assert_eq!(families[0], (TypeRole::Body, FontFamily::Proportional));
            assert_eq!(families[1], (TypeRole::MonoData, FontFamily::Monospace));
            assert_eq!(
                families[2],
                (
                    TypeRole::BodyStrong,
                    FontFamily::Name(SANS_SEMIBOLD_FAMILY.into())
                )
            );
        }
    }

    /// D-01 follow-up: egui's `strong` only changes colour, so the shared
    /// helper must select the SemiBold face and keep the role's size, leading
    /// and text.
    #[test]
    fn inline_emphasis_uses_the_semibold_face_at_the_role_size() {
        use egui::FontFamily;
        use typography::{SANS_SEMIBOLD_FAMILY, TypeRole, TypeWeight};

        let ctx = settled_typography_context();
        let mut observed = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for role in [TypeRole::Body, TypeRole::Caption, TypeRole::MonoData] {
                    let galley = egui::WidgetText::from(role.strong_in(ui, "Emphasised"))
                        .into_galley(
                            ui,
                            Some(egui::TextWrapMode::Extend),
                            f32::INFINITY,
                            egui::TextStyle::Body,
                        );
                    observed.push((
                        role,
                        galley.job.sections[0].format.clone(),
                        galley.job.text.clone(),
                    ));
                }
            });
        });
        assert_eq!(observed.len(), 3, "one pass captured every role");
        for (role, format, text) in observed {
            assert_eq!(text, "Emphasised", "{role:?} text must be unchanged");
            assert_eq!(format.font_id.size, role.size(), "{role:?} size");
            assert_eq!(
                format.line_height,
                Some(role.line_height()),
                "{role:?} leading"
            );
            let expected = if role.is_mono() {
                TypeWeight::SemiBold.mono_family()
            } else {
                FontFamily::Name(SANS_SEMIBOLD_FAMILY.into())
            };
            assert_eq!(format.font_id.family, expected, "{role:?} family");
        }
    }

    /// D-01 follow-up: a mixed-role line stays one label and keeps each run's
    /// font, so a sentence can carry a mono numeral with unchanged text.
    #[test]
    fn mixed_role_line_keeps_one_text_and_each_run_font() {
        use egui::FontFamily;
        use typography::{TypeRole, mixed_line_in};

        let ctx = settled_typography_context();
        let mut job = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                job = Some(mixed_line_in(
                    ui,
                    &[
                        (TypeRole::Caption, "Library storage · ".to_owned()),
                        (TypeRole::MonoData, "2.5 MB of 10.0 GB".to_owned()),
                    ],
                    egui::Color32::WHITE,
                ));
            });
        });
        let job = job.expect("one pass ran");
        assert_eq!(job.text, "Library storage · 2.5 MB of 10.0 GB");
        assert_eq!(job.sections.len(), 2, "one run per role");
        assert_eq!(
            job.sections[0].format.font_id.size,
            TypeRole::Caption.size()
        );
        assert_eq!(
            job.sections[1].format.font_id.size,
            TypeRole::MonoData.size()
        );
        assert_eq!(job.sections[1].format.font_id.family, FontFamily::Monospace);
        assert_eq!(
            job.sections[0].format.line_height,
            Some(TypeRole::Caption.line_height())
        );
        assert_eq!(
            job.sections[1].format.line_height,
            Some(TypeRole::MonoData.line_height())
        );
    }

    // ---- D-02: palette, accent and surface materiality -------------------

    /// Assert a contrast pair against a floor with a readable message.
    fn assert_contrast(first: Color32, second: Color32, floor: f64, label: &str) {
        let ratio = contrast_ratio(first, second);
        assert!(
            ratio >= floor,
            "{label}: {first:?} on {second:?} is {ratio:.2}:1, below {floor}:1"
        );
    }

    /// HSV saturation of a color, 0..=1.
    fn hsv_saturation(color: Color32) -> f64 {
        let max = f64::from(color.r().max(color.g()).max(color.b()));
        let min = f64::from(color.r().min(color.g()).min(color.b()));
        if max == 0.0 { 0.0 } else { (max - min) / max }
    }

    /// Hue in degrees, 0..360.
    fn hue(color: Color32) -> f64 {
        let (r, g, b) = (
            f64::from(color.r()),
            f64::from(color.g()),
            f64::from(color.b()),
        );
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        if delta == 0.0 {
            return 0.0;
        }
        let h = if max == r {
            60.0 * (((g - b) / delta) % 6.0)
        } else if max == g {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };
        (h + 360.0) % 360.0
    }

    /// D-02: the light shell palette is exactly DESIGN.md 3.2, token by token.
    #[test]
    fn light_palette_matches_the_design_contract() {
        let p = Palette::light();
        for (name, actual, expected) in [
            ("app_bg", p.app_bg, Color32::from_rgb(0xf3, 0xf0, 0xec)),
            ("panel", p.panel, Color32::from_rgb(0xfb, 0xfa, 0xf8)),
            ("surface", p.surface, Color32::from_rgb(0xf0, 0xed, 0xe8)),
            (
                "surface_hover",
                p.surface_hover,
                Color32::from_rgb(0xe7, 0xe2, 0xdb),
            ),
            ("canvas", p.canvas, Color32::from_rgb(0xed, 0xe9, 0xe3)),
            ("border", p.border, Color32::from_rgb(0xdd, 0xd7, 0xcf)),
            ("divider", p.divider, Color32::from_rgb(0xe8, 0xe3, 0xdc)),
            ("field", p.field, Color32::from_rgb(0xff, 0xfd, 0xfb)),
            (
                "control_border",
                p.control_border,
                Color32::from_rgb(0x83, 0x7c, 0x74),
            ),
            ("text", p.text, Color32::from_rgb(0x20, 0x1c, 0x18)),
            (
                "text_muted",
                p.text_muted,
                Color32::from_rgb(0x66, 0x5f, 0x57),
            ),
            ("accent", p.accent, Color32::from_rgb(0xc2, 0x40, 0x2f)),
            ("danger", p.danger, Color32::from_rgb(0x9f, 0x1d, 0x1d)),
            (
                "accent_soft",
                p.accent_soft,
                Color32::from_rgb(0xf7, 0xe4, 0xe0),
            ),
            (
                "accent_border",
                p.accent_border,
                Color32::from_rgb(0xe9, 0xbd, 0xb3),
            ),
        ] {
            assert_eq!(actual, expected, "light {name}");
        }
        assert_eq!(p.on_accent(), Color32::WHITE, "light on-accent");
    }

    /// D-02: the dark shell palette is exactly DESIGN.md 3.3 - warm charcoal,
    /// never blue-black.
    #[test]
    fn dark_palette_matches_the_design_contract() {
        let p = Palette::dark();
        for (name, actual, expected) in [
            ("app_bg", p.app_bg, Color32::from_rgb(0x16, 0x13, 0x10)),
            ("panel", p.panel, Color32::from_rgb(0x1e, 0x1a, 0x16)),
            ("surface", p.surface, Color32::from_rgb(0x27, 0x22, 0x1d)),
            (
                "surface_hover",
                p.surface_hover,
                Color32::from_rgb(0x33, 0x2d, 0x26),
            ),
            ("canvas", p.canvas, Color32::from_rgb(0x10, 0x0e, 0x0c)),
            ("border", p.border, Color32::from_rgb(0x3b, 0x34, 0x2c)),
            ("divider", p.divider, Color32::from_rgb(0x2c, 0x26, 0x20)),
            ("field", p.field, Color32::from_rgb(0x17, 0x13, 0x0f)),
            (
                "control_border",
                p.control_border,
                Color32::from_rgb(0x8a, 0x81, 0x78),
            ),
            ("text", p.text, Color32::from_rgb(0xf2, 0xed, 0xe7)),
            (
                "text_muted",
                p.text_muted,
                Color32::from_rgb(0xa6, 0x9c, 0x91),
            ),
            ("accent", p.accent, Color32::from_rgb(0xd4, 0x60, 0x4f)),
            ("danger", p.danger, Color32::from_rgb(0xff, 0x9b, 0x90)),
            (
                "accent_soft",
                p.accent_soft,
                Color32::from_rgb(0x3a, 0x22, 0x1c),
            ),
            (
                "accent_border",
                p.accent_border,
                Color32::from_rgb(0x5c, 0x33, 0x2a),
            ),
        ] {
            assert_eq!(actual, expected, "dark {name}");
        }
        assert_eq!(
            p.on_accent(),
            Color32::from_rgb(0x16, 0x13, 0x10),
            "dark on-accent"
        );
    }

    /// D-02: the title bar and the shared selection are the body palette of
    /// their mode (DESIGN.md 3.4 and 3.6), so the dark title bar can never be
    /// cool blue-grey again.
    #[test]
    fn title_bar_and_selection_share_the_body_palette() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let body = Palette::for_mode(mode);
            let title = TitlePalette::for_mode(mode);
            assert_eq!(title.background, body.app_bg, "{mode:?}: title background");
            assert_eq!(title.surface, body.panel, "{mode:?}: title surface");
            assert_eq!(title.hover, body.surface_hover, "{mode:?}: title hover");
            assert_eq!(title.border, body.border, "{mode:?}: title border");
            assert_eq!(title.text, body.text, "{mode:?}: title text");
            assert_eq!(title.text_muted, body.text_muted, "{mode:?}: title muted");
            assert_eq!(title.accent, body.accent, "{mode:?}: title accent");
            assert_eq!(title.accent_soft, body.accent_soft, "{mode:?}: title soft");
            assert_eq!(title.inset_highlight, body.inset_highlight);
            assert_eq!(title.mode(), mode, "{mode:?}: title mode");
            assert_eq!(title.on_accent(), body.on_accent(), "{mode:?}: on-accent");

            let selection = body.selection();
            assert_eq!(selection.fill, body.accent_soft, "{mode:?}: selection fill");
            assert_eq!(selection.border, body.accent, "{mode:?}: selection outline");
            assert_eq!(selection.text, body.text, "{mode:?}: selection label");
            assert_eq!(title.selection(), selection, "{mode:?}: shared selection");
        }
    }

    /// D-02: one warm neutral family per mode. Every opaque shell token keeps
    /// red >= green >= blue (the trace of red/amber in the grey), and no text
    /// token is pure black or pure white.
    #[test]
    fn palette_neutrals_are_one_warm_family_per_mode() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_mode(mode);
            for (name, color) in [
                ("app_bg", p.app_bg),
                ("panel", p.panel),
                ("surface", p.surface),
                ("surface_hover", p.surface_hover),
                ("canvas", p.canvas),
                ("border", p.border),
                ("divider", p.divider),
                ("field", p.field),
                ("control_border", p.control_border),
                ("text", p.text),
                ("text_muted", p.text_muted),
                ("accent", p.accent),
                ("accent_hover", p.accent_hover),
                ("accent_active", p.accent_active),
                ("danger", p.danger),
                ("accent_soft", p.accent_soft),
                ("accent_border", p.accent_border),
            ] {
                assert!(
                    color.r() >= color.g() && color.g() >= color.b(),
                    "{mode:?} {name} {color:?} is not warm (r >= g >= b)"
                );
                assert_ne!(color, Color32::WHITE, "{mode:?} {name} is pure white");
                assert_ne!(color, Color32::BLACK, "{mode:?} {name} is pure black");
            }
            // The title bar belongs to the same family: its background is the
            // body app background, never a second cool surface.
            let title = TitlePalette::for_mode(mode);
            for (name, color) in [
                ("background", title.background),
                ("surface", title.surface),
                ("hover", title.hover),
                ("border", title.border),
            ] {
                assert!(
                    color.r() >= color.g() && color.g() >= color.b(),
                    "{mode:?} title {name} {color:?} is not warm"
                );
            }
        }
    }

    /// D-02: the accent is one crimson hue, under the 80% saturation limit,
    /// with explicit hover and pressed shades. The label stays readable on
    /// every state, including dark pressed #cd5a4b on #161310.
    #[test]
    fn accent_states_stay_readable_and_within_saturation() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_mode(mode);
            for (name, shade) in [
                ("accent", p.accent),
                ("accent_hover", p.accent_hover),
                ("accent_active", p.accent_active),
            ] {
                assert!(
                    hsv_saturation(shade) < 0.80,
                    "{mode:?} {name} saturation {:.3} must stay below 80%",
                    hsv_saturation(shade)
                );
                let h = hue(shade);
                assert!(
                    h < 20.0 || h > 340.0,
                    "{mode:?} {name} hue {h:.1} is not the crimson family"
                );
                assert_contrast(
                    p.on_accent(),
                    shade,
                    4.5,
                    &format!("{mode:?} on-accent over {name}"),
                );
            }
            // The shades are a real state ladder: pressed is the deepest
            // shade, and neither state reuses the idle fill.
            let lum = relative_luminance;
            assert!(
                lum(p.accent_active) < lum(p.accent_hover),
                "{mode:?}: pressed must be deeper than hover"
            );
            assert_ne!(p.accent_hover, p.accent, "{mode:?}: hover is not idle");
            assert_ne!(p.accent_active, p.accent, "{mode:?}: pressed is not idle");
        }
        // The exact number the task contract names: dark pressed on-accent.
        let dark = Palette::dark();
        assert_contrast(
            dark.on_accent(),
            dark.accent_active,
            4.5,
            "dark pressed on-accent #161310 on #cd5a4b",
        );
    }

    /// D-02: every row of the DESIGN.md 3.7 contrast contract, on both themes.
    #[test]
    fn the_contrast_contract_holds_for_every_pairing() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_mode(mode);
            let surfaces = [
                ("panel", p.panel),
                ("surface", p.surface),
                ("canvas", p.canvas),
                ("selection", p.accent_soft),
                ("hover", p.surface_hover),
                ("app background", p.app_bg),
            ];
            for (name, surface) in surfaces {
                assert_contrast(
                    p.text,
                    surface,
                    7.0,
                    &format!("{mode:?} primary text on {name}"),
                );
                assert_contrast(
                    p.text_muted,
                    surface,
                    4.5,
                    &format!("{mode:?} secondary text on {name}"),
                );
            }
            for (name, behind) in [
                ("panel", p.panel),
                ("field", p.field),
                ("checkbox fill", p.surface),
            ] {
                assert_contrast(
                    p.control_border,
                    behind,
                    3.0,
                    &format!("{mode:?} control edge on {name}"),
                );
            }
            // Anti-aliasing margin on the checkbox fill.
            assert_contrast(
                p.control_border,
                p.surface,
                3.5,
                &format!("{mode:?} checkbox edge with margin"),
            );
            assert_contrast(p.accent, p.panel, 3.0, &format!("{mode:?} accent on panel"));
            assert_contrast(p.danger, p.panel, 4.5, &format!("{mode:?} danger on panel"));
            assert_contrast(
                p.text,
                p.accent_soft,
                7.0,
                &format!("{mode:?} selection label"),
            );
            assert_contrast(
                p.accent,
                p.accent_soft,
                3.0,
                &format!("{mode:?} selection outline"),
            );
            // Button label on every state fill, including disabled.
            for kind in [ButtonKind::Main, ButtonKind::Normal, ButtonKind::Danger] {
                let style = p.button_style(kind);
                for state in [
                    ButtonInteraction::Idle,
                    ButtonInteraction::Hovered,
                    ButtonInteraction::Pressed,
                    ButtonInteraction::Disabled,
                ] {
                    let colors = style.state(state);
                    assert_contrast(
                        colors.text,
                        colors.fill,
                        4.5,
                        &format!("{mode:?} {kind:?} {state:?} label"),
                    );
                }
            }
            // Focus ring on the adjacent fills, including the accent fill.
            for (name, behind) in [
                ("accent", p.accent),
                ("panel", p.panel),
                ("surface", p.surface),
                ("canvas", p.canvas),
                ("field", p.field),
            ] {
                assert_contrast(
                    p.text,
                    behind,
                    3.0,
                    &format!("{mode:?} focus ring on {name}"),
                );
            }
            assert_contrast(
                p.disabled_text(),
                p.disabled_fill(),
                4.5,
                &format!("{mode:?} disabled label"),
            );
        }
    }

    /// D-02: the paper token set is independent of the shell and exactly
    /// DESIGN.md 3.5, with its own ink/highlight contrast.
    #[test]
    fn paper_palette_is_independent_and_matches_the_contract() {
        for (mode, expected) in [
            (
                ThemeMode::Light,
                [
                    (0xff, 0xff, 0xff),
                    (0x24, 0x1f, 0x1c),
                    (0x6f, 0x68, 0x62),
                    (0xe4, 0xdd, 0xd6),
                    (0xfb, 0xe3, 0xdf),
                    (0xc8, 0x34, 0x2b),
                    (0xc9, 0x2f, 0x27),
                    (0xf0, 0x8a, 0x7c),
                    (0xff, 0xff, 0xff),
                    (0xea, 0xdf, 0xd7),
                ],
            ),
            (
                ThemeMode::Dark,
                [
                    (0x1c, 0x1b, 0x18),
                    (0xf5, 0xf2, 0xee),
                    (0xa8, 0xa2, 0x9b),
                    (0x33, 0x30, 0x2b),
                    (0x4a, 0x20, 0x24),
                    (0xff, 0x5c, 0x5c),
                    (0xb8, 0x24, 0x2a),
                    (0x5e, 0x12, 0x18),
                    (0x26, 0x23, 0x21),
                    (0x36, 0x30, 0x28),
                ],
            ),
        ] {
            let paper = PaperPalette::for_mode(mode);
            let shell = Palette::for_mode(mode);
            let fields = [
                ("paper", paper.paper),
                ("ink", paper.ink),
                ("muted", paper.muted),
                ("rule", paper.rule),
                ("highlight", paper.highlight),
                ("accent", paper.accent),
                ("cover_top", paper.cover_top),
                ("cover_bottom", paper.cover_bottom),
                ("card", paper.card),
                ("card_border", paper.card_border),
            ];
            for ((name, actual), (r, g, b)) in fields.into_iter().zip(expected) {
                assert_eq!(actual, Color32::from_rgb(r, g, b), "{mode:?} paper {name}");
            }
            // Independent: the page alone decides its paper, and the shell
            // canvas is never a paper value (DESIGN.md 3.5).
            assert_ne!(paper.paper, shell.canvas, "{mode:?}: paper is not canvas");
            assert_ne!(paper.ink, shell.text, "{mode:?}: ink is not shell text");
            assert_ne!(
                paper.accent, shell.accent,
                "{mode:?}: paper accent is not the shell accent"
            );
            assert_contrast(paper.ink, paper.paper, 12.0, &format!("{mode:?} paper ink"));
            assert_contrast(
                paper.muted,
                paper.paper,
                4.5,
                &format!("{mode:?} paper muted"),
            );
            assert_contrast(
                paper.accent,
                paper.paper,
                3.0,
                &format!("{mode:?} paper accent"),
            );
            assert_contrast(
                paper.ink,
                paper.highlight,
                12.0,
                &format!("{mode:?} ink on the highlight"),
            );
        }
    }

    /// D-02: the radii are DESIGN.md 5.3 and a nested surface follows the
    /// concentric rule (inner = outer - padding, clamped at r-1).
    #[test]
    fn radii_follow_the_concentric_rule() {
        assert_eq!([radii::R1, radii::R2, radii::R3, radii::R4], [3, 6, 8, 12]);
        assert_eq!(radii::inner(radii::R4, 4.0), radii::R3);
        assert_eq!(radii::inner(radii::R3, 2.0), radii::R2);
        assert_eq!(radii::inner(radii::R2, 0.0), radii::R2);
        assert_eq!(radii::inner(radii::R2, 8.0), radii::R1, "clamped at r-1");
        assert_eq!(radii::ring(radii::R2, 2.0), radii::R3);
        assert_eq!(radii::ring(radii::R2, 1.5), radii::R3);
        assert_eq!(radii::corner(radii::R2).nw, radii::R2);
        // The full pill is larger than any real control radius.
        assert!(radii::FULL as u16 > u16::from(radii::R4));
    }

    /// D-02: the spacing scale is the 4/8-based DESIGN.md 5.1 set, and the
    /// documented standard uses are all members of it.
    #[test]
    fn spacing_scale_is_four_and_eight_based() {
        assert_eq!(
            space::SCALE,
            [2.0, 4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 40.0]
        );
        for pair in space::SCALE.windows(2) {
            assert!(pair[1] > pair[0], "the scale ascends: {pair:?}");
        }
        for value in space::SCALE {
            assert!(
                value == space::S2 || (value as u32).is_multiple_of(4),
                "{value} is neither the 2 pt optical nudge nor a multiple of 4"
            );
        }
        for use_value in [
            space::S12, // panel padding
            space::S16, // section gap, card padding
            space::S20, // dialog padding
            space::S8,  // row inset, icon-to-label
            space::S4,  // label-to-field, field-to-error, control inner y
        ] {
            assert!(
                space::SCALE.contains(&use_value),
                "{use_value} is not on the scale"
            );
        }
    }

    /// D-02: e0/e1 are flat; e2 and e3 carry the warm tinted shadow at the
    /// DESIGN.md 5.4 offsets instead of a generic black.
    #[test]
    fn elevation_levels_carry_the_warm_tinted_shadow() {
        use elevation::Level;
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_mode(mode);
            assert_eq!(Level::E0.shadow(&p), None, "{mode:?}: e0 is flat");
            assert_eq!(Level::E1.shadow(&p), None, "{mode:?}: e1 is flat");
            let e2 = Level::E2.shadow(&p).expect("e2 shadow");
            assert_eq!(e2.offset, [0, 4], "{mode:?}: e2 offset");
            assert_eq!(e2.blur, 16, "{mode:?}: e2 blur");
            assert_eq!(e2.color, p.shadow, "{mode:?}: e2 uses the warm shadow");
            let e3 = Level::E3.shadow(&p).expect("e3 shadow");
            assert_eq!(e3.offset, [0, 8], "{mode:?}: e3 offset");
            assert_eq!(e3.blur, 32, "{mode:?}: e3 blur");
            assert_eq!(e3.color, p.shadow_strong);
            assert_eq!(Level::E4.shadow(&p), Some(e3), "{mode:?}: e4 is e3");
            for shadow in [e2, e3] {
                assert!(
                    shadow.color.r() >= shadow.color.g() && shadow.color.g() >= shadow.color.b(),
                    "{mode:?}: the shadow is warm-tinted: {:?}",
                    shadow.color
                );
            }
            // The canvas is recessed below the panel in both modes.
            assert!(
                relative_luminance(p.canvas) < relative_luminance(p.panel),
                "{mode:?}: the canvas sits below the panel"
            );
        }
    }

    /// D-02: `apply` installs the materiality tokens on the egui style - radii,
    /// warm window/popup shadows and the danger error colour.
    #[test]
    fn apply_installs_the_materiality_tokens() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let ctx = egui::Context::default();
            apply(&ctx, mode);
            let style = ctx.style();
            let visuals = &style.visuals;
            let palette = Palette::for_mode(mode);
            assert_eq!(visuals.window_corner_radius.nw, radii::R4, "{mode:?}");
            assert_eq!(visuals.menu_corner_radius.nw, radii::R3, "{mode:?}");
            assert_eq!(visuals.window_shadow.offset, [0, 8], "{mode:?}");
            assert_eq!(visuals.popup_shadow.offset, [0, 4], "{mode:?}");
            assert_eq!(visuals.window_shadow.color, palette.shadow_strong);
            assert_eq!(visuals.popup_shadow.color, palette.shadow);
            assert_eq!(
                visuals.error_fg_color, palette.danger,
                "{mode:?}: error text is the danger token"
            );
            assert_eq!(visuals.widgets.inactive.corner_radius.nw, radii::R2);
            assert_eq!(visuals.widgets.hovered.corner_radius.nw, radii::R2);
            assert_eq!(visuals.widgets.active.corner_radius.nw, radii::R2);
            assert_eq!(visuals.panel_fill, palette.panel);
            assert_eq!(visuals.selection.bg_fill, palette.accent_soft);
            assert_eq!(visuals.selection.stroke.color, palette.accent);
            // D-05: one 16 pt glyph box, the 500 ms tooltip delay, and the
            // shared menu/control radii are installed on the live style.
            assert_eq!(style.spacing.icon_width, components::GLYPH, "{mode:?}");
            assert_eq!(style.spacing.icon_spacing, space::ICON_LABEL, "{mode:?}");
            assert_eq!(
                style.interaction.tooltip_delay,
                components::TOOLTIP_DELAY,
                "{mode:?}: tooltip delay is the 500 ms contract"
            );
            assert_eq!(style.visuals.menu_corner_radius.nw, components::MENU_RADIUS);
            assert_eq!(
                style.visuals.widgets.inactive.corner_radius.nw,
                components::CONTROL_RADIUS
            );
            assert_eq!(style.spacing.combo_width, 120.0, "{mode:?}");
            assert_eq!(style.spacing.menu_spacing, space::S4, "{mode:?}");
            assert_eq!(style.spacing.menu_margin, egui::Margin::same(8), "{mode:?}");
            assert_eq!(style.spacing.icon_width_inner, 10.0, "{mode:?}");
        }
    }

    /// D-05 (DESIGN.md 6.6): a standard pill is one 10.5 pt label plus 4x8
    /// padding with a full radius; the three roles carry their documented
    /// colours, and the compact badge is the 16 pt rail form.
    #[test]
    fn pill_and_badge_follow_the_component_geometry() {
        use components::BadgeKind;
        let palette = Palette::light();
        // The roles: neutral surface/muted/border, accent fill/on-accent,
        // danger ink on the soft accent with a danger edge.
        for (kind, expected) in [
            (
                BadgeKind::Neutral,
                (palette.surface, palette.text_muted, Some(palette.border)),
            ),
            (
                BadgeKind::Accent,
                (palette.accent, palette.on_accent(), None),
            ),
            (
                BadgeKind::Danger,
                (palette.accent_soft, palette.danger, Some(palette.danger)),
            ),
        ] {
            assert_eq!(kind.colors(&palette), expected, "{kind:?} colours");
        }
        assert_eq!(BadgeKind::Neutral.role(), typography::TypeRole::Caption);
        assert_eq!(BadgeKind::Danger.role(), typography::TypeRole::Caption);
        assert_eq!(BadgeKind::Accent.role(), typography::TypeRole::MonoData);
        assert!(BadgeKind::Accent.role().is_mono(), "counts are mono (6.6)");
        // Danger ink clears the 4.5:1 text floor on its fill.
        assert!(contrast_ratio(palette.danger, palette.accent_soft) >= 4.5);

        let ctx = egui::Context::default();
        let mut measured = Vec::new();
        let mut badge = None;
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (label, kind) in [
                    ("Status", BadgeKind::Neutral),
                    ("12", BadgeKind::Accent),
                    ("3", BadgeKind::Danger),
                ] {
                    // Every role's label is exactly the 10.5 pt contract size.
                    assert_eq!(kind.font(ui).size, components::PILL_LABEL, "{kind:?}");
                    measured.push((kind, components::pill_size(ui, label, kind)));
                    let slot = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(120.0, 40.0));
                    let pill = components::paint_pill(ui, slot, label, kind, &palette);
                    assert_eq!(
                        pill,
                        egui::Rect::from_center_size(slot.center(), pill.size())
                    );
                }
                badge = Some(components::paint_badge(
                    ui,
                    egui::pos2(80.0, 10.0),
                    "12",
                    &palette,
                ));
            });
        });
        for (kind, size) in measured {
            assert!(size.y >= components::PILL_HEIGHT, "{kind:?} {size:?}");
            assert!(
                size.x >= 2.0 * components::PILL_PADDING.x,
                "{kind:?} {size:?} has no horizontal padding"
            );
        }
        let badge = badge.expect("the badge was painted");
        assert_eq!(badge.height(), components::BADGE_HEIGHT);
        assert!(badge.width() >= components::BADGE_HEIGHT);
        assert_eq!(badge.right(), 80.0);
        assert_eq!(badge.top(), 10.0);
    }

    /// D-05 (DESIGN.md 6.3): the overflow edge fade is a transparent-to-opaque
    /// horizontal gradient anchored on the named edge, within the strip.
    #[test]
    fn edge_fade_is_a_transparent_to_opaque_gradient() {
        let color = Palette::light().app_bg;
        let rect = Rect::from_min_size(egui::pos2(10.0, 5.0), egui::vec2(100.0, 30.0));
        for toward_start in [true, false] {
            let ctx = egui::Context::default();
            let output = ctx.run(Default::default(), |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Background,
                    egui::Id::new(("edge-fade", toward_start)),
                ));
                components::edge_fade(&painter, rect, toward_start, color);
            });
            let mut vertices = Vec::new();
            for clipped in ctx.tessellate(output.shapes, 1.0) {
                if let egui::epaint::Primitive::Mesh(mesh) = clipped.primitive {
                    vertices.extend(mesh.vertices);
                }
            }
            assert_eq!(vertices.len(), 4, "the fade is one gradient quad");
            let outer = if toward_start {
                rect.left()
            } else {
                rect.right()
            };
            let mut opaque = 0;
            let mut clear = 0;
            for vertex in vertices {
                assert!(vertex.pos.y >= rect.top() && vertex.pos.y <= rect.bottom());
                assert!(vertex.pos.x >= rect.left() && vertex.pos.x <= rect.right());
                if (vertex.pos.x - outer).abs() < 0.01 {
                    assert_eq!(vertex.color, color, "the outer edge is opaque");
                    opaque += 1;
                } else {
                    assert_eq!(vertex.color.a(), 0, "the inner edge is transparent");
                    clear += 1;
                }
            }
            assert_eq!((opaque, clear), (2, 2), "the gradient spans both edges");
        }
    }

    /// D-05: the shared component language carries the DESIGN.md 5/6 metrics
    /// exactly, so shell widgets cannot drift with a one-off value.
    #[test]
    fn component_tokens_match_the_design_contract() {
        use components::{
            CONTROL_HEIGHT, CONTROL_RADIUS, FOCUS_OFFSET, FOCUS_RING, GLYPH, MENU_RADIUS,
            PILL_LABEL, PILL_PADDING, PILL_RADIUS, ROW_HEIGHT, ROW_INSET, TAB_HEIGHT, TAB_RULE,
        };
        assert_eq!(CONTROL_HEIGHT, 32.0);
        assert_eq!(components::COMPACT_HEIGHT, 28.0);
        assert_eq!(GLYPH, 16.0);
        assert_eq!(CONTROL_RADIUS, radii::R2);
        assert_eq!(FOCUS_RING, 2.0);
        assert_eq!(FOCUS_OFFSET, 1.0);
        assert_eq!(TAB_HEIGHT, 30.0);
        assert_eq!(TAB_RULE, 2.0);
        assert_eq!(components::TAB_CLOSE_GLYPH, 16.0);
        assert_eq!(components::RAIL_GAP, space::S4);
        assert_eq!(ROW_HEIGHT, 28.0);
        assert_eq!(ROW_INSET, 8.0);
        assert_eq!(PILL_RADIUS, radii::FULL);
        assert_eq!(PILL_LABEL, 10.5);
        assert_eq!(PILL_PADDING, egui::vec2(8.0, 4.0));
        assert_eq!(components::INPUT_HEIGHT, 32.0);
        assert_eq!(components::INPUT_RADIUS, radii::R2);
        assert_eq!(components::INPUT_PADDING, egui::vec2(8.0, 4.0));
        assert_eq!(components::CARD_RADIUS, radii::R4);
        assert_eq!(components::CARD_PADDING, 16.0);
        assert_eq!(components::DIALOG_PADDING, 20.0);
        assert_eq!(components::DIALOG_MAX_WIDTH, 560.0);
        assert_eq!(MENU_RADIUS, radii::R3);
        assert_eq!(components::MENU_PADDING_Y, 4.0);
        assert_eq!(components::MENU_ITEM_HEIGHT, 28.0);
        assert_eq!(components::MENU_ITEM_INSET, 8.0);
        assert_eq!(components::TOOLTIP_DELAY, 0.5);
        assert_eq!(components::TOOLTIP_ROLE, typography::TypeRole::Caption);
        // The tab corner is r-2 on top only (6.3).
        let tab = components::tab_corner();
        assert_eq!(
            (tab.nw, tab.ne, tab.sw, tab.se),
            (radii::R2, radii::R2, 0, 0)
        );
        // The focus ring follows the concentric rule, inward.
        assert_eq!(
            components::focus_ring_rect(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(40.0, 32.0)
            )),
            egui::Rect::from_min_size(egui::pos2(1.0, 1.0), egui::vec2(38.0, 30.0))
        );
        assert_eq!(components::focus_ring_radius(radii::R2), radii::R2 - 1);
        // Icon strokes: 1.7 primary, 1.4 detail, checks 2.0-2.2 on a 0.5 grid.
        assert_eq!(components::ICON_STROKE, 1.7);
        assert_eq!(components::ICON_DETAIL, 1.4);
        assert!(
            (components::ICON_CHECK_MIN..=components::ICON_CHECK).contains(&components::ICON_CHECK)
        );
        assert_eq!(components::ICON_GRID, 0.5);
        assert_eq!(components::ICON_SAFE, 1.0);
    }

    /// Take the icon primitives recorded since the last call (tests only).
    fn take_glyph_primitives() -> Vec<(Icon, GlyphPrimitive)> {
        GLYPH_PRIMITIVES.with(|primitives| std::mem::take(&mut *primitives.borrow_mut()))
    }

    /// Paint `glyph` once and return the primitives the pen emitted.
    fn glyph_primitives(glyph: Icon) -> Vec<GlyphPrimitive> {
        let _ = take_glyph_primitives();
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Background,
                egui::Id::new("icon-primitives"),
            ));
            icon(
                &painter,
                Rect::from_center_size(egui::pos2(32.0, 32.0), egui::Vec2::splat(metrics::GLYPH)),
                glyph,
                Color32::BLACK,
            );
        });
        take_glyph_primitives()
            .into_iter()
            .filter_map(|(drawn, primitive)| (drawn == glyph).then_some(primitive))
            .collect()
    }

    impl GlyphPrimitive {
        /// The stroke width of a stroked primitive.
        fn width(&self) -> Option<f32> {
            match self {
                Self::Path { width, .. }
                | Self::Circle {
                    width: Some(width), ..
                }
                | Self::Rect {
                    width: Some(width), ..
                } => Some(*width),
                Self::RoundJoin { .. }
                | Self::FilledPath { .. }
                | Self::Circle { width: None, .. }
                | Self::Rect { width: None, .. }
                | Self::Text { .. } => None,
            }
        }

        /// The painted bounds of the primitive's geometry, without the
        /// anti-aliasing feather.
        fn bounds(&self) -> Option<Rect> {
            match self {
                Self::Path { points, width, .. } => {
                    Some(Rect::from_points(points).expand(*width * 0.5))
                }
                Self::RoundJoin { points, radius } => {
                    Some(Rect::from_points(points).expand(*radius))
                }
                Self::FilledPath { points } => Some(Rect::from_points(points)),
                Self::Circle {
                    center,
                    radius,
                    width,
                } => Some(Rect::from_center_size(
                    *center,
                    Vec2::splat(2.0 * (radius + width.unwrap_or(0.0) * 0.5)),
                )),
                Self::Rect { rect, .. } => Some(*rect),
                Self::Text { pos } => Some(Rect::from_center_size(*pos, Vec2::ZERO)),
            }
        }
    }

    /// Snap check: a value is a multiple of the 0.5 pt icon grid.
    fn on_grid(value: f32) -> bool {
        let steps = value / components::ICON_GRID;
        (steps - steps.round()).abs() < 1e-3
    }

    /// Paint `glyph` once in a real egui frame and return its tessellated
    /// vertices, for geometry and stroke checks.
    fn glyph_vertices(glyph: Icon, color: Color32) -> Vec<egui::epaint::Vertex> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(64.0, 64.0),
            )),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            // A bare layer painter: no panel background mesh, so the recorded
            // vertices are the glyph's own shapes.
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Background,
                egui::Id::new("icon-contract"),
            ));
            icon(
                &painter,
                Rect::from_center_size(egui::pos2(32.0, 32.0), egui::Vec2::splat(metrics::GLYPH)),
                glyph,
                color,
            );
        });
        let mut vertices = Vec::new();
        for clipped in ctx.tessellate(output.shapes, 1.0) {
            if let egui::epaint::Primitive::Mesh(mesh) = clipped.primitive {
                vertices.extend(mesh.vertices);
            }
        }
        vertices
    }

    /// Painted bounds of a glyph at 16 pt, relative to its box origin.
    fn glyph_bounds(glyph: Icon) -> Rect {
        let vertices = glyph_vertices(glyph, Color32::BLACK);
        assert!(!vertices.is_empty(), "{glyph:?} painted nothing");
        Rect::from_points(&vertices.iter().map(|vertex| vertex.pos).collect::<Vec<_>>())
    }

    /// D-05 (DESIGN.md 7): every glyph's geometry stays inside the 16 pt box
    /// with a 1 pt safe margin (the rasterised frame may feather up to the box
    /// edge), and none collapses to an unreadable speck.
    #[test]
    fn every_icon_fits_the_glyph_box_with_a_safe_margin() {
        let box_rect =
            Rect::from_center_size(egui::pos2(32.0, 32.0), egui::Vec2::splat(metrics::GLYPH));
        let safe = box_rect.shrink(components::ICON_SAFE);
        let mut offenders = Vec::new();
        for glyph in Icon::ALL {
            let painted = glyph_bounds(glyph);
            assert!(
                box_rect.expand(0.01).contains_rect(painted),
                "{glyph:?} {painted:?} spills out of the {box_rect:?} box"
            );
            // The emitted geometry (centre lines plus half the stroke, radii and
            // rect extents) is what the 1 pt safe margin applies to; the
            // anti-aliasing feather is a raster detail.
            let mut geometry = Rect::NOTHING;
            for primitive in glyph_primitives(glyph) {
                if let Some(bounds) = primitive.bounds() {
                    geometry = geometry.union(bounds);
                }
            }
            if !safe.expand(0.01).contains_rect(geometry) {
                offenders.push((glyph, geometry));
            }
            // A glyph may be a thin line (More is three dots in a column), so
            // only its longer axis has a readability floor.
            assert!(
                painted.width().max(painted.height()) >= 4.0
                    && painted.width().min(painted.height()) >= 1.0,
                "{glyph:?} {painted:?} is too small to read"
            );
        }
        assert!(
            offenders.is_empty(),
            "glyphs break the 1 pt safe margin: {offenders:?}"
        );
    }

    /// D-05 (DESIGN.md 7): every emitted point, centre, extent and radius is a
    /// multiple of the 0.5 pt icon grid, relative to the box centre.
    #[test]
    fn every_icon_primitive_snaps_to_the_half_point_grid() {
        let center = egui::pos2(32.0, 32.0);
        for glyph in Icon::ALL {
            let primitives = glyph_primitives(glyph);
            assert!(!primitives.is_empty(), "{glyph:?} emitted no primitives");
            for primitive in primitives {
                match primitive {
                    GlyphPrimitive::Path { points, .. }
                    | GlyphPrimitive::RoundJoin { points, .. }
                    | GlyphPrimitive::FilledPath { points } => {
                        for point in points {
                            let offset = point - center;
                            assert!(
                                on_grid(offset.x) && on_grid(offset.y),
                                "{glyph:?} emits {point:?}, off the 0.5 pt grid"
                            );
                        }
                    }
                    GlyphPrimitive::Circle {
                        center: circle,
                        radius,
                        ..
                    } => {
                        let offset = circle - center;
                        assert!(
                            on_grid(offset.x) && on_grid(offset.y) && on_grid(radius),
                            "{glyph:?} circle {circle:?} r{radius} is off the grid"
                        );
                    }
                    GlyphPrimitive::Rect { rect, radius, .. } => {
                        let offset = rect.center() - center;
                        assert!(
                            on_grid(offset.x)
                                && on_grid(offset.y)
                                && on_grid(rect.width())
                                && on_grid(rect.height())
                                && on_grid(f32::from(radius)),
                            "{glyph:?} rect {rect:?} r{radius} is off the grid"
                        );
                    }
                    GlyphPrimitive::Text { pos } => {
                        let offset = pos - center;
                        assert!(
                            on_grid(offset.x) && on_grid(offset.y),
                            "{glyph:?} text at {pos:?} is off the grid"
                        );
                    }
                }
            }
        }
    }

    /// D-05 (DESIGN.md 7): every stroked polyline is painted with round caps
    /// and joins - a disc of half the stroke width at every vertex and
    /// endpoint - because epaint 0.33 only tessellates miter joins.
    #[test]
    fn every_stroked_path_gets_round_caps_and_joins() {
        for glyph in Icon::ALL {
            let mut pending: Option<(Vec<egui::Pos2>, f32)> = None;
            let mut joins = 0;
            for primitive in glyph_primitives(glyph) {
                match primitive {
                    GlyphPrimitive::Path { points, width, .. } => {
                        assert!(pending.is_none(), "{glyph:?}: two paths without a join");
                        pending = Some((points, width));
                    }
                    GlyphPrimitive::RoundJoin { points, radius } => {
                        let (path, width) = pending.take().expect("a round join without a path");
                        assert_eq!(points, path, "{glyph:?}: join discs miss the vertices");
                        assert!(
                            (radius - width * 0.5).abs() < 1e-4,
                            "{glyph:?}: join radius {radius} is not half the {width} stroke"
                        );
                        joins += 1;
                    }
                    _ => {}
                }
            }
            assert!(pending.is_none(), "{glyph:?}: a path has no round join");
            let _ = joins;
        }
    }

    /// D-05 (DESIGN.md 7): a glyph is drawn centred optically, not by accident:
    /// its painted centre stays within 1 pt of the box centre.
    #[test]
    fn every_icon_is_optically_centred() {
        let center = egui::pos2(32.0, 32.0);
        let mut offenders = Vec::new();
        for glyph in Icon::ALL {
            let bounds = glyph_bounds(glyph);
            let offset = bounds.center() - center;
            if offset.x.abs() > 1.0 || offset.y.abs() > 1.0 {
                offenders.push((glyph, offset, bounds));
            }
        }
        assert!(
            offenders.is_empty(),
            "glyphs paint off-centre: {offenders:?}"
        );
    }

    /// D-05 (DESIGN.md 7): no two commands share a glyph. The fingerprint is
    /// the tessellated geometry, so a copy-pasted icon body is caught even when
    /// the enum variant is new.
    #[test]
    fn icon_geometry_is_unique_per_glyph() {
        type Fingerprint = Vec<(i32, i32, u8)>;
        let mut seen: Vec<(Icon, Fingerprint)> = Vec::new();
        for glyph in Icon::ALL {
            let mut fingerprint: Fingerprint = glyph_vertices(glyph, Color32::BLACK)
                .iter()
                .map(|vertex| {
                    (
                        (vertex.pos.x * 4.0).round() as i32,
                        (vertex.pos.y * 4.0).round() as i32,
                        vertex.color.a(),
                    )
                })
                .collect();
            fingerprint.sort_unstable();
            fingerprint.dedup();
            if let Some((other, _)) = seen.iter().find(|(_, other)| *other == fingerprint) {
                panic!("{glyph:?} draws the same geometry as {other:?}");
            }
            seen.push((glyph, fingerprint));
        }
    }

    /// D-05 (DESIGN.md 7): the painter uses only the three stroke tokens and
    /// never invents a colour - the caller's role colour is the only ink.
    #[test]
    fn icon_strokes_use_the_three_weights_and_the_passed_colour() {
        let palette = Palette::light();
        let roles = [
            palette.text_muted,
            palette.text,
            palette.accent,
            palette.disabled_text(),
        ];
        let _ = take_glyph_strokes();
        for glyph in Icon::ALL {
            for color in roles {
                let vertices = glyph_vertices(glyph, color);
                for vertex in &vertices {
                    let painted = vertex.color;
                    if painted.a() == 0 {
                        // The anti-aliasing feather is fully transparent black.
                        assert_eq!(
                            painted,
                            Color32::TRANSPARENT,
                            "{glyph:?} painted a translucent non-black vertex {painted:?}"
                        );
                        continue;
                    }
                    assert_eq!(
                        painted.a(),
                        255,
                        "{glyph:?} painted a partially transparent vertex {painted:?}"
                    );
                    assert_eq!(
                        (painted.r(), painted.g(), painted.b()),
                        (color.r(), color.g(), color.b()),
                        "{glyph:?} introduced a colour outside the role {color:?}: {painted:?}"
                    );
                }
            }
        }
        let recorded = take_glyph_strokes();
        assert!(!recorded.is_empty(), "no strokes were recorded");
        let mut check_strokes = 0;
        for (glyph, width, _) in recorded {
            let allowed = width == components::ICON_STROKE
                || width == components::ICON_DETAIL
                || (components::ICON_CHECK_MIN..=components::ICON_CHECK).contains(&width);
            assert!(allowed, "{glyph:?} uses an undeclared stroke width {width}");
            if width >= components::ICON_CHECK_MIN {
                check_strokes += 1;
            }
        }
        assert!(check_strokes > 0, "no check stroke was painted");
        for glyph in [Icon::Check, Icon::Form] {
            let strokes: Vec<f32> = recorded_widths(glyph);
            assert!(
                strokes.iter().any(
                    |width| (components::ICON_CHECK_MIN..=components::ICON_CHECK).contains(width)
                ),
                "{glyph:?} has no check-weight stroke: {strokes:?}"
            );
        }
        // The pen is the only paint path, so every width it emitted is also
        // checked: a raw `Stroke::new` slipped into the glyph body fails here.
        for glyph in Icon::ALL {
            for primitive in glyph_primitives(glyph) {
                if let Some(width) = primitive.width() {
                    let allowed = width == components::ICON_STROKE
                        || width == components::ICON_DETAIL
                        || (components::ICON_CHECK_MIN..=components::ICON_CHECK).contains(&width);
                    assert!(allowed, "{glyph:?} emits a raw stroke width {width}");
                }
            }
        }
    }

    /// All widths recorded for `glyph` since the last [`take_glyph_strokes`].
    fn recorded_widths(glyph: Icon) -> Vec<f32> {
        // The strokes are consumed by the colour test; a fresh render records
        // them again for this helper.
        let _ = glyph_vertices(glyph, Color32::BLACK);
        let recorded = take_glyph_strokes();
        recorded
            .into_iter()
            .filter_map(|(drawn, width, _)| (drawn == glyph).then_some(width))
            .collect()
    }

    /// D-05 (DESIGN.md 7): the enum audit list is complete and duplicate-free.
    ///
    /// The match is exhaustive with no wildcard, so a new `Icon` variant stops
    /// compiling here until it has a position; the range check then fails until
    /// it is also in `Icon::ALL`.
    #[test]
    fn the_icon_list_covers_every_variant_once() {
        fn position(glyph: Icon) -> usize {
            match glyph {
                Icon::Home => 0,
                Icon::File => 1,
                Icon::Folder => 2,
                Icon::Properties => 3,
                Icon::Recent => 4,
                Icon::Refresh => 5,
                Icon::Star => 6,
                Icon::Shared => 7,
                Icon::Pages => 8,
                Icon::Comment => 9,
                Icon::Sparkle => 10,
                Icon::Edit => 11,
                Icon::Highlight => 12,
                Icon::Sign => 13,
                Icon::Organize => 14,
                Icon::Export => 15,
                Icon::Convert => 16,
                Icon::Combine => 17,
                Icon::Protect => 18,
                Icon::Search => 19,
                Icon::Bell => 20,
                Icon::Help => 21,
                Icon::Sun => 22,
                Icon::Moon => 23,
                Icon::ChevronLeft => 24,
                Icon::ChevronRight => 25,
                Icon::ChevronDown => 26,
                Icon::Plus => 27,
                Icon::Minus => 28,
                Icon::Grid => 29,
                Icon::List => 30,
                Icon::ZoomIn => 31,
                Icon::ZoomOut => 32,
                Icon::FitPage => 33,
                Icon::Fullscreen => 34,
                Icon::ActualSize => 35,
                Icon::Present => 36,
                Icon::Check => 37,
                Icon::ArrowLeft => 38,
                Icon::ArrowRight => 39,
                Icon::Undo => 40,
                Icon::Redo => 41,
                Icon::RotateLeft => 42,
                Icon::RotateRight => 43,
                Icon::Tools => 44,
                Icon::Form => 45,
                Icon::Redact => 46,
                Icon::Close => 47,
                Icon::Minimize => 48,
                Icon::Maximize => 49,
                Icon::Restore => 50,
                Icon::Gear => 51,
                Icon::Send => 52,
                Icon::Share => 53,
                Icon::More => 54,
                Icon::Ellipsis => 55,
                Icon::Lock => 56,
                Icon::ChevronUp => 57,
                Icon::Print => 58,
            }
        }
        assert_eq!(Icon::ALL.len(), 59);
        for glyph in Icon::ALL {
            assert_eq!(
                Icon::ALL[position(glyph)],
                glyph,
                "Icon::ALL and the variant positions disagree"
            );
        }
        let positions: std::collections::HashSet<usize> =
            Icon::ALL.iter().map(|glyph| position(*glyph)).collect();
        let expected: std::collections::HashSet<usize> = (0..Icon::ALL.len()).collect();
        assert_eq!(
            positions, expected,
            "Icon::ALL omits a variant or repeats a position"
        );
    }
}
