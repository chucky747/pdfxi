//! Text and image editing on a real [`pdfxi_core::Document`].
//!
//! This module turns a page's content stream into a geometry-aware text model
//! and writes real edits back through the core object model. It is the library
//! half of the Edit PDF acceptance items A-17 and A-23: click a paragraph, read
//! its blocks, replace run text with reflow, add text boxes and place images,
//! then save and reopen so another reader (and text extraction) sees the
//! change.
//!
//! # Text model
//!
//! [`text_blocks`] decodes the page content stream with the same filters the
//! core reader uses, tracks `q`/`Q`, `cm`, `BT`/`ET`, `Tm`/`Td`/`TD`/`T*`,
//! `Tf`, `Tz`, `Tc`, `Tw` and the four text-showing operators, and groups runs
//! into lines and blocks. When the page carries marked-content paragraphs
//! (`/P <</MCID n>> BDC`), each paragraph is one block; otherwise runs are
//! clustered by baseline and vertical proximity. Runs carry the font resource
//! name, font size, text-space matrix, baseline origin and an approximate
//! baseline rectangle in default user space.
//!
//! # Replacement
//!
//! [`replace_run_text`] and [`replace_text_block_inline`] rewrite only the lines
//! whose words changed. In such a line the new characters take the place of the
//! old ones: glyphs and position numbers around them stay, and so do the
//! position, colour and spacing of the line and every byte of the other lines.
//! When lines are added or removed, or a changed line no longer fits the page,
//! the whole block is written again from its first run, one line per line of
//! text. Lines whose words did not change keep their glyphs, fonts and spacing
//! and only move. Only a line that is too long for the page is wrapped. The
//! run's own font is reused only when it is a non-subset simple font that can
//! encode every character; otherwise the bundled fallback font is embedded as
//! a `/Type0`/`/TrueType` CID font with a `/ToUnicode` CMap, a `/CIDToGIDMap`
//! stream and CID-keyed `/W` widths, and the result reports that choice.
//!
//! # Limits
//!
//! One font for the new lines of a rebuilt block, greedy (no justified) wrapping, and no alpha
//! channel for inserted images. Text may read in any of the four quarter turns;
//! slanted, mirrored or skewed text is treated as horizontal. Redaction and
//! annotation appearance belong to their own modules.
//!
//! # Object operations
//!
//! [`list_objects`] enumerates text blocks and image XObjects drawn directly by
//! the page with stable `text:<block>` and `image:<resource>:<occurrence>`
//! identifiers. [`move_object`], [`resize_object`], [`replace_object`] and
//! [`delete_object`] edit one object at a time. Moves and resizes rewrite only
//! the placement operators; replace reuses the reflow/font path for text and
//! swaps the image XObject stream for images; delete removes the owning text
//! object or the `Do` usage and unlinks an unshared image. Shared text objects,
//! shared image placements and shared image resources fail closed rather than
//! changing content the caller did not select. Identifiers are only stable for
//! the current page revision; re-list after every edit.
//!
//! All edits are copy-on-write through [`pdfxi_core::Document::set_object`];
//! source bytes are never mutated.

use std::collections::{BTreeMap, BTreeSet};

use pdfxi_core::{
    CidFontOptions, Dictionary, Document, EmbeddingDecision, Filter, FlateParams, FontProgram,
    FontProgramFormat, GlyphWidth, Object, ObjectId, ToUnicodeEntry, ToUnicodeMap, decode_stream,
};
use pdfxi_text::font::FontEncoding;
use pdfxi_text::font::standard14::{Standard14Font, code_to_char};
use thiserror::Error;

use crate::geometry::{GeometryError, Point, Rect};
use crate::paragraph_edit::{EditLimits, ReflowOptions, reflow_paragraph};
use crate::truetype::TrueTypeFont;

/// The bundled fallback font: Courier Prime Regular, SIL Open Font License 1.1.
const FALLBACK_FONT: &[u8] = include_bytes!("../assets/CourierPrime-Regular.ttf");
/// Base font name written for the bundled fallback.
pub const FALLBACK_BASE_FONT: &str = "CourierPrime";
/// Default usable width of a text block when a run has no measurable advance.
const MIN_BLOCK_WIDTH: f64 = 24.0;
/// Multiplier from font size to the line advance used by reflow.
const LINE_HEIGHT_FACTOR: f64 = 1.2;

/// Horizontal alignment of an inserted text box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    /// Lines start at the box's left edge.
    Left,
    /// Lines are centred in the box.
    Center,
    /// Lines end at the box's right edge.
    Right,
}

/// Image formats accepted by [`add_image`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    /// Eight-bit PNG (greyscale, RGB, RGBA, grey+alpha or palette).
    Png,
    /// Baseline or progressive JPEG, embedded as a `DCTDecode` stream.
    Jpeg,
}

/// One continuous run of shown text and its placement.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    /// Zero-based index of this run in the page model's reading order.
    pub index: usize,
    /// Zero-based block index that contains this run.
    pub block: usize,
    /// Zero-based line index inside the block.
    pub line: usize,
    /// Font resource name without its leading slash, as selected by `Tf`.
    pub font: String,
    /// Font size in text space units.
    pub font_size: f64,
    /// Decoded Unicode text shown by the run.
    pub text: String,
    /// Baseline origin in default user space.
    pub start: Point,
    /// Text matrix at the start of the run in PDF `[a b c d e f]` order.
    pub matrix: [f64; 6],
    /// Approximate baseline bounding rectangle in default user space.
    pub rect: Rect,
    /// Counter-clockwise quarter turns of the run's writing direction.
    pub(crate) turn: u8,
    /// Byte offset of the first operand of the showing operator.
    pub(crate) show_start: usize,
    /// Byte offset just past the showing operator.
    pub(crate) show_end: usize,
    /// Text state at the showing operator.
    pub(crate) state: ShowState,
}

/// How a showing operator starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShowOperator {
    /// `Tj` or `TJ`: shows at the current position.
    Show,
    /// `'`: moves to the next line first.
    NextLine,
    /// `"`: sets both spacings and moves to the next line first.
    SpacedNextLine,
}

/// Text state at one showing operator, needed to edit the text around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShowState {
    operator: ShowOperator,
    /// Text line matrix that a following `Td` or `T*` starts from.
    line_matrix: [f64; 6],
    /// User space length of one text space unit, along and across the line.
    scale: (f64, f64),
    char_spacing: f64,
    word_spacing: f64,
    horizontal_scale: f64,
    /// Page matrix in force, without the text matrix.
    ctm: [f64; 6],
    /// Bytes of the operators that set the fill colour: its space and value.
    fill: [Option<(usize, usize)>; 2],
    /// Where the operator starts and ends, from the line matrix, in text space.
    span: (f64, f64),
}

impl ShowState {
    /// Operators that set the fill colour of this text again.
    fn fill_operators(&self, content: &[u8]) -> String {
        let mut operators = String::new();
        if let [None, Some(_)] = self.fill {
            // A bare value belongs to the colour space a page starts with.
            operators.push_str("/DeviceGray cs ");
        }
        for (start, end) in self.fill.iter().flatten() {
            let bytes = content.get(*start..*end).unwrap_or(&[]);
            operators.push_str(&String::from_utf8_lossy(bytes));
            operators.push(' ');
        }
        if operators.is_empty() {
            operators.push_str("0 g ");
        }
        operators
    }

    /// Move the text position by `shift` without moving the text line.
    fn shift_operator(&self, shift: f64, font: &str, font_size: f64) -> String {
        let size = font_size * self.horizontal_scale;
        let (number, usual) = match size.abs() {
            size if size < 0.001 => (-shift * 1000.0, false),
            _ => (-shift / size * 1000.0, true),
        };
        if number.abs() < 0.5 {
            String::new()
        } else if usual {
            format!("[{number:.4}] TJ ")
        } else {
            // Text without a size cannot be moved by a number of its own.
            format!(
                "100 Tz /{font} 1 Tf [{number:.4}] TJ {:.4} Tz /{font} {font_size:.4} Tf ",
                self.horizontal_scale * 100.0
            )
        }
    }

    /// The part of the showing operator that must stay when its string goes.
    fn without_text(&self) -> String {
        match self.operator {
            ShowOperator::Show => String::new(),
            ShowOperator::NextLine => "T* ".to_owned(),
            ShowOperator::SpacedNextLine => format!(
                "{:.4} Tw {:.4} Tc T* ",
                self.word_spacing, self.char_spacing
            ),
        }
    }
}

/// One line inside a [`TextBlock`].
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    /// Bounding rectangle of the line's runs.
    pub rect: Rect,
    /// Global run indices on this line, left to right.
    pub run_indices: Vec<usize>,
}

/// One paragraph or geometrically clustered block of text.
#[derive(Clone, Debug, PartialEq)]
pub struct TextBlock {
    /// Zero-based page index.
    pub page_index: usize,
    /// Zero-based block index in reading order.
    pub index: usize,
    /// Union of every run rectangle in the block.
    pub rect: Rect,
    /// Line length used as the reflow target, in default user space units.
    ///
    /// This runs along the text, so it is the rectangle's height when the text
    /// is turned a quarter.
    pub width: f32,
    /// Lines in reading order.
    pub lines: Vec<TextLine>,
    /// Runs in reading order.
    pub runs: Vec<TextRun>,
}

impl TextBlock {
    /// Return the run with the supplied global index, when it belongs here.
    pub fn run(&self, index: usize) -> Option<&TextRun> {
        self.runs.iter().find(|run| run.index == index)
    }

    /// The words of the block, one line of text per line on the page.
    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|line| self.line_text(line))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The words of one line, with single spaces between them.
    pub fn line_text(&self, line: &TextLine) -> String {
        join_pieces(&self.line_pieces(line), None)
    }

    /// The runs of one line with their words and the space before each of them.
    fn line_pieces(&self, line: &TextLine) -> Vec<LinePiece<'_>> {
        let mut pieces: Vec<LinePiece<'_>> = Vec::new();
        for run in line.run_indices.iter().filter_map(|index| self.run(*index)) {
            let space = pieces.last().is_some_and(|previous| {
                previous.run.text.ends_with(char::is_whitespace)
                    || run.text.starts_with(char::is_whitespace)
                    || gap_between(previous.run, run) > run_height(run) * 0.15
            });
            pieces.push(LinePiece {
                run,
                space,
                words: one_line(&run.text),
            });
        }
        pieces
    }
}

/// One run of a line as an editor shows it.
struct LinePiece<'a> {
    run: &'a TextRun,
    /// A space separates this run from the one before it.
    space: bool,
    words: String,
}

/// Collapse every white space sequence to one space and trim the ends.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Join the pieces of a line, with one run's words replaced when asked.
fn join_pieces(pieces: &[LinePiece<'_>], replaced: Option<(usize, &str)>) -> String {
    let mut text = String::new();
    for piece in pieces {
        if piece.space && !text.is_empty() {
            text.push(' ');
        }
        match replaced {
            Some((index, words)) if index == piece.run.index => text.push_str(words),
            _ => text.push_str(&piece.words),
        }
    }
    text
}

/// Start and end of a run along its writing direction.
fn run_extent(run: &TextRun) -> (f64, f64) {
    let rect = run.rect;
    let (start, end) = match run.turn {
        1 => (rect.y0(), rect.y1()),
        2 => (-rect.x1(), -rect.x0()),
        3 => (-rect.y1(), -rect.y0()),
        _ => (rect.x0(), rect.x1()),
    };
    (f64::from(start), f64::from(end))
}

/// Free space between two runs of one line.
fn gap_between(left: &TextRun, right: &TextRun) -> f64 {
    run_extent(right).0 - run_extent(left).1
}

/// Font size of a run in user space.
fn run_height(run: &TextRun) -> f64 {
    (run.font_size * run.state.scale.1).abs()
}

/// The text model of one page.
#[derive(Clone, Debug, PartialEq)]
pub struct PageTextModel {
    /// Zero-based page index.
    pub page_index: usize,
    /// Blocks in reading order (top to bottom, then left to right).
    pub blocks: Vec<TextBlock>,
}

impl PageTextModel {
    /// Iterate every run in reading order.
    pub fn runs(&self) -> impl Iterator<Item = &TextRun> {
        self.blocks.iter().flat_map(|block| block.runs.iter())
    }

    /// Return a run by its global index.
    pub fn run(&self, index: usize) -> Option<&TextRun> {
        self.runs().find(|run| run.index == index)
    }

    /// Return the block that contains a run.
    pub fn block_for_run(&self, index: usize) -> Option<&TextBlock> {
        self.blocks.iter().find(|block| block.run(index).is_some())
    }
}

/// Which font produced a replacement's new text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontChoice {
    /// Page resource name used by the emitted content stream.
    pub resource: String,
    /// PDF base font name.
    pub base_font: String,
    /// `true` when the bundled fallback font was used.
    pub embedded: bool,
}

/// Paragraph-level style overrides applied by [`restyle_run_text`].
///
/// Every field is optional; omitted values keep the anchor run's current value.
/// The fill colour is an RGB triple in `0.0..=1.0`. Family changes are not
/// applied, so the block keeps its font resource or the embedded fallback.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RunStyleOverride {
    /// New font size in text-space units.
    pub font_size: Option<f64>,
    /// Horizontal scaling in percent (`100` is normal).
    pub horizontal_scaling: Option<f64>,
    /// Extra character spacing in unscaled text units.
    pub character_spacing: Option<f64>,
    /// Extra word spacing in unscaled text units.
    pub word_spacing: Option<f64>,
    /// Fill colour components in `0.0..=1.0`.
    pub fill_color: Option<[f64; 3]>,
}

impl RunStyleOverride {
    /// Create an empty override that keeps every current value.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            font_size: None,
            horizontal_scaling: None,
            character_spacing: None,
            word_spacing: None,
            fill_color: None,
        }
    }

    /// Set the font size.
    #[must_use]
    pub const fn with_font_size(mut self, font_size: f64) -> Self {
        self.font_size = Some(font_size);
        self
    }

    /// Set the horizontal scaling percentage.
    #[must_use]
    pub const fn with_horizontal_scaling(mut self, percent: f64) -> Self {
        self.horizontal_scaling = Some(percent);
        self
    }

    /// Set the extra character spacing.
    #[must_use]
    pub const fn with_character_spacing(mut self, spacing: f64) -> Self {
        self.character_spacing = Some(spacing);
        self
    }

    /// Set the extra word spacing.
    #[must_use]
    pub const fn with_word_spacing(mut self, spacing: f64) -> Self {
        self.word_spacing = Some(spacing);
        self
    }

    /// Set the RGB fill colour.
    #[must_use]
    pub const fn with_fill_color(mut self, red: f64, green: f64, blue: f64) -> Self {
        self.fill_color = Some([red, green, blue]);
        self
    }

    /// Validate every supplied component.
    ///
    /// # Errors
    ///
    /// Returns [`TextEditError::InvalidFontSize`] for a non-positive size and
    /// [`TextEditError::InvalidStyle`] for an out-of-range scaling, spacing or
    /// colour component.
    pub fn validate(&self) -> Result<(), TextEditError> {
        if let Some(size) = self.font_size
            && (!size.is_finite() || size <= 0.0)
        {
            return Err(TextEditError::InvalidFontSize(size));
        }
        if let Some(scaling) = self.horizontal_scaling
            && (!scaling.is_finite() || !(1.0..=1000.0).contains(&scaling))
        {
            return Err(TextEditError::InvalidStyle(
                "horizontal scaling must be finite in 1..=1000",
            ));
        }
        for (name, value) in [
            ("character spacing", self.character_spacing),
            ("word spacing", self.word_spacing),
        ] {
            if let Some(value) = value
                && (!value.is_finite() || value.abs() > 1000.0)
            {
                return Err(TextEditError::InvalidStyle(match name {
                    "character spacing" => "character spacing must be finite in -1000..=1000",
                    _ => "word spacing must be finite in -1000..=1000",
                }));
            }
        }
        if let Some(color) = self.fill_color
            && color
                .iter()
                .any(|component| !component.is_finite() || !(0.0..=1.0).contains(component))
        {
            return Err(TextEditError::InvalidStyle(
                "colour components must be finite in 0..=1",
            ));
        }
        Ok(())
    }
}

/// Result of [`replace_run_text`].
#[derive(Clone, Debug, PartialEq)]
pub struct ReplaceOutcome {
    /// Zero-based page index.
    pub page_index: usize,
    /// Block that was rebuilt.
    pub block_index: usize,
    /// Text written for the target run before reflow.
    pub new_text: String,
    /// Number of reflowed lines emitted for the block.
    pub lines: usize,
    /// Font used for the rebuilt block.
    pub font: FontChoice,
}

/// Result of [`add_text_box`].
#[derive(Clone, Debug, PartialEq)]
pub struct TextPlacement {
    /// Zero-based page index.
    pub page_index: usize,
    /// Requested box.
    pub rect: Rect,
    /// Number of emitted lines.
    pub lines: usize,
    /// Font used for the inserted text.
    pub font: FontChoice,
}

/// Result of [`add_image`].
#[derive(Clone, Debug, PartialEq)]
pub struct ImagePlacement {
    /// Zero-based page index.
    pub page_index: usize,
    /// Placed rectangle in default user space.
    pub rect: Rect,
    /// Decoded pixel width.
    pub pixel_width: u32,
    /// Decoded pixel height.
    pub pixel_height: u32,
    /// Page resource name of the image XObject.
    pub resource: String,
}

/// How [`apply_ocr_text_layer`] presents recognized words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OcrLayerMode {
    /// Append invisible text over the existing page image for search and copy.
    Searchable,
    /// Replace the page content with visible text on a white background, so the
    /// words become editable objects and the scanned image is no longer drawn.
    Editable,
}

/// One recognized word, positioned on the page as a viewer displays it.
///
/// The displayed page is the CropBox clipped to the MediaBox, turned by
/// `/Rotate`; [`displayed_page_size`] gives its size. `x` and `y` are offsets
/// from its left and top edges, in points, not PDF user-space coordinates.
/// `width` and `height` are the word's pixel box converted to points by the
/// caller. Boxes may extend slightly past the displayed page; they are clamped.
#[derive(Clone, Debug, PartialEq)]
pub struct OcrWordPlacement {
    /// Recognized word text.
    pub text: String,
    /// Offset from the displayed page's left edge, in points.
    pub x: f32,
    /// Offset from the displayed page's top edge, in points.
    pub y: f32,
    /// Word box width as displayed, in points.
    pub width: f32,
    /// Word box height as displayed, in points.
    pub height: f32,
}

/// Result of [`apply_ocr_text_layer`].
#[derive(Clone, Debug, PartialEq)]
pub struct OcrLayerOutcome {
    /// Zero-based page index.
    pub page_index: usize,
    /// Number of words actually emitted (empty or fully off-page words are
    /// skipped).
    pub words: usize,
    /// Layer that was applied.
    pub mode: OcrLayerMode,
    /// Font embedded for the recognized words.
    pub font: FontChoice,
}

/// Maximum words accepted by [`apply_ocr_text_layer`].
pub const MAX_OCR_WORDS: usize = 20_000;
/// Maximum characters accepted across all recognized words.
pub const MAX_OCR_CHARACTERS: usize = 100_000;
/// Maximum characters accepted in one recognized word.
pub const MAX_OCR_WORD_CHARACTERS: usize = 512;

/// Kind of a selectable object on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    /// A text block from [`text_blocks`]: one paragraph or geometrically
    /// clustered group of runs.
    TextBlock,
    /// An image XObject drawn directly by the page content stream.
    Image,
}

/// One selectable object on a page.
///
/// # Identifier stability
///
/// Identifiers are derived from the current page state, never from object
/// numbers:
///
/// - [`ObjectKind::TextBlock`] uses `text:<block-index>`, the zero-based block
///   index in [`PageTextModel::blocks`] reading order.
/// - [`ObjectKind::Image`] uses `image:<resource-name>:<occurrence>`, the page
///   resource name without its leading slash and the zero-based occurrence of a
///   `Do` operator that names that resource, in content-stream order.
///
/// An identifier stays valid while the page content and its text/image model are
/// unchanged. Every move or delete rewrites page content, so callers must call
/// [`list_objects`] again after an edit; an identifier from an earlier revision
/// may name a different object or may no longer exist. A move does not change
/// the number or order of text-showing operators, so its own identifier remains
/// valid for a subsequent delete of the same object in round A.
#[derive(Clone, Debug, PartialEq)]
pub struct PageObject {
    /// Zero-based page index.
    pub page: usize,
    /// Stable identifier for the current page state; see the type documentation.
    pub id: String,
    /// Kind of object this identifier names.
    pub kind: ObjectKind,
    /// Placed rectangle in default user space.
    pub rect: Rect,
    /// Short preview of the object's text; empty for images.
    pub text_preview: String,
}

/// Typed failures from the text and image edit API.
#[derive(Debug, Error)]
pub enum TextEditError {
    /// The core reader or writer rejected the document.
    #[error(transparent)]
    Core(#[from] pdfxi_core::Error),
    /// A rectangle was invalid.
    #[error(transparent)]
    Geometry(#[from] GeometryError),
    /// The embedded font plan was rejected by the core font builder.
    #[error(transparent)]
    Font(#[from] pdfxi_core::font::FontError),
    /// Paragraph reflow rejected the replacement text.
    #[error(transparent)]
    Reflow(#[from] crate::paragraph_edit::EditError),
    /// The bundled font program could not be read.
    #[error("fallback font program error: {0}")]
    FontProgram(String),
    /// The requested run does not exist.
    #[error("run {index} does not exist (page has {runs} runs)")]
    RunNotFound {
        /// Requested global run index.
        index: usize,
        /// Number of runs in the page model.
        runs: usize,
    },
    /// The replacement or insertion text was empty.
    #[error("text must not be empty")]
    EmptyText,
    /// A font size was not finite or not positive.
    #[error("font size must be finite and positive, got {0}")]
    InvalidFontSize(f64),
    /// A style component was outside its documented range.
    #[error("invalid text style: {0}")]
    InvalidStyle(&'static str),
    /// A rectangle was outside the page or degenerate.
    #[error("invalid edit rectangle: {0}")]
    InvalidRect(&'static str),
    /// The fallback font has no glyph for a character.
    #[error("the fallback font has no glyph for U+{character:04X}")]
    UnsupportedCharacter {
        /// Rejected Unicode scalar.
        character: u32,
    },
    /// An existing font cannot represent the replacement text.
    #[error("font '{font}' cannot encode the replacement text")]
    UnencodableText {
        /// Font resource name.
        font: String,
    },
    /// The content stream was structurally malformed.
    #[error("malformed content stream: {0}")]
    MalformedContent(String),
    /// A page had no usable content or resources.
    #[error("page {0} has no usable content stream")]
    UnsupportedPage(usize),
    /// The PDF object-number space is exhausted.
    #[error("the PDF object number space is exhausted")]
    ObjectSpaceExhausted,
    /// A PNG image was malformed or used an unsupported feature.
    #[error("unsupported PNG image: {0}")]
    Png(String),
    /// A JPEG image was malformed or used an unsupported feature.
    #[error("unsupported JPEG image: {0}")]
    Jpeg(String),
}

/// Replacement payload for [`replace_object`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ObjectReplacement<'a> {
    /// New contents for a text block: reflowed with the block's existing width
    /// and font rules. Line breaks separate paragraphs and are joined by one
    /// space.
    Text(&'a str),
    /// New image bytes for an image XObject. The resource name and the draw's
    /// placement are kept; only the XObject stream and dictionary change.
    Image {
        /// Encoded PNG or JPEG bytes.
        bytes: &'a [u8],
        /// Encoding of `bytes`.
        format: ImageFormat,
    },
}

/// Result of [`replace_object`].
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectReplaceOutcome {
    /// Zero-based page index.
    pub page_index: usize,
    /// Identifier supplied by the caller.
    pub id: String,
    /// Kind of object that was replaced.
    pub kind: ObjectKind,
    /// Reflowed line count for a text block; `None` for an image.
    pub text_lines: Option<usize>,
    /// Decoded pixel width for an image; `None` for text.
    pub pixel_width: Option<u32>,
    /// Decoded pixel height for an image; `None` for text.
    pub pixel_height: Option<u32>,
}

/// Typed failures from the object enumeration and edit API.
#[derive(Debug, Error)]
pub enum ObjectEditError {
    /// The core reader or writer rejected the document.
    #[error(transparent)]
    Core(#[from] pdfxi_core::Error),
    /// The text model or content scanner rejected the page.
    #[error(transparent)]
    Text(#[from] TextEditError),
    /// No object with this identifier exists on the page.
    #[error("page {page} has no object with id '{id}'")]
    ObjectNotFound {
        /// Zero-based page index.
        page: usize,
        /// Identifier supplied by the caller.
        id: String,
    },
    /// The identifier did not use the documented `text:` or `image:` form.
    #[error("object id '{id}' is not valid on page {page}")]
    InvalidObjectId {
        /// Zero-based page index.
        page: usize,
        /// Rejected identifier.
        id: String,
    },
    /// A move delta was not finite.
    #[error("the move delta must be finite")]
    NonFiniteDelta,
    /// A move delta was too large to be a plausible page edit.
    #[error("the move delta is too large: ({dx}, {dy})")]
    DeltaOutOfRange {
        /// Requested horizontal delta.
        dx: f64,
        /// Requested vertical delta.
        dy: f64,
    },
    /// The moved object would no longer overlap its page.
    #[error("the moved object would leave page {page}")]
    MoveOutOfBounds {
        /// Zero-based page index.
        page: usize,
    },
    /// A resize scale was not finite, not positive, or implausibly large.
    #[error("the resize scale must be finite, positive and at most 1000, got ({sx}, {sy})")]
    InvalidScale {
        /// Requested horizontal scale.
        sx: f64,
        /// Requested vertical scale.
        sy: f64,
    },
    /// The resized object would no longer overlap its page.
    #[error("the resized object would leave page {page}")]
    ResizeOutOfBounds {
        /// Zero-based page index.
        page: usize,
    },
    /// The replacement payload does not match the target object's kind.
    #[error("the replacement payload does not match the target object kind")]
    ReplacementKindMismatch,
    /// An image XObject is shared, so replacing it would change content the
    /// caller did not name.
    #[error("image resource '{resource}' is shared; refusing to replace it")]
    SharedImageResource {
        /// Page resource name without the leading slash.
        resource: String,
    },
    /// A coordinate computed for a move was outside the supported range.
    #[error("the moved object's coordinates are outside the supported range")]
    CoordinateOutOfRange,
    /// The text block shares a text object with content that is not in the
    /// block, so shifting or deleting the block would change unrelated text.
    #[error(
        "text block {block_index} shares a text object with other content; refusing to rewrite it"
    )]
    SharedTextObject {
        /// Zero-based block index.
        block_index: usize,
    },
    /// The page content used a construct this round cannot rewrite safely.
    #[error("unsupported page content: {0}")]
    UnsupportedContent(String),
    /// The content stream was structurally malformed.
    #[error("malformed content stream: {0}")]
    MalformedContent(String),
    /// A byte span computed for the rewrite was outside the content stream.
    #[error("content rewrite span {start}..{end} is outside the stream")]
    InvalidSpan {
        /// First byte of the rejected span.
        start: usize,
        /// Byte just past the rejected span.
        end: usize,
    },
    /// The rewritten content stream would exceed the addressable size.
    #[error("the rewritten content stream is too large")]
    ContentTooLarge,
    /// The document's reference graph exceeded the traversal caps.
    #[error("the document reference graph is too large to inspect safely")]
    ReferenceGraphTooLarge,
    /// The document's reference graph was cyclic or deeper than the cap.
    #[error("the document reference graph is malformed")]
    MalformedReferenceGraph,
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

/// Build the geometry-aware text model of one page.
///
/// The model is read-only and derived from the document's current effective
/// objects. Callers normally pass a document returned by a session load or by a
/// previous save/reparse.
pub fn text_blocks(document: &Document, page_index: usize) -> Result<PageTextModel, TextEditError> {
    let page = document.page(page_index)?;
    let fonts = load_fonts(document, &page)?;
    let content = document.page_content(page_index)?;
    let raw = scan_runs(&content, &fonts)?;
    Ok(build_model(page_index, &page, raw))
}

/// Replace the text of one run.
///
/// The other lines of the block keep their bytes; see the module documentation
/// for when the block is written again. The run's own font is reused only
/// when it is a simple, non-subset font that can encode the new text; otherwise
/// the bundled fallback font is embedded and [`ReplaceOutcome::font`] reports
/// it. Other content stream operators are preserved.
pub fn replace_run_text(
    document: &mut Document,
    page_index: usize,
    run_index: usize,
    new_text: &str,
) -> Result<ReplaceOutcome, TextEditError> {
    if new_text.trim().is_empty() {
        return Err(TextEditError::EmptyText);
    }
    let effective = effective_document(document)?;
    let model = text_blocks(&effective, page_index)?;
    let run_count = model.runs().count();
    let block = model
        .block_for_run(run_index)
        .ok_or(TextEditError::RunNotFound {
            index: run_index,
            runs: run_count,
        })?;
    let mut text = String::new();
    for (index, line) in block.lines.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        text.push_str(&join_pieces(
            &block.line_pieces(line),
            Some((run_index, new_text)),
        ));
    }
    let mut outcome = replace_block_lines(document, &effective, page_index, block, &text)?;
    outcome.new_text = new_text.to_owned();
    Ok(outcome)
}

/// Restyle the paragraph containing one run.
///
/// The lines stay as they are; one that no longer fits the page is wrapped.
/// The run identifies the target block; the supplied [`RunStyleOverride`]
/// applies to that block's re-emitted text. Existing text-showing operators in
/// the block are replaced and other content is preserved, matching
/// [`replace_run_text`]. The font family is not changed: the block keeps its
/// font resource, or the bundled fallback font when the existing font cannot
/// encode the text.
///
/// # Errors
///
/// Returns [`TextEditError::RunNotFound`] for an unknown run,
/// [`TextEditError::InvalidFontSize`] or [`TextEditError::InvalidStyle`] for an
/// invalid override, and the reflow and font errors of
/// [`replace_run_text`].
pub fn restyle_run_text(
    document: &mut Document,
    page_index: usize,
    run_index: usize,
    style: &RunStyleOverride,
) -> Result<ReplaceOutcome, TextEditError> {
    style.validate()?;
    let effective = effective_document(document)?;
    let model = text_blocks(&effective, page_index)?;
    let run_count = model.runs().count();
    let block = model
        .block_for_run(run_index)
        .ok_or(TextEditError::RunNotFound {
            index: run_index,
            runs: run_count,
        })?;
    let target = block.run(run_index).ok_or(TextEditError::RunNotFound {
        index: run_index,
        runs: run_count,
    })?;
    let lines: Vec<String> = block
        .lines
        .iter()
        .map(|line| block.line_text(line))
        .collect();
    let (length, room) = line_length_and_room(
        page_media_box(&effective.page(page_index)?),
        block.rect,
        target.turn,
    );
    rebuild_block(
        document,
        &effective,
        page_index,
        block,
        &lines,
        &target.text,
        room.max(length),
        Some(style),
    )
}

/// Write the edited text of a block, one line of text per line on the page.
fn replace_block_lines(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    block: &TextBlock,
    text: &str,
) -> Result<ReplaceOutcome, TextEditError> {
    let lines: Vec<String> = text
        .split(['\n', '\r'])
        .map(one_line)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return Err(TextEditError::EmptyText);
    }
    if let Some(outcome) = edit_lines_in_place(document, effective, page_index, block, &lines)? {
        return Ok(outcome);
    }
    let turn = block.runs.first().map_or(0, |run| run.turn);
    let (length, room) = line_length_and_room(
        page_media_box(&effective.page(page_index)?),
        block.rect,
        turn,
    );
    rebuild_block(
        document,
        effective,
        page_index,
        block,
        &lines,
        &lines.join(" "),
        room.max(length).max(4.0),
        None,
    )
}

/// Position number, in thousandths of the font size, that separates two words.
const WORD_GAP: f64 = 200.0;

/// Position number that separates two columns.
const COLUMN_GAP: f64 = 1000.0;

/// One glyph or one position number of a showing operator.
#[derive(Clone, Debug)]
struct ShowPiece {
    /// Characters it shows; a space for a number that separates words.
    text: String,
    /// The string bytes, empty for a number.
    bytes: Vec<u8>,
    /// The number, zero for a glyph.
    number: f64,
    /// Text space it takes, before horizontal scaling.
    advance: f64,
}

impl ShowPiece {
    fn is_gap(&self, size: f64) -> bool {
        self.bytes.is_empty() && -self.number >= size
    }
}

/// Split the showing operator of a run into its glyphs and numbers.
fn show_pieces(
    content: &[u8],
    run: &TextRun,
    font: &FontInfo,
) -> Result<Vec<ShowPiece>, TextEditError> {
    let span = content.get(run.show_start..run.show_end).unwrap_or(&[]);
    let operand = tokenize(span)?
        .pop()
        .and_then(|mut operator| operator.operands.pop());
    let items = match operand {
        Some(Operand::Array(items)) => items,
        Some(text) => vec![text],
        None => Vec::new(),
    };
    let mut pieces: Vec<ShowPiece> = Vec::new();
    let mut ends_in_space = true;
    for item in items {
        match item {
            Operand::Text(bytes) => {
                let whole = font.decode(&bytes);
                let first = pieces.len();
                let mut offset = 0;
                for (code, length) in font.code_units(&bytes) {
                    let end = (offset + length).min(bytes.len());
                    let glyph = &bytes[offset..end];
                    offset = end;
                    let mut advance = font.width_of_code(code) / 1000.0 * run.font_size;
                    advance += run.state.char_spacing;
                    if code == 32 {
                        advance += run.state.word_spacing;
                    }
                    pieces.push(ShowPiece {
                        text: font.decode(glyph),
                        bytes: glyph.to_vec(),
                        number: 0.0,
                        advance,
                    });
                }
                // Codes that only decode together stay together.
                if pieces[first..]
                    .iter()
                    .map(|piece| piece.text.as_str())
                    .collect::<String>()
                    != whole
                {
                    let advance = pieces[first..].iter().map(|piece| piece.advance).sum();
                    pieces.truncate(first);
                    pieces.push(ShowPiece {
                        text: whole.clone(),
                        bytes,
                        number: 0.0,
                        advance,
                    });
                }
                if let Some(last) = whole.chars().last() {
                    ends_in_space = last.is_whitespace();
                }
            }
            Operand::Number(number) => {
                let space = -number >= WORD_GAP && !ends_in_space;
                ends_in_space |= space;
                pieces.push(ShowPiece {
                    text: if space { " ".to_owned() } else { String::new() },
                    bytes: Vec::new(),
                    number,
                    advance: -number / 1000.0 * run.font_size,
                });
            }
            _ => {}
        }
    }
    Ok(pieces)
}

/// Operators that show `pieces` in the current font.
fn show_operators(pieces: &[ShowPiece]) -> String {
    let mut items = String::new();
    let mut bytes: Vec<u8> = Vec::new();
    let mut numbers = false;
    for piece in pieces {
        if piece.bytes.is_empty() {
            if !bytes.is_empty() {
                items.push_str(&format!("<{}> ", hex_encode(&bytes)));
                bytes.clear();
            }
            numbers = true;
            items.push_str(&format!("{:.4} ", piece.number));
        } else {
            bytes.extend_from_slice(&piece.bytes);
        }
    }
    if !bytes.is_empty() {
        items.push_str(&format!("<{}> ", hex_encode(&bytes)));
    }
    match (items.is_empty(), numbers) {
        (true, _) => String::new(),
        (_, true) => format!("[{}] TJ ", items.trim_end()),
        (_, false) => format!("{items}Tj "),
    }
}

/// How one showing operator changes: some glyphs stay before and after `middle`.
struct ShowEdit {
    before: Vec<ShowPiece>,
    middle: String,
    after: Vec<ShowPiece>,
    /// How far the end of the run moves, in user space.
    growth: f64,
}

/// Find the glyphs that stay when the words of a run become `words`.
///
/// A position number of a column takes up the difference when it can, so the
/// column after it stays in place. With `whole_column` every glyph up to the
/// next column is replaced, so a word never mixes two fonts.
fn plan_show_edit(
    pieces: &[ShowPiece],
    run: &TextRun,
    words: &str,
    metrics: &LayoutMetrics,
    whole_column: bool,
) -> Option<ShowEdit> {
    // Characters with single spaces, each with the pieces that show it.
    let mut old: Vec<(char, usize, usize)> = Vec::new();
    for (index, piece) in pieces.iter().enumerate() {
        if piece.is_gap(WORD_GAP)
            && let Some((' ', _, end)) = old.last_mut()
        {
            *end = index + 1;
        }
        for character in piece.text.chars() {
            if !character.is_whitespace() {
                old.push((character, index, index + 1));
            } else if let Some((' ', _, end)) = old.last_mut() {
                *end = index + 1;
            } else if !old.is_empty() {
                old.push((' ', index, index + 1));
            }
        }
    }
    if matches!(old.last(), Some((' ', ..))) {
        old.pop();
    }
    let new: Vec<char> = words.chars().collect();
    let shared = old.len().min(new.len());
    let mut head = (0..shared)
        .take_while(|index| old[*index].0 == new[*index])
        .count();
    let mut tail = (0..shared - head)
        .take_while(|index| old[old.len() - 1 - index].0 == new[new.len() - 1 - index])
        .count();
    let column = |(_, start, end): (char, usize, usize)| {
        pieces[start..end]
            .iter()
            .any(|piece| piece.is_gap(COLUMN_GAP))
    };
    // A glyph can show several characters; it stays or goes as a whole.
    while head > 0
        && ((head < old.len() && old[head].1 < old[head - 1].2)
            || (whole_column && !column(old[head - 1])))
    {
        head -= 1;
    }
    while tail > 0 && {
        let start = old.len() - tail;
        (start > 0 && old[start].1 < old[start - 1].2) || (whole_column && !column(old[start]))
    } {
        tail -= 1;
    }
    let start = match head {
        0 => old.first()?.1,
        _ => old[head - 1].2,
    };
    let end = match tail {
        0 => old.last()?.2,
        _ => old[old.len() - tail].1,
    };
    let middle: String = new[head..new.len() - tail].iter().collect();
    let gone: f64 = pieces
        .get(start..end)?
        .iter()
        .map(|piece| piece.advance)
        .sum();
    let mut change = metrics.shown_width(&middle, &run.state) - gone;
    let mut after = pieces[end..].to_vec();
    let needed = change / run.font_size * 1000.0;
    if let Some(gap) = after.iter_mut().find(|piece| piece.is_gap(COLUMN_GAP))
        && needed.is_finite()
        && needed <= -gap.number - COLUMN_GAP / 4.0
    {
        gap.number += needed;
        change = 0.0;
    }
    Some(ShowEdit {
        before: pieces[..start].to_vec(),
        middle,
        after,
        growth: change * run.state.horizontal_scale * run.state.scale.0,
    })
}

/// New words for one run; the other `removed` runs of its line lose theirs.
struct LineEdit<'a> {
    run: &'a TextRun,
    /// Empty when the run goes as well.
    text: String,
    removed: Vec<&'a TextRun>,
    /// Where the new words must end, along the line.
    limit: f64,
}

/// Find the smallest change that turns `line` into `text`.
///
/// Words in a separate column stay where they are when only another column
/// changed and the new words fit before it.
fn plan_line_edit<'a>(
    block: &'a TextBlock,
    line: &TextLine,
    text: &str,
    page_end: f64,
    end_with: impl Fn(&TextRun, &str) -> f64,
) -> Option<LineEdit<'a>> {
    let pieces = block.line_pieces(line);
    for (index, piece) in pieces.iter().enumerate() {
        let mut before = join_pieces(&pieces[..index], None);
        if piece.space && !before.is_empty() {
            before.push(' ');
        }
        let mut after = String::new();
        for next in &pieces[index + 1..] {
            if next.space {
                after.push(' ');
            }
            after.push_str(&next.words);
        }
        let run = piece.run;
        let own_place = pieces
            .get(index + 1)
            .is_none_or(|next| gap_between(run, next.run) >= run_height(run));
        // The words of a whole run went away; the others stay in place.
        if own_place && one_line(&format!("{before} {after}")) == text {
            return Some(LineEdit {
                run,
                text: String::new(),
                removed: Vec::new(),
                limit: page_end,
            });
        }
        let Some(words) = text
            .strip_prefix(before.as_str())
            .and_then(|rest| rest.strip_suffix(after.as_str()))
            .map(str::trim)
            .filter(|words| !words.is_empty())
        else {
            continue;
        };
        let limit = match pieces.get(index + 1) {
            None => page_end,
            Some(next) if own_place => run_extent(next.run).0 - run_height(run) * 0.25,
            Some(_) => continue,
        };
        if end_with(run, words) <= limit {
            return Some(LineEdit {
                run,
                text: words.to_owned(),
                removed: Vec::new(),
                limit,
            });
        }
    }
    let (first, rest) = pieces.split_first()?;
    Some(LineEdit {
        run: first.run,
        text: text.to_owned(),
        removed: rest.iter().map(|piece| piece.run).collect(),
        limit: page_end,
    })
}

/// Replace the strings of the changed lines and keep every other byte.
///
/// Returns `None` when that cannot show the text: the number of lines differs,
/// or a changed line is too long for the page.
fn edit_lines_in_place(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    block: &TextBlock,
    lines: &[String],
) -> Result<Option<ReplaceOutcome>, TextEditError> {
    if lines.len() != block.lines.len() {
        return Ok(None);
    }
    let page = effective.page(page_index)?;
    let media_box = page_media_box(&page);
    let fonts = load_fonts(effective, &page)?;
    let changed: Vec<(&TextLine, &String)> = block
        .lines
        .iter()
        .zip(lines)
        .filter(|(line, text)| block.line_text(line) != **text)
        .collect();
    let characters: BTreeSet<char> = changed
        .iter()
        .flat_map(|(_, text)| text.chars())
        .chain([' '])
        .filter(|character| !character.is_control())
        .collect();
    let content = effective.page_content(page_index)?;
    // The fallback font is only read for words the own font cannot write.
    let fallback = std::cell::OnceCell::new();
    let plan = |run: &TextRun, words: &str| -> Option<(ShowEdit, LayoutMetrics)> {
        let font = fonts.get(&run.font)?;
        let pieces = show_pieces(&content, run, font).ok()?;
        let metrics = LayoutMetrics::Existing(font.clone(), run.font_size);
        let edit = plan_show_edit(&pieces, run, words, &metrics, false)?;
        if edit.middle.is_empty() || font.can_encode(&edit.middle, "") {
            return Some((edit, metrics));
        }
        let fallback = fallback
            .get_or_init(|| {
                fallback_font()
                    .and_then(|ttf| FallbackFont::new(ttf, &characters))
                    .ok()
            })
            .clone()?;
        let metrics = LayoutMetrics::Fallback(fallback, run.font_size);
        let edit = plan_show_edit(&pieces, run, words, &metrics, true)?;
        Some((edit, metrics))
    };
    let end_with = |run: &TextRun, words: &str| {
        plan(run, words).map_or(f64::INFINITY, |(edit, _)| run_extent(run).1 + edit.growth)
    };

    let mut edits = Vec::new();
    for (line, text) in changed {
        let Some(first) = line.run_indices.first().and_then(|index| block.run(*index)) else {
            return Ok(None);
        };
        let (_, room) = line_length_and_room(media_box, first.rect, first.turn);
        // A line that already ran past the page may stay as long as it was.
        let line_end = line
            .run_indices
            .iter()
            .filter_map(|index| block.run(*index))
            .map(|run| run_extent(run).1)
            .fold(run_extent(first).0 + room, f64::max);
        let Some(edit) = plan_line_edit(block, line, text, line_end, end_with) else {
            return Ok(None);
        };
        // The rebuild reports a character that no font can write.
        if !edit.text.is_empty() && end_with(edit.run, &edit.text) > edit.limit + 0.01 {
            return Ok(None);
        }
        edits.push(edit);
    }

    let mut editor = PageEditor::new(effective, page_index)?;
    let mut embedded: Option<String> = None;
    let mut choice = None;
    let mut bytes = Vec::new();
    for edit in &edits {
        let run = edit.run;
        let mut replacement = format!(" {}", run.state.without_text());
        if !edit.text.is_empty() {
            let (show, metrics) =
                plan(run, &edit.text).ok_or_else(|| TextEditError::UnencodableText {
                    font: run.font.clone(),
                })?;
            let encoded = encode_line(&metrics, &show.middle)?;
            if matches!(metrics, LayoutMetrics::Fallback(..)) {
                let resource = match &embedded {
                    Some(name) => name.clone(),
                    None => {
                        let font_id = embed_fallback_font(document, &mut editor, &metrics)?;
                        let name = editor
                            .resource_name_for_font(font_id)
                            .ok_or(TextEditError::UnsupportedPage(page_index))?
                            .to_owned();
                        embedded = Some(name.clone());
                        name
                    }
                };
                let size = run.font_size;
                replacement.push_str(&format!(
                    "{}/{resource} {size:.4} Tf <{}> Tj /{} {size:.4} Tf {}",
                    show_operators(&show.before),
                    hex_encode(&encoded),
                    run.font,
                    show_operators(&show.after)
                ));
                choice = Some(FontChoice {
                    resource,
                    base_font: FALLBACK_BASE_FONT.to_owned(),
                    embedded: true,
                });
            } else {
                let mut pieces = show.before;
                if !encoded.is_empty() {
                    pieces.push(ShowPiece {
                        text: show.middle,
                        bytes: encoded,
                        number: 0.0,
                        advance: 0.0,
                    });
                }
                pieces.extend(show.after);
                replacement.push_str(&show_operators(&pieces));
                choice.get_or_insert_with(|| existing_choice(&fonts, run));
            }
        }
        bytes.push((run.show_start, run.show_end, replacement));
        for run in &edit.removed {
            let kept = format!(" {}", run.state.without_text());
            bytes.push((run.show_start, run.show_end, kept));
        }
    }
    let Some(font) = choice.or_else(|| block.runs.first().map(|run| existing_choice(&fonts, run)))
    else {
        return Ok(None);
    };
    if !bytes.is_empty() {
        check_operators(&bytes)?;
        let content = splice_spans(&content, bytes);
        commit_page_content(document, editor, content)?;
    }
    Ok(Some(ReplaceOutcome {
        page_index,
        block_index: block.index,
        new_text: lines.join(" "),
        lines: lines.len(),
        font,
    }))
}

/// Refuse operators with a number that no content stream can hold.
fn check_operators(spans: &[(usize, usize, String)]) -> Result<(), TextEditError> {
    let broken = spans
        .iter()
        .flat_map(|(_, _, operators)| operators.split_whitespace())
        .filter_map(|token| token.trim_matches(['[', ']']).parse::<f64>().ok())
        .any(|number| !number.is_finite());
    if broken {
        return Err(TextEditError::MalformedContent(
            "a text position or size is out of range".to_owned(),
        ));
    }
    Ok(())
}

/// The font a run already uses, as an outcome reports it.
fn existing_choice(fonts: &BTreeMap<String, FontInfo>, run: &TextRun) -> FontChoice {
    FontChoice {
        resource: run.font.clone(),
        base_font: fonts
            .get(&run.font)
            .map(|font| font.base_font.clone())
            .unwrap_or_default(),
        embedded: false,
    }
}

/// Store new page content as one stream and commit the staged resources.
fn commit_page_content(
    document: &mut Document,
    mut editor: PageEditor,
    data: Vec<u8>,
) -> Result<(), TextEditError> {
    let stream_id = allocate_ids(document, 1)?
        .first()
        .copied()
        .ok_or(TextEditError::ObjectSpaceExhausted)?;
    document.set_object(
        stream_id,
        Object::Stream {
            dictionary: Dictionary::new(),
            data,
        },
    )?;
    editor.set_contents(vec![stream_id]);
    editor.commit(document)
}

/// The line of the block that line `index` of `lines` replaces.
///
/// Unchanged lines before and after the edit keep their own place, so an added
/// line does not shift the indents below it.
fn replaced_line(old: &[String], lines: &[String], index: usize) -> usize {
    let same_end = old
        .iter()
        .rev()
        .zip(lines.iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    if lines.len() - index <= same_end {
        index + old.len() - lines.len()
    } else {
        index.min(old.len().saturating_sub(1))
    }
}

/// One line of a rebuilt block.
enum RebuiltLine {
    /// A line whose words did not change: its own operators, moved.
    Kept,
    /// New words, or a part of them that fits.
    Written(String),
}

/// Re-emit one block, wrapping each of `lines` at `target_width`.
///
/// Every show operator of `block` is replaced; the new text starts at the first
/// run, with its font, size and matrix. Without a `style`, a line whose
/// words did not change and that fits keeps its glyphs, fonts and spacing and
/// only moves. The text state that follows the block is put back.
#[allow(clippy::too_many_arguments)]
fn rebuild_block(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    block: &TextBlock,
    lines: &[String],
    reported_text: &str,
    target_width: f64,
    style: Option<&RunStyleOverride>,
) -> Result<ReplaceOutcome, TextEditError> {
    let anchor = block.runs.first().ok_or(TextEditError::EmptyText)?;
    let fonts = load_fonts(effective, &effective.page(page_index)?)?;
    let content = effective.page_content(page_index)?;
    let existing = fonts.get(&anchor.font);
    let old: Vec<String> = block
        .lines
        .iter()
        .map(|line| block.line_text(line))
        .collect();
    let runs_of = |line: usize| -> Vec<&TextRun> {
        block.lines.get(line).map_or_else(Vec::new, |line| {
            line.run_indices
                .iter()
                .filter_map(|index| block.run(*index))
                .collect()
        })
    };
    let first_run = |line: usize| runs_of(line).first().copied().unwrap_or(anchor);
    let keeps = |line: usize, text: &String| {
        let runs = runs_of(line);
        let length = runs
            .iter()
            .map(|run| run_extent(run).1)
            .fold(f64::NEG_INFINITY, f64::max)
            - run_extent(first_run(line)).0;
        style.is_none()
            && old.get(line) == Some(text)
            && length <= target_width + 0.01
            && runs
                .iter()
                .all(|run| run.state.ctm == anchor.state.ctm && fonts.contains_key(&run.font))
    };
    let sources: Vec<(usize, bool)> = lines
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let line = replaced_line(&old, lines, index);
            (line, keeps(line, text))
        })
        .collect();
    let paragraph = &lines
        .iter()
        .zip(&sources)
        .filter(|(_, (_, kept))| !kept)
        .map(|(line, _)| line.as_str())
        .collect::<Vec<_>>()
        .join(" ");

    let reuse = existing.is_some_and(|font| paragraph.is_empty() || font.can_encode(paragraph, ""));
    let font_size = style
        .and_then(|style| style.font_size)
        .unwrap_or(anchor.font_size);
    let metrics;
    let mut choice;
    if reuse {
        let font = existing.ok_or(TextEditError::UnencodableText {
            font: anchor.font.clone(),
        })?;
        metrics = LayoutMetrics::Existing(font.clone(), font_size);
        choice = FontChoice {
            resource: anchor.font.clone(),
            base_font: font.base_font.clone(),
            embedded: false,
        };
    } else {
        let ttf = fallback_font()?;
        let chars: BTreeSet<char> = paragraph
            .chars()
            .chain([' '])
            .filter(|character| !character.is_control())
            .collect();
        let fallback = FallbackFont::new(ttf, &chars)?;
        metrics = LayoutMetrics::Fallback(fallback, font_size);
        choice = FontChoice {
            resource: String::new(),
            base_font: FALLBACK_BASE_FONT.to_owned(),
            embedded: true,
        };
    }

    // Spacing comes from the style, or else from the line that is replaced.
    let state_of = |line: usize| {
        let mut state = first_run(line).state;
        if let Some(style) = style {
            state.char_spacing = style.character_spacing.unwrap_or(state.char_spacing);
            state.word_spacing = style.word_spacing.unwrap_or(state.word_spacing);
            state.horizontal_scale = style
                .horizontal_scaling
                .map_or(state.horizontal_scale, |percent| percent / 100.0);
        }
        state
    };
    let (along, across) = anchor.state.scale;
    let mut rebuilt: Vec<(usize, RebuiltLine)> = Vec::new();
    for (text, (line, kept)) in lines.iter().zip(&sources) {
        if *kept {
            rebuilt.push((*line, RebuiltLine::Kept));
            continue;
        }
        let state = state_of(*line);
        let scaling = match state.horizontal_scale.abs() {
            scaling if scaling > 0.001 => scaling,
            _ => 1.0,
        };
        let options = ReflowOptions {
            // Widths are measured in text space.
            target_width: target_width / (along * scaling),
            preserve_leading_whitespace: false,
            preserve_trailing_whitespace: false,
        };
        // Mirrored text runs backwards; wrapping needs its length.
        let measure = |character: char| {
            (metrics.shown_advance(character, &state) * font_size.signum()).max(0.0)
        };
        let adapter = crate::paragraph_edit::FnMetrics::new(measure);
        for part in reflow_paragraph(text, &options, &adapter, &EditLimits::default())? {
            rebuilt.push((*line, RebuiltLine::Written(part.text)));
        }
    }
    if rebuilt.is_empty() {
        return Err(TextEditError::EmptyText);
    }

    // Stage the content stream and any resources the chosen font needs.
    let mut editor = PageEditor::new(effective, page_index)?;
    if reuse {
        choice.resource = anchor.font.clone();
    } else {
        let font_id = embed_fallback_font(document, &mut editor, &metrics)?;
        choice.resource = editor
            .resource_name_for_font(font_id)
            .ok_or(TextEditError::UnsupportedPage(page_index))?
            .to_owned();
    }

    // Lines keep the distance they had; a single line gets the usual one.
    let baseline =
        |run: &TextRun| to_line_frame(run.turn, (f64::from(run.start.x), f64::from(run.start.y))).1;
    let usual = font_size * LINE_HEIGHT_FACTOR * across;
    let average = match block.runs.last() {
        Some(last) if block.lines.len() > 1 => {
            (baseline(anchor) - baseline(last)) / (block.lines.len() - 1) as f64
        }
        _ => usual,
    };
    let distance = |line: usize| {
        let own = match line {
            0 => average,
            _ => baseline(first_run(line - 1)) - baseline(first_run(line)),
        };
        let own = if own > 0.0 { own } else { average };
        let step = match style {
            Some(_) => (own * font_size / anchor.font_size).max(usual / LINE_HEIGHT_FACTOR * 0.8),
            None => own,
        };
        if step.is_finite() && step > 0.0 {
            step
        } else {
            usual
        }
    };

    let mut generated = format!(" {}", anchor.state.without_text());
    let mut spacing = String::new();
    let mut font = String::new();
    // Without a colour in the style every line keeps the colour it has.
    let own_colour = anchor.state.fill_operators(&content);
    let mut colour = own_colour.clone();
    let recolour = style.and_then(|style| style.fill_color);
    let mut set_state = |generated: &mut String, state: &ShowState, name: &str, size: f64| {
        let wanted = format!(
            "{:.4} Tc {:.4} Tw {:.4} Tz ",
            state.char_spacing,
            state.word_spacing,
            state.horizontal_scale * 100.0
        );
        if wanted != spacing {
            generated.push_str(&wanted);
            if spacing.is_empty() && style.is_some() {
                generated.push_str("0 Ts ");
            }
            if spacing.is_empty()
                && let Some([red, green, blue]) = recolour
            {
                colour = format!("{red:.4} {green:.4} {blue:.4} rg ");
                generated.push_str(&colour);
            }
            spacing = wanted;
        }
        let wanted = state.fill_operators(&content);
        if recolour.is_none() && wanted != colour {
            generated.push_str(&wanted);
            colour = wanted;
        }
        let wanted = format!("/{name} {size:.4} Tf ");
        if wanted != font {
            generated.push_str(&wanted);
            font = wanted;
        }
    };
    let first_start = run_extent(anchor).0;
    let line_total = rebuilt.len();
    // Distance of the current line below the first one, in user space.
    let mut below = 0.0;
    // Where text that follows on the same line continues.
    let mut line_end = None;
    for (index, (line, text)) in rebuilt.into_iter().enumerate() {
        if index > 0 {
            below += distance(line);
        }
        let first = first_run(line);
        match text {
            RebuiltLine::Kept => {
                let up = baseline(anchor) - below - baseline(first);
                for run in runs_of(line) {
                    let Some(own) = fonts.get(&run.font) else {
                        continue;
                    };
                    set_state(&mut generated, &run.state, &run.font, run.font_size);
                    let moved = Matrix::translate(0.0, up / run.state.scale.1);
                    // The matrix of a run is that of its first glyph.
                    let pieces = show_pieces(&content, run, own)?;
                    let glyphs = pieces
                        .iter()
                        .position(|piece| !piece.bytes.is_empty())
                        .unwrap_or(0);
                    generated.push_str(&format!(
                        "{} Tm {}",
                        matrix_operands(Matrix::multiply(moved, Matrix(run.matrix))),
                        show_operators(&pieces[glyphs..])
                    ));
                }
            }
            RebuiltLine::Written(mut shown) => {
                if index + 1 < line_total {
                    shown.push(' ');
                }
                let state = state_of(line);
                set_state(&mut generated, &state, &choice.resource, font_size);
                if line_total == 1 && block.lines.len() == 1 {
                    // A space or position number at the old end stays there.
                    let mut width = metrics.shown_width(&shown, &state) * state.horizontal_scale;
                    if let Some(run) = runs_of(line).last()
                        && let Some(own) = fonts.get(&run.font)
                    {
                        width += show_pieces(&content, run, own)?
                            .iter()
                            .rev()
                            .take_while(|piece| piece.text.trim().is_empty())
                            .map(|piece| piece.advance * run.state.horizontal_scale)
                            .sum::<f64>();
                    }
                    line_end = Some(Matrix::multiply(
                        Matrix::translate(width, 0.0),
                        Matrix(anchor.matrix),
                    ));
                }
                let offset =
                    Matrix::translate((run_extent(first).0 - first_start) / along, -below / across);
                generated.push_str(&format!(
                    "{} Tm <{}> Tj ",
                    matrix_operands(Matrix::multiply(offset, Matrix(anchor.matrix))),
                    hex_encode(&encode_line(&metrics, &shown)?)
                ));
            }
        }
    }
    if colour != own_colour {
        generated.push_str(&own_colour);
    }
    let state = &anchor.state;
    generated.push_str(&format!(
        "{:.4} Tc {:.4} Tw {:.4} Tz /{} {:.4} Tf {} Tm ",
        state.char_spacing,
        state.word_spacing,
        state.horizontal_scale * 100.0,
        anchor.font,
        anchor.font_size,
        matrix_operands(Matrix(state.line_matrix))
    ));

    // Text after the block can continue where a removed string ended.
    let last = block.runs.iter().map(|run| run.show_start).max();
    let spans: Vec<_> = block
        .runs
        .iter()
        .map(|run| {
            let (start, end) = run.state.span;
            let end = match line_end {
                Some(new) if Some(run.show_start) == last => {
                    text_offset(Matrix(run.state.line_matrix), new)
                }
                _ => end,
            };
            let (mut replacement, shift) = if run.index == anchor.index {
                (generated.clone(), end)
            } else {
                (format!(" {}", run.state.without_text()), end - start)
            };
            replacement.push_str(&run.state.shift_operator(shift, &run.font, run.font_size));
            (run.show_start, run.show_end, replacement)
        })
        .collect();
    check_operators(&spans)?;
    let content = splice_spans(&content, spans);
    commit_page_content(document, editor, content)?;

    Ok(ReplaceOutcome {
        page_index,
        block_index: block.index,
        new_text: reported_text.to_owned(),
        lines: line_total,
        font: choice,
    })
}

/// Insert a wrapped text box with a real appearance and the embedded fallback font.
///
/// Newlines in `text` start a new line; each paragraph is greedily wrapped to
/// the box width. The text is appended as a new content stream so existing page
/// content is untouched.
pub fn add_text_box(
    document: &mut Document,
    page_index: usize,
    rect: Rect,
    text: &str,
    font_size: f64,
    align: TextAlign,
) -> Result<TextPlacement, TextEditError> {
    if text.trim().is_empty() {
        return Err(TextEditError::EmptyText);
    }
    if !font_size.is_finite() || font_size <= 0.0 {
        return Err(TextEditError::InvalidFontSize(font_size));
    }
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return Err(TextEditError::InvalidRect("rectangle is degenerate"));
    }
    let effective = effective_document(document)?;
    let page = effective.page(page_index)?;
    if rect.x0() < page.media_box.left as f32
        || rect.y0() < page.media_box.bottom as f32
        || rect.x1() > page.media_box.right as f32
        || rect.y1() > page.media_box.top as f32
    {
        return Err(TextEditError::InvalidRect("rectangle leaves the page"));
    }

    let ttf = fallback_font()?;
    let chars: BTreeSet<char> = text
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    let fallback = FallbackFont::new(ttf, &chars)?;
    let metrics = LayoutMetrics::Fallback(fallback, font_size);
    let mut editor = PageEditor::new(&effective, page_index)?;
    let mut laid_out: Vec<(f64, String)> = Vec::new();
    let mut baseline = f64::from(rect.y1()) - font_size;
    for paragraph in text.split('\n') {
        let options = ReflowOptions {
            target_width: f64::from(rect.width()),
            preserve_leading_whitespace: false,
            preserve_trailing_whitespace: false,
        };
        let measure = |character: char| metrics.advance(character);
        let adapter = crate::paragraph_edit::FnMetrics::new(measure);
        let lines = reflow_paragraph(paragraph, &options, &adapter, &EditLimits::default())?;
        for line in lines {
            laid_out.push((baseline, line.text));
            baseline -= font_size * LINE_HEIGHT_FACTOR;
        }
    }
    if laid_out.is_empty() {
        return Err(TextEditError::EmptyText);
    }
    let font_id = embed_fallback_font(document, &mut editor, &metrics)?;
    let resource = editor
        .resource_name_for_font(font_id)
        .ok_or(TextEditError::UnsupportedPage(page_index))?
        .to_owned();

    let mut content = String::new();
    content.push_str("q\nBT\n0 g\n");
    content.push_str(&format!("/{} {:.4} Tf\n", resource, font_size));
    for (index, (line_baseline, line)) in laid_out.iter().enumerate() {
        let width = metrics.measure(line);
        let x = match align {
            TextAlign::Left => f64::from(rect.x0()),
            TextAlign::Center => {
                f64::from(rect.x0()) + (f64::from(rect.width()) - width).max(0.0) / 2.0
            }
            TextAlign::Right => f64::from(rect.x1()) - width.min(f64::from(rect.width())),
        };
        let mut shown = line.clone();
        if index + 1 < laid_out.len() {
            shown.push(' ');
        }
        let encoded = encode_line(&metrics, &shown)?;
        content.push_str(&format!(
            "1 0 0 1 {x:.4} {line_baseline:.4} Tm <{}> Tj\n",
            hex_encode(&encoded)
        ));
    }
    content.push_str("ET\nQ\n");

    let stream_id = allocate_ids(document, 1)?
        .first()
        .copied()
        .ok_or(TextEditError::ObjectSpaceExhausted)?;
    document.set_object(
        stream_id,
        Object::Stream {
            dictionary: Dictionary::new(),
            data: content.into_bytes(),
        },
    )?;
    let mut contents = effective.page(page_index)?.contents.clone();
    contents.push(stream_id);
    editor.set_contents(contents);
    editor.commit(document)?;

    Ok(TextPlacement {
        page_index,
        rect,
        lines: laid_out.len(),
        font: FontChoice {
            resource,
            base_font: FALLBACK_BASE_FONT.to_owned(),
            embedded: true,
        },
    })
}

/// The decoded pixel size of a PNG or JPEG image.
///
/// Signature placement fits an image inside its box by its own aspect ratio, so
/// it must know the pixel size before it builds a rectangle. The image is
/// decoded once here (and again when it is embedded), which also validates the
/// file and keeps malformed images from reaching the page.
///
/// # Errors
///
/// Returns the PNG/JPEG decoder error for a malformed or unsupported image.
pub fn image_dimensions(
    image_bytes: &[u8],
    format: ImageFormat,
) -> Result<(u32, u32), TextEditError> {
    let image = match format {
        ImageFormat::Png => ImageData::from_png(image_bytes)?,
        ImageFormat::Jpeg => ImageData::from_jpeg(image_bytes)?,
    };
    Ok((image.width, image.height))
}

/// Decode an image and place it in `rect` as an image XObject.
///
/// PNG is decoded to eight-bit greyscale or RGB samples (an alpha channel is
/// ignored for round A) and stored unfiltered. JPEG bytes are embedded
/// unchanged with `/Filter /DCTDecode`. The image is appended as a new content
/// stream and a new `/XObject` resource.
pub fn add_image(
    document: &mut Document,
    page_index: usize,
    rect: Rect,
    image_bytes: &[u8],
    format: ImageFormat,
) -> Result<ImagePlacement, TextEditError> {
    add_image_rotated(document, page_index, rect, image_bytes, format, 0)
}

/// Decode an image and place it in `rect`, pre-rotated for a page `/Rotate`.
///
/// This is [`add_image`] for a page whose own `/Rotate` is not zero. The
/// viewer rotates the whole page afterwards, so the image placement matrix is
/// pre-rotated by the inverse turn to keep the picture upright as viewed. On a
/// 90 or 270 degree page callers pass the PDF-space rectangle with the viewed
/// width and height transposed.
///
/// PNG alpha is written as a DeviceGray `/SMask` image XObject; a fully opaque
/// image writes none. JPEG bytes are embedded unchanged with `/Filter
/// /DCTDecode`.
///
/// # Errors
///
/// Returns the same decoded-image, rectangle and core errors as [`add_image`].
pub fn add_image_rotated(
    document: &mut Document,
    page_index: usize,
    rect: Rect,
    image_bytes: &[u8],
    format: ImageFormat,
    rotation: u16,
) -> Result<ImagePlacement, TextEditError> {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return Err(TextEditError::InvalidRect("rectangle is degenerate"));
    }
    let effective = effective_document(document)?;
    let page = effective.page(page_index)?;
    if rect.x0() < page.media_box.left as f32
        || rect.y0() < page.media_box.bottom as f32
        || rect.x1() > page.media_box.right as f32
        || rect.y1() > page.media_box.top as f32
    {
        return Err(TextEditError::InvalidRect("rectangle leaves the page"));
    }

    let image = match format {
        ImageFormat::Png => ImageData::from_png(image_bytes)?,
        ImageFormat::Jpeg => ImageData::from_jpeg(image_bytes)?,
    };
    let (pixel_width, pixel_height) = (image.width, image.height);
    let extra = usize::from(image.alpha.is_some());
    let ids = allocate_ids(document, 2 + extra)?;
    let image_id = ids[0];
    let smask_id = image.alpha.as_ref().map(|_| ids[1]);
    let dictionary = image_stream_dictionary(&image, smask_id);
    if let (Some(alpha), Some(smask_id)) = (image.alpha.as_ref(), smask_id) {
        document.set_object(
            smask_id,
            Object::Stream {
                dictionary: alpha_stream_dictionary(&image),
                data: alpha.clone(),
            },
        )?;
    }
    document.set_object(
        image_id,
        Object::Stream {
            dictionary,
            data: image.data,
        },
    )?;

    let mut editor = PageEditor::new(&effective, page_index)?;
    let resource = editor.ensure_xobject(image_id)?;
    let content = image_placement_content(rect, &resource, rotation);
    let stream_id = ids[1 + extra];
    document.set_object(
        stream_id,
        Object::Stream {
            dictionary: Dictionary::new(),
            data: content.into_bytes(),
        },
    )?;
    let mut contents = page.contents.clone();
    contents.push(stream_id);
    editor.set_contents(contents);
    editor.commit(document)?;

    Ok(ImagePlacement {
        page_index,
        rect,
        pixel_width,
        pixel_height,
        resource,
    })
}

/// One validated OCR word while the layer is being built.
struct OcrCandidate {
    text: String,
    x: f64,
    baseline: f64,
    size: f64,
    top: f64,
    bottom: f64,
}

/// The part of a page a viewer shows, and how far it turns it.
#[derive(Clone, Copy, Debug)]
struct DisplayFrame {
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
    /// Clockwise quarter turns of `/Rotate`. Text that reads upright on such a
    /// page is turned the same number of quarters counter-clockwise.
    turn: u8,
}

impl DisplayFrame {
    /// Read the CropBox, clipped to the MediaBox, and `/Rotate` of one page.
    fn of(document: &Document, page_index: usize) -> Result<Self, TextEditError> {
        let media = document.page(page_index)?.media_box;
        let crop = document
            .page_boxes(page_index)
            .map_or(media, |boxes| boxes.crop());
        let mut frame = Self {
            left: crop.left.max(media.left),
            bottom: crop.bottom.max(media.bottom),
            right: crop.right.min(media.right),
            top: crop.top.min(media.top),
            turn: (document.page_frame(page_index)?.rotation / 90 % 4) as u8,
        };
        if frame.right <= frame.left || frame.top <= frame.bottom {
            // PDF viewers ignore a CropBox that misses the page.
            (frame.left, frame.bottom) = (media.left, media.bottom);
            (frame.right, frame.top) = (media.right, media.top);
        }
        let (width, height) = frame.size();
        if width.is_finite() && height.is_finite() && width > 1.0 && height > 1.0 {
            Ok(frame)
        } else {
            Err(TextEditError::UnsupportedPage(page_index))
        }
    }

    /// Displayed width and height.
    fn size(self) -> (f64, f64) {
        let (width, height) = (self.right - self.left, self.top - self.bottom);
        if self.turn % 2 == 1 {
            (height, width)
        } else {
            (width, height)
        }
    }

    /// Map a displayed point, measured from the lower-left corner, to the page.
    fn to_page(self, x: f64, up: f64) -> (f64, f64) {
        match self.turn {
            1 => (self.right - up, self.bottom + x),
            2 => (self.right - x, self.top - up),
            3 => (self.left + up, self.top - x),
            _ => (self.left + x, self.bottom + up),
        }
    }
}

/// The width and height, in points, at which a viewer shows one page.
///
/// This is the CropBox clipped to the MediaBox, with the sides exchanged when
/// `/Rotate` is 90 or 270. [`OcrWordPlacement`] boxes are measured in it.
///
/// # Errors
///
/// Returns [`TextEditError::UnsupportedPage`] when the page has no usable area,
/// and the core error of a missing or damaged page.
pub fn displayed_page_size(
    document: &Document,
    page_index: usize,
) -> Result<(f64, f64), TextEditError> {
    Ok(DisplayFrame::of(&effective_document(document)?, page_index)?.size())
}

/// Apply recognized words to one page as an OCR text layer.
///
/// Word boxes are measured on the page as displayed (see
/// [`displayed_page_size`]), so words land on the scan even when the page is
/// cropped or turned.
///
/// [`OcrLayerMode::Searchable`] appends an invisible text run (`3 Tr`) for each
/// word and leaves the existing page content, including a scanned image,
/// untouched. The page becomes searchable and copyable but still looks like the
/// scan.
///
/// [`OcrLayerMode::Editable`] replaces the page's `/Contents` with a white
/// background and visible text runs at the recognized positions. The old image
/// is no longer drawn, so the words become real text blocks that Edit PDF can
/// select and change. Fidelity is approximate: the bundled Courier Prime face
/// is embedded and each word is placed on its OCR baseline.
///
/// Boxes are validated, clamped to the page and bounded: at most
/// [`MAX_OCR_WORDS`] words, [`MAX_OCR_WORD_CHARACTERS`] characters per word and
/// [`MAX_OCR_CHARACTERS`] characters per call. Empty words and boxes that clamp
/// away are skipped.
///
/// # Errors
///
/// Returns [`TextEditError::EmptyText`] when no usable word remains,
/// [`TextEditError::InvalidRect`] for a non-finite or degenerate box or an
/// exceeded bound, [`TextEditError::UnsupportedPage`] when the page or its
/// resources cannot be edited, and the font or core errors from embedding.
pub fn apply_ocr_text_layer(
    document: &mut Document,
    page_index: usize,
    words: &[OcrWordPlacement],
    mode: OcrLayerMode,
) -> Result<OcrLayerOutcome, TextEditError> {
    if words.is_empty() {
        return Err(TextEditError::EmptyText);
    }
    if words.len() > MAX_OCR_WORDS {
        return Err(TextEditError::InvalidRect("too many OCR words"));
    }
    let effective = effective_document(document)?;
    let page = effective.page(page_index)?;
    let frame = DisplayFrame::of(&effective, page_index)?;
    let (page_width, page_height) = frame.size();

    // Laid out as displayed: x from the left, baselines up from the bottom,
    // tops and bottoms down from the top. Mapped to the page when written.
    let mut candidates: Vec<OcrCandidate> = Vec::new();
    let mut characters = BTreeSet::new();
    let mut total_characters = 0usize;
    for word in words {
        let text = word.text.trim();
        if text.is_empty() {
            continue;
        }
        let count = text.chars().count();
        if count > MAX_OCR_WORD_CHARACTERS {
            return Err(TextEditError::InvalidRect("OCR word is too long"));
        }
        total_characters = total_characters.saturating_add(count);
        if total_characters > MAX_OCR_CHARACTERS {
            return Err(TextEditError::InvalidRect("too many OCR characters"));
        }
        let x = f64::from(word.x);
        let y = f64::from(word.y);
        let width = f64::from(word.width);
        let height = f64::from(word.height);
        if !x.is_finite() || !y.is_finite() || !width.is_finite() || !height.is_finite() {
            return Err(TextEditError::InvalidRect("OCR box is not finite"));
        }
        if width <= 0.0 || height <= 0.0 {
            return Err(TextEditError::InvalidRect("OCR box is degenerate"));
        }
        let x0 = x.max(0.0);
        let y0 = y.max(0.0);
        let x1 = (x + width).min(page_width);
        let y1 = (y + height).min(page_height);
        if x1 - x0 < 0.5 || y1 - y0 < 0.5 {
            continue;
        }
        let size = ((y1 - y0) * 0.9).clamp(4.0, 72.0);
        let baseline = page_height - y1 + size * 0.18;
        candidates.push(OcrCandidate {
            text: text.to_owned(),
            x: x0,
            baseline,
            size,
            top: y0,
            bottom: y1,
        });
        characters.extend(text.chars());
    }
    if candidates.is_empty() {
        return Err(TextEditError::EmptyText);
    }

    // Put words on shared lines so the text model's baseline sort cannot
    // reorder a line (for example putting a taller capital word first). Reading
    // order is top-to-bottom, then left-to-right.
    candidates.sort_by(|left, right| {
        left.top
            .partial_cmp(&right.top)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                left.x
                    .partial_cmp(&right.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    let mut lines: Vec<Vec<OcrCandidate>> = Vec::new();
    let mut line_top = f64::INFINITY;
    let mut line_bottom = f64::NEG_INFINITY;
    for word in candidates {
        let overlap = line_bottom.min(word.bottom) - line_top.max(word.top);
        let shorter = (line_bottom - line_top).min(word.bottom - word.top);
        if !lines.is_empty() && overlap >= shorter * 0.5 {
            line_top = line_top.min(word.top);
            line_bottom = line_bottom.max(word.bottom);
            if let Some(line) = lines.last_mut() {
                line.push(word);
            }
        } else {
            line_top = word.top;
            line_bottom = word.bottom;
            lines.push(vec![word]);
        }
    }
    let mut laid_out: Vec<(String, f64, f64, f64)> = Vec::new();
    for mut line in lines {
        line.sort_by(|left, right| {
            left.x
                .partial_cmp(&right.x)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut baselines: Vec<f64> = line.iter().map(|word| word.baseline).collect();
        baselines
            .sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
        let mut sizes: Vec<f64> = line.iter().map(|word| word.size).collect();
        sizes.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
        let baseline = baselines[baselines.len() / 2];
        let size = sizes[sizes.len() / 2];
        for word in line {
            laid_out.push((word.text, word.x, baseline, size));
        }
    }

    let ttf = fallback_font()?;
    let fallback = FallbackFont::new(ttf, &characters)?;
    let metrics = LayoutMetrics::Fallback(fallback, 12.0);
    let mut editor = PageEditor::new(&effective, page_index)?;
    let font_id = embed_fallback_font(document, &mut editor, &metrics)?;
    let resource = editor
        .resource_name_for_font(font_id)
        .ok_or(TextEditError::UnsupportedPage(page_index))?
        .to_owned();

    let mut content = String::new();
    if mode == OcrLayerMode::Editable {
        content.push_str("q\n1 1 1 rg\n");
        let media = page.media_box;
        content.push_str(&format!(
            "{:.4} {:.4} {:.4} {:.4} re\nf\nQ\n",
            media.left,
            media.bottom,
            media.width(),
            media.height()
        ));
    }
    content.push_str("q\nBT\n0 g\n");
    if mode == OcrLayerMode::Searchable {
        content.push_str("3 Tr\n");
    }
    for (text, x, baseline, size) in &laid_out {
        let encoded = encode_line(&metrics, text)?;
        let (x, y) = frame.to_page(*x, *baseline);
        content.push_str(&format!(
            "{} {x:.4} {y:.4} Tm\n/{resource} {size:.4} Tf\n<{}> Tj\n",
            turn_operands(frame.turn),
            hex_encode(&encoded)
        ));
    }
    content.push_str("ET\nQ\n");

    let stream_id = allocate_ids(document, 1)?
        .first()
        .copied()
        .ok_or(TextEditError::ObjectSpaceExhausted)?;
    document.set_object(
        stream_id,
        Object::Stream {
            dictionary: Dictionary::new(),
            data: content.into_bytes(),
        },
    )?;
    let mut contents = match mode {
        OcrLayerMode::Searchable => effective.page(page_index)?.contents.clone(),
        OcrLayerMode::Editable => Vec::new(),
    };
    contents.push(stream_id);
    editor.set_contents(contents);
    editor.commit(document)?;

    Ok(OcrLayerOutcome {
        page_index,
        words: laid_out.len(),
        mode,
        font: FontChoice {
            resource,
            base_font: FALLBACK_BASE_FONT.to_owned(),
            embedded: true,
        },
    })
}

// ---------------------------------------------------------------------------
// Object enumeration, move, and delete
// ---------------------------------------------------------------------------

/// Maximum absolute move delta in default user space units.
const MAX_MOVE_DELTA: f64 = 1_000_000.0;
/// Maximum accepted resize scale in either axis.
const MAX_SCALE: f64 = 1000.0;
/// Maximum coordinate accepted after a move.
const MAX_COORDINATE: f64 = 1_000_000_000.0;
/// Maximum depth walked while counting references to an image XObject.
const MAX_REFERENCE_DEPTH: usize = 64;
/// Maximum number of objects walked while counting image references.
const MAX_REFERENCE_OBJECTS: usize = 200_000;
/// Longest text preview returned by [`list_objects`], in characters.
const MAX_PREVIEW_CHARS: usize = 80;

/// List the selectable text blocks and image XObjects of one page.
///
/// Text blocks come first, in [`PageTextModel`] reading order, followed by the
/// image XObjects drawn directly by the page content stream in content order.
/// Images inside a `/Form` XObject and inline images are not enumerated in this
/// round; `Do` operators whose resource is not an image are ignored.
///
/// The returned rectangles are in default user space. A text rectangle is the
/// union of its run rectangles; an image rectangle is the image's unit square
/// transformed by the content-stream matrix in effect at its `Do` operator.
///
/// Identifiers are derived from the current page state; see [`PageObject`] for
/// the exact stability contract. Re-list after every edit.
pub fn list_objects(
    document: &Document,
    page_index: usize,
) -> Result<Vec<PageObject>, ObjectEditError> {
    let effective = effective_document(document)?;
    let model = text_blocks(&effective, page_index)?;
    let mut objects = Vec::with_capacity(model.blocks.len());
    for block in &model.blocks {
        objects.push(PageObject {
            page: page_index,
            id: text_object_id(block.index),
            kind: ObjectKind::TextBlock,
            rect: block.rect,
            text_preview: block_preview(block),
        });
    }
    for image in scan_images(&effective, page_index)? {
        objects.push(PageObject {
            page: page_index,
            id: image.id(),
            kind: ObjectKind::Image,
            rect: image.rect,
            text_preview: String::new(),
        });
    }
    Ok(objects)
}

/// Move one existing text block or image XObject by `(dx, dy)`.
///
/// # Text blocks
///
/// The block's placement operators are rewritten in place: every `Tm` that
/// positions the block is translated, and a block positioned only by relative
/// `Td`/`TD` operators or by the default text matrix gets one translated `Td`.
/// The text, fonts, colours, clips, marked content and every other block are
/// left byte-identical. A block whose text object also contains visible text
/// outside the block is rejected with [`ObjectEditError::SharedTextObject`]
/// rather than risking unrelated content.
///
/// # Images
///
/// The translation is added to the `cm` that places the image immediately
/// before its `Do`, inside the draw's existing `q`/`Q` pair. Only that draw
/// moves; other images, including other usages of the same XObject, keep their
/// placement. A draw inside a text object, without its own `q`/`Q` pair, sharing
/// its placement matrix with another draw, or under a scaled or rotated parent
/// transform is rejected as unsupported rather than moved by an approximate
/// amount.
///
/// A move that would leave the page entirely is rejected with
/// [`ObjectEditError::MoveOutOfBounds`]. Both coordinates of the delta must be
/// finite; their absolute values may not exceed 1,000,000 units.
pub fn move_object(
    document: &mut Document,
    page_index: usize,
    id: &str,
    dx: f64,
    dy: f64,
) -> Result<(), ObjectEditError> {
    validate_delta(dx, dy)?;
    let parsed = parse_object_id(id, page_index)?;
    let effective = effective_document(document)?;
    let page = effective.page(page_index)?;
    let media_box = page_media_box(&page);
    match parsed {
        ParsedObjectId::Text(block_index) => move_text_block(
            document,
            &effective,
            page_index,
            media_box,
            block_index,
            dx,
            dy,
        ),
        ParsedObjectId::Image {
            resource,
            occurrence,
        } => move_image(
            document,
            &effective,
            page_index,
            media_box,
            (&resource, occurrence),
            dx,
            dy,
        ),
    }
}

/// Resize one existing text block or image XObject by `(sx, sy)`.
///
/// # Text blocks
///
/// Text reflows: the scale along the lines changes the wrap width, up to the
/// page edge, and the font size stays the same. That scale is `sx`, or `sy` for
/// text turned a quarter or three quarters; the other scale is ignored. The
/// block is written again as [`replace_object`] does, so the same font rules
/// apply and turned text keeps its direction.
///
/// # Images
///
/// The placement `cm` is rewritten in place. For `[a b c d e f]` the axes become
/// `[a*sx b*sx c*sy d*sy]` and the translation `e f` is kept, so an ordinary
/// axis-aligned image box scales about its lower-left origin. Rotation or shear
/// already present in the matrix is kept on the same axis vectors; a uniform
/// scale preserves the angle, while an anisotropic scale changes it exactly as
/// scaling the box would.
///
/// # Fail-closed rules
///
/// An image draw inside a text object, an image without its own placement matrix, a shared placement,
/// an image outside a `q`/`Q` pair and a non-identity parent transform are
/// [`ObjectEditError::UnsupportedContent`]. Both scales must be finite and in
/// `(0, 1000]`; a resize that would leave the page entirely is
/// [`ObjectEditError::ResizeOutOfBounds`].
pub fn resize_object(
    document: &mut Document,
    page_index: usize,
    id: &str,
    sx: f64,
    sy: f64,
) -> Result<(), ObjectEditError> {
    validate_scale(sx, sy)?;
    let parsed = parse_object_id(id, page_index)?;
    let effective = effective_document(document)?;
    let page = effective.page(page_index)?;
    let media_box = page_media_box(&page);
    match parsed {
        ParsedObjectId::Text(block_index) => resize_text_block(
            document,
            &effective,
            page_index,
            media_box,
            block_index,
            sx,
            sy,
        ),
        ParsedObjectId::Image {
            resource,
            occurrence,
        } => resize_image(
            document,
            &effective,
            page_index,
            media_box,
            (&resource, occurrence),
            sx,
            sy,
        ),
    }
}

/// Replace the contents of one existing text block or image XObject.
///
/// # Text blocks
///
/// The whole block is rebuilt through the T-0233 reflow and font path at its
/// existing width. Line breaks in the replacement separate paragraphs and are
/// joined by one space. The block's first run is the anchor for baseline and
/// font size; the run's own font is reused only when it can encode the new
/// text, otherwise the bundled fallback font is embedded.
///
/// # Images
///
/// The new PNG or JPEG is decoded and written into the existing image XObject:
/// the resource name and the `Do` placement stay byte-identical, while
/// `Width`, `Height`, `ColorSpace`, `BitsPerComponent`, `/Filter` and the pixel
/// bytes come from the replacement.
///
/// # Fail-closed rules
///
/// A payload whose variant does not match the target's kind is
/// [`ObjectEditError::ReplacementKindMismatch`]. An image whose XObject has
/// more than one usage or reference, or whose page resource / XObject
/// dictionary is shared with another page, is
/// [`ObjectEditError::SharedImageResource`]. An image stored directly in the
/// resource dictionary has no stable object to replace and is
/// [`ObjectEditError::UnsupportedContent`]. Decoder failures surface as
/// [`TextEditError::Png`] / [`TextEditError::Jpeg`] through
/// [`ObjectEditError::Text`].
pub fn replace_object(
    document: &mut Document,
    page_index: usize,
    id: &str,
    replacement: ObjectReplacement<'_>,
) -> Result<ObjectReplaceOutcome, ObjectEditError> {
    let parsed = parse_object_id(id, page_index)?;
    let effective = effective_document(document)?;
    match (parsed, replacement) {
        (ParsedObjectId::Text(block_index), ObjectReplacement::Text(text)) => {
            let outcome =
                replace_text_block(document, &effective, page_index, block_index, text, None)?;
            Ok(ObjectReplaceOutcome {
                page_index,
                id: id.to_owned(),
                kind: ObjectKind::TextBlock,
                text_lines: Some(outcome.lines),
                pixel_width: None,
                pixel_height: None,
            })
        }
        (
            ParsedObjectId::Image {
                resource,
                occurrence,
            },
            ObjectReplacement::Image { bytes, format },
        ) => {
            let (pixel_width, pixel_height) = replace_image(
                document, &effective, page_index, &resource, occurrence, bytes, format,
            )?;
            Ok(ObjectReplaceOutcome {
                page_index,
                id: id.to_owned(),
                kind: ObjectKind::Image,
                text_lines: None,
                pixel_width: Some(pixel_width),
                pixel_height: Some(pixel_height),
            })
        }
        _ => Err(ObjectEditError::ReplacementKindMismatch),
    }
}

/// Replace the text of a block, one line of `text` per line on the page.
///
/// Start from [`TextBlock::text`]: a line that is still the same keeps its
/// bytes. Added words stay on their line instead of wrapping at the block's old
/// width; a line that is too long for the page wraps at the page edge. Use
/// [`resize_object`] to choose a narrower width deliberately.
///
/// # Errors
///
/// Returns [`ObjectEditError::ObjectNotFound`] for an unknown block,
/// [`ObjectEditError::Text`] for empty text or a reflow/font failure, and the
/// core errors of the write path.
pub fn replace_text_block_inline(
    document: &mut Document,
    page_index: usize,
    block_index: usize,
    text: &str,
) -> Result<ReplaceOutcome, ObjectEditError> {
    if text.trim().is_empty() {
        return Err(TextEditError::EmptyText.into());
    }
    let effective = effective_document(document)?;
    let model = text_blocks(&effective, page_index)?;
    let block = model
        .blocks
        .iter()
        .find(|block| block.index == block_index)
        .ok_or_else(|| ObjectEditError::ObjectNotFound {
            page: page_index,
            id: text_object_id(block_index),
        })?;
    Ok(replace_block_lines(
        document, &effective, page_index, block, text,
    )?)
}

/// Delete one existing text block or image XObject.
///
/// # Text blocks
///
/// Every text object fully owned by the block is removed, including its `BT`
/// and `ET` operators, so no show or positioning operator from the block
/// survives. Surrounding marked content, graphics state, clips and every other
/// block are preserved. A shared text object is rejected with
/// [`ObjectEditError::SharedTextObject`].
///
/// # Images
///
/// The `Do` usage is removed. When this was the only usage of the image XObject
/// in the document and neither the page resources nor the `/XObject`
/// dictionary is shared with another page, the resource entry is removed and
/// the XObject is replaced with `null`, leaving no orphan object. A shared
/// image keeps its object and resource entry; only this page's usage is
/// removed.
///
/// Deleting a text block does not remove its font resources, because a font can
/// be shared with content that is still present.
pub fn delete_object(
    document: &mut Document,
    page_index: usize,
    id: &str,
) -> Result<(), ObjectEditError> {
    let parsed = parse_object_id(id, page_index)?;
    let effective = effective_document(document)?;
    match parsed {
        ParsedObjectId::Text(block_index) => {
            delete_text_block(document, &effective, page_index, block_index)
        }
        ParsedObjectId::Image {
            resource,
            occurrence,
        } => delete_image(document, &effective, page_index, &resource, occurrence),
    }
}

/// A parsed object identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ParsedObjectId {
    /// A text block index.
    Text(usize),
    /// An image resource name and occurrence index.
    Image {
        /// Resource name without the leading slash.
        resource: String,
        /// Zero-based occurrence of a `Do` naming the resource.
        occurrence: usize,
    },
}

/// Build the stable identifier of a text block.
fn text_object_id(block_index: usize) -> String {
    format!("text:{block_index}")
}

/// Build the stable identifier of an image usage.
fn image_object_id(resource: &str, occurrence: usize) -> String {
    format!("image:{resource}:{occurrence}")
}

/// Parse an object identifier, rejecting unknown prefixes and empty names.
fn parse_object_id(id: &str, page_index: usize) -> Result<ParsedObjectId, ObjectEditError> {
    if let Some(index) = id.strip_prefix("text:") {
        let block_index = index
            .parse::<usize>()
            .map_err(|_| ObjectEditError::InvalidObjectId {
                page: page_index,
                id: id.to_owned(),
            })?;
        return Ok(ParsedObjectId::Text(block_index));
    }
    if let Some(rest) = id.strip_prefix("image:") {
        let (resource, occurrence) =
            rest.rsplit_once(':')
                .ok_or_else(|| ObjectEditError::InvalidObjectId {
                    page: page_index,
                    id: id.to_owned(),
                })?;
        if resource.is_empty() {
            return Err(ObjectEditError::InvalidObjectId {
                page: page_index,
                id: id.to_owned(),
            });
        }
        let occurrence =
            occurrence
                .parse::<usize>()
                .map_err(|_| ObjectEditError::InvalidObjectId {
                    page: page_index,
                    id: id.to_owned(),
                })?;
        return Ok(ParsedObjectId::Image {
            resource: resource.to_owned(),
            occurrence,
        });
    }
    Err(ObjectEditError::InvalidObjectId {
        page: page_index,
        id: id.to_owned(),
    })
}

/// Build a bounded single-line preview from a text block's runs.
fn block_preview(block: &TextBlock) -> String {
    let joined = one_line(&block.text());
    let mut preview = String::new();
    for (index, character) in joined.chars().enumerate() {
        if index == MAX_PREVIEW_CHARS {
            preview.push('…');
            break;
        }
        preview.push(character);
    }
    preview
}

/// Convert a core page's media box into the edit crate's rectangle.
fn page_media_box(page: &pdfxi_core::Page) -> Rect {
    Rect::saturating(
        page.media_box.left as f32,
        page.media_box.bottom as f32,
        page.media_box.right as f32,
        page.media_box.top as f32,
    )
}

/// Reject a move delta that is not finite or is implausibly large.
fn validate_delta(dx: f64, dy: f64) -> Result<(), ObjectEditError> {
    if !dx.is_finite() || !dy.is_finite() {
        return Err(ObjectEditError::NonFiniteDelta);
    }
    if dx.abs() > MAX_MOVE_DELTA || dy.abs() > MAX_MOVE_DELTA {
        return Err(ObjectEditError::DeltaOutOfRange { dx, dy });
    }
    Ok(())
}

/// Translate a rectangle, rejecting non-finite or out-of-range coordinates.
fn translate_rect(rect: Rect, dx: f64, dy: f64) -> Result<Rect, ObjectEditError> {
    let coordinates = [
        f64::from(rect.x0()) + dx,
        f64::from(rect.y0()) + dy,
        f64::from(rect.x1()) + dx,
        f64::from(rect.y1()) + dy,
    ];
    if coordinates
        .iter()
        .any(|value| !value.is_finite() || value.abs() > MAX_COORDINATE)
    {
        return Err(ObjectEditError::CoordinateOutOfRange);
    }
    Ok(Rect::saturating(
        coordinates[0] as f32,
        coordinates[1] as f32,
        coordinates[2] as f32,
        coordinates[3] as f32,
    ))
}

/// Return `true` when any part of `rect` lies on the page.
fn rect_on_page(media_box: Rect, rect: Rect) -> bool {
    media_box.intersects(&rect) || media_box.contains_rect(&rect)
}

/// Reject a resize scale that is not finite, positive or within range.
fn validate_scale(sx: f64, sy: f64) -> Result<(), ObjectEditError> {
    if !sx.is_finite()
        || !sy.is_finite()
        || sx <= 0.0
        || sy <= 0.0
        || sx > MAX_SCALE
        || sy > MAX_SCALE
    {
        return Err(ObjectEditError::InvalidScale { sx, sy });
    }
    Ok(())
}

/// Rewrite one page's content into a new unfiltered stream.
fn rewrite_page_content(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    content: Vec<u8>,
) -> Result<(), ObjectEditError> {
    let mut editor = PageEditor::new(effective, page_index)?;
    let stream_id = allocate_ids(document, 1)?
        .first()
        .copied()
        .ok_or(TextEditError::ObjectSpaceExhausted)?;
    document.set_object(
        stream_id,
        Object::Stream {
            dictionary: Dictionary::new(),
            data: content,
        },
    )?;
    editor.set_contents(vec![stream_id]);
    editor.commit(document)?;
    Ok(())
}

/// Move a text block by rewriting only the placement operators that own it.
fn move_text_block(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    media_box: Rect,
    block_index: usize,
    dx: f64,
    dy: f64,
) -> Result<(), ObjectEditError> {
    let model = text_blocks(effective, page_index)?;
    let block = model
        .blocks
        .iter()
        .find(|block| block.index == block_index)
        .ok_or_else(|| ObjectEditError::ObjectNotFound {
            page: page_index,
            id: text_object_id(block_index),
        })?;
    let moved = translate_rect(block.rect, dx, dy)?;
    if !rect_on_page(media_box, moved) {
        return Err(ObjectEditError::MoveOutOfBounds { page: page_index });
    }

    let content = effective.page_content(page_index)?;
    let fonts = load_fonts(effective, &effective.page(page_index)?)?;
    let text_objects = scan_text_objects(&content, &fonts, &model)?;
    let edits = plan_text_move(&text_objects, block_index, dx, dy)?;
    let rewritten = apply_edits(&content, edits)?;
    rewrite_page_content(document, effective, page_index, rewritten)
}

/// Resize a text block by changing its wrap width and reflowing its text.
fn resize_text_block(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    media_box: Rect,
    block_index: usize,
    sx: f64,
    sy: f64,
) -> Result<(), ObjectEditError> {
    let model = text_blocks(effective, page_index)?;
    let block = model
        .blocks
        .iter()
        .find(|block| block.index == block_index)
        .ok_or_else(|| ObjectEditError::ObjectNotFound {
            page: page_index,
            id: text_object_id(block_index),
        })?;
    // Text boxes reflow: only the drag along the lines counts, and a drag
    // across them does not scale glyphs.
    let turned = block.runs.first().is_some_and(|run| run.turn % 2 == 1);
    let scale = if turned { sy } else { sx };
    let turn = block.runs.first().map_or(0, |run| run.turn);
    let (length, available) = line_length_and_room(media_box, block.rect, turn);
    let target_width = (length * scale).min(available).max(4.0);
    if !target_width.is_finite() || available < 4.0 {
        return Err(ObjectEditError::ResizeOutOfBounds { page: page_index });
    }
    let paragraph = block
        .lines
        .iter()
        .map(|line| {
            line.run_indices
                .iter()
                .filter_map(|index| block.run(*index))
                .map(|run| run.text.as_str())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ");
    if paragraph.trim().is_empty() {
        return Err(TextEditError::EmptyText.into());
    }
    replace_text_block(
        document,
        effective,
        page_index,
        block_index,
        &paragraph,
        Some(target_width),
    )?;
    Ok(())
}

/// Move one image usage by wrapping that `Do` in a translated graphics state.
fn move_image(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    media_box: Rect,
    target: (&str, usize),
    dx: f64,
    dy: f64,
) -> Result<(), ObjectEditError> {
    let (resource, occurrence) = target;
    let images = scan_images(effective, page_index)?;
    let image = images
        .iter()
        .find(|image| image.resource == resource && image.occurrence == occurrence)
        .ok_or_else(|| ObjectEditError::ObjectNotFound {
            page: page_index,
            id: image_object_id(resource, occurrence),
        })?;
    if image.in_text_object {
        return Err(ObjectEditError::UnsupportedContent(
            "an image draw inside a text object cannot be moved safely".to_owned(),
        ));
    }
    let Some(placement) = image.placement_cm.as_ref() else {
        return Err(ObjectEditError::UnsupportedContent(
            "an image without its own placement matrix cannot be moved safely".to_owned(),
        ));
    };
    if image.cm_shared {
        return Err(ObjectEditError::UnsupportedContent(
            "the image shares its placement matrix with another draw".to_owned(),
        ));
    }
    if !image.wrapped {
        return Err(ObjectEditError::UnsupportedContent(
            "an image outside a q/Q pair cannot be moved safely".to_owned(),
        ));
    }
    if !linear_identity(placement.prior_ctm) {
        return Err(ObjectEditError::UnsupportedContent(
            "an image under a scaled or rotated parent transform cannot be moved safely".to_owned(),
        ));
    }
    let moved = translate_rect(image.rect, dx, dy)?;
    if !rect_on_page(media_box, moved) {
        return Err(ObjectEditError::MoveOutOfBounds { page: page_index });
    }

    let content = effective.page_content(page_index)?;
    let values = placement.values;
    let replacement = format!(
        "{} {} {} {} {} {} cm",
        format_number(values[0])?,
        format_number(values[1])?,
        format_number(values[2])?,
        format_number(values[3])?,
        format_number(values[4] + dx)?,
        format_number(values[5] + dy)?,
    );
    let edits = vec![ByteEdit {
        start: placement.start,
        end: placement.end,
        replacement: replacement.into_bytes(),
    }];
    let rewritten = apply_edits(&content, edits)?;
    rewrite_page_content(document, effective, page_index, rewritten)
}

/// Resize one image usage by scaling its placement matrix about its origin.
fn resize_image(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    media_box: Rect,
    target: (&str, usize),
    sx: f64,
    sy: f64,
) -> Result<(), ObjectEditError> {
    let (resource, occurrence) = target;
    let images = scan_images(effective, page_index)?;
    let image = images
        .iter()
        .find(|image| image.resource == resource && image.occurrence == occurrence)
        .ok_or_else(|| ObjectEditError::ObjectNotFound {
            page: page_index,
            id: image_object_id(resource, occurrence),
        })?;
    if image.in_text_object {
        return Err(ObjectEditError::UnsupportedContent(
            "an image draw inside a text object cannot be resized safely".to_owned(),
        ));
    }
    let Some(placement) = image.placement_cm.as_ref() else {
        return Err(ObjectEditError::UnsupportedContent(
            "an image without its own placement matrix cannot be resized safely".to_owned(),
        ));
    };
    if image.cm_shared {
        return Err(ObjectEditError::UnsupportedContent(
            "the image shares its placement matrix with another draw".to_owned(),
        ));
    }
    if !image.wrapped {
        return Err(ObjectEditError::UnsupportedContent(
            "an image outside a q/Q pair cannot be resized safely".to_owned(),
        ));
    }
    if !linear_identity(placement.prior_ctm) {
        return Err(ObjectEditError::UnsupportedContent(
            "an image under a scaled or rotated parent transform cannot be resized safely"
                .to_owned(),
        ));
    }

    let values = placement.values;
    let scaled = [
        values[0] * sx,
        values[1] * sx,
        values[2] * sy,
        values[3] * sy,
        values[4],
        values[5],
    ];
    if scaled
        .iter()
        .any(|value| !value.is_finite() || value.abs() > MAX_COORDINATE)
    {
        return Err(ObjectEditError::CoordinateOutOfRange);
    }
    let new_ctm = Matrix::multiply(Matrix(scaled), placement.prior_ctm);
    let rect = unit_square_rect(new_ctm);
    let coordinates = [
        f64::from(rect.x0()),
        f64::from(rect.y0()),
        f64::from(rect.x1()),
        f64::from(rect.y1()),
    ];
    if coordinates
        .iter()
        .any(|value| !value.is_finite() || value.abs() > MAX_COORDINATE)
    {
        return Err(ObjectEditError::CoordinateOutOfRange);
    }
    if !rect_on_page(media_box, rect) {
        return Err(ObjectEditError::ResizeOutOfBounds { page: page_index });
    }

    let content = effective.page_content(page_index)?;
    let replacement = format!(
        "{} {} {} {} {} {} cm",
        format_number(scaled[0])?,
        format_number(scaled[1])?,
        format_number(scaled[2])?,
        format_number(scaled[3])?,
        format_number(scaled[4])?,
        format_number(scaled[5])?,
    );
    let edits = vec![ByteEdit {
        start: placement.start,
        end: placement.end,
        replacement: replacement.into_bytes(),
    }];
    let rewritten = apply_edits(&content, edits)?;
    rewrite_page_content(document, effective, page_index, rewritten)
}

/// Delete a text block by removing every text object it fully owns.
fn delete_text_block(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    block_index: usize,
) -> Result<(), ObjectEditError> {
    let model = text_blocks(effective, page_index)?;
    if !model.blocks.iter().any(|block| block.index == block_index) {
        return Err(ObjectEditError::ObjectNotFound {
            page: page_index,
            id: text_object_id(block_index),
        });
    }
    let content = effective.page_content(page_index)?;
    let fonts = load_fonts(effective, &effective.page(page_index)?)?;
    let text_objects = scan_text_objects(&content, &fonts, &model)?;
    let targets: Vec<&TextObjectInfo> = text_objects
        .iter()
        .filter(|object| object.owners.contains(&block_index))
        .collect();
    if targets.is_empty() {
        return Err(ObjectEditError::UnsupportedContent(
            "the text block has no locatable text object".to_owned(),
        ));
    }
    for object in &targets {
        if object.owners.len() > 1 || object.owners.contains(&usize::MAX) {
            return Err(ObjectEditError::SharedTextObject { block_index });
        }
    }
    let mut edits = Vec::with_capacity(targets.len());
    for object in targets {
        edits.push(ByteEdit {
            start: object.bt_start,
            end: object.et_end,
            replacement: Vec::new(),
        });
    }
    let rewritten = apply_edits(&content, edits)?;
    rewrite_page_content(document, effective, page_index, rewritten)
}

/// Delete one image usage and, when unshared, its resource entry and object.
fn delete_image(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    resource: &str,
    occurrence: usize,
) -> Result<(), ObjectEditError> {
    let images = scan_images(effective, page_index)?;
    let image = images
        .iter()
        .find(|image| image.resource == resource && image.occurrence == occurrence)
        .ok_or_else(|| ObjectEditError::ObjectNotFound {
            page: page_index,
            id: image_object_id(resource, occurrence),
        })?;
    if image.in_text_object {
        return Err(ObjectEditError::UnsupportedContent(
            "an image draw inside a text object cannot be deleted safely".to_owned(),
        ));
    }

    let content = effective.page_content(page_index)?;
    let rewritten = apply_edits(
        &content,
        vec![ByteEdit {
            start: image.do_start,
            end: image.do_end,
            replacement: Vec::new(),
        }],
    )?;

    let mut editor = PageEditor::new(effective, page_index)?;
    let mut detach = image.object.is_none();
    if let Some(image_id) = image.object {
        let references = reference_count(effective, image_id)?;
        let usages = image_usage_count(effective, image_id)?;
        let shared_dictionaries = page_resource_dictionary_shared(effective, page_index)?;
        detach = references <= 1 && usages <= 1 && !shared_dictionaries;
    }
    if detach {
        editor.remove_xobject(resource);
    }

    let stream_id = allocate_ids(document, 1)?
        .first()
        .copied()
        .ok_or(TextEditError::ObjectSpaceExhausted)?;
    document.set_object(
        stream_id,
        Object::Stream {
            dictionary: Dictionary::new(),
            data: rewritten,
        },
    )?;
    editor.set_contents(vec![stream_id]);
    editor.commit(document)?;
    if detach && let Some(image_id) = image.object {
        document.set_object(image_id, Object::Null)?;
    }
    Ok(())
}

/// Replace one text block through the shared reflow and font path.
fn replace_text_block(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    block_index: usize,
    text: &str,
    target_width: Option<f64>,
) -> Result<ReplaceOutcome, ObjectEditError> {
    if text.trim().is_empty() {
        return Err(TextEditError::EmptyText.into());
    }
    let paragraph = text
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if paragraph.is_empty() {
        return Err(TextEditError::EmptyText.into());
    }

    let model = text_blocks(effective, page_index)?;
    let block = model
        .blocks
        .iter()
        .find(|block| block.index == block_index)
        .ok_or_else(|| ObjectEditError::ObjectNotFound {
            page: page_index,
            id: text_object_id(block_index),
        })?;
    if block.runs.is_empty() {
        return Err(ObjectEditError::UnsupportedContent(
            "the text block has no runs to rebuild".to_owned(),
        ));
    }
    let target_width = target_width
        .unwrap_or_else(|| f64::from(block.width.max(1.0)))
        .max(1.0);
    Ok(rebuild_block(
        document,
        effective,
        page_index,
        block,
        std::slice::from_ref(&paragraph),
        &paragraph,
        target_width,
        None,
    )?)
}

/// Replace the stream and dictionary of one image XObject in place.
fn replace_image(
    document: &mut Document,
    effective: &Document,
    page_index: usize,
    resource: &str,
    occurrence: usize,
    bytes: &[u8],
    format: ImageFormat,
) -> Result<(u32, u32), ObjectEditError> {
    let image_data = match format {
        ImageFormat::Png => ImageData::from_png(bytes)?,
        ImageFormat::Jpeg => ImageData::from_jpeg(bytes)?,
    };
    let width = image_data.width;
    let height = image_data.height;

    let images = scan_images(effective, page_index)?;
    let image = images
        .iter()
        .find(|image| image.resource == resource && image.occurrence == occurrence)
        .ok_or_else(|| ObjectEditError::ObjectNotFound {
            page: page_index,
            id: image_object_id(resource, occurrence),
        })?;
    let Some(image_id) = image.object else {
        return Err(ObjectEditError::UnsupportedContent(
            "an image stored directly in the resource dictionary cannot be replaced".to_owned(),
        ));
    };
    if image_usage_count(effective, image_id)? > 1
        || reference_count(effective, image_id)? > 1
        || page_resource_dictionary_shared(effective, page_index)?
    {
        return Err(ObjectEditError::SharedImageResource {
            resource: resource.to_owned(),
        });
    }

    let extra = usize::from(image_data.alpha.is_some());
    let smask_id = if image_data.alpha.is_some() {
        allocate_ids(document, extra)?.first().copied()
    } else {
        None
    };
    if let (Some(alpha), Some(smask_id)) = (image_data.alpha.as_ref(), smask_id) {
        document.set_object(
            smask_id,
            Object::Stream {
                dictionary: alpha_stream_dictionary(&image_data),
                data: alpha.clone(),
            },
        )?;
    }
    document.set_object(
        image_id,
        Object::Stream {
            dictionary: image_stream_dictionary(&image_data, smask_id),
            data: image_data.data,
        },
    )?;
    Ok((width, height))
}

/// Build the image XObject dictionary for decoded image bytes.
fn image_stream_dictionary(image: &ImageData, smask: Option<ObjectId>) -> Dictionary {
    let mut dictionary = Dictionary::new();
    dictionary.insert("Type".to_owned(), Object::Name("XObject".to_owned()));
    dictionary.insert("Subtype".to_owned(), Object::Name("Image".to_owned()));
    dictionary.insert("Width".to_owned(), Object::Integer(i64::from(image.width)));
    dictionary.insert(
        "Height".to_owned(),
        Object::Integer(i64::from(image.height)),
    );
    dictionary.insert(
        "ColorSpace".to_owned(),
        Object::Name(image.color_space.to_owned()),
    );
    dictionary.insert("BitsPerComponent".to_owned(), Object::Integer(8));
    if image.jpeg {
        dictionary.insert("Filter".to_owned(), Object::Name("DCTDecode".to_owned()));
    }
    if let Some(smask) = smask {
        dictionary.insert("SMask".to_owned(), Object::Reference(smask));
    }
    dictionary
}

/// Build the DeviceGray, eight-bit `/SMask` image dictionary.
fn alpha_stream_dictionary(image: &ImageData) -> Dictionary {
    let mut dictionary = Dictionary::new();
    dictionary.insert("Type".to_owned(), Object::Name("XObject".to_owned()));
    dictionary.insert("Subtype".to_owned(), Object::Name("Image".to_owned()));
    dictionary.insert("Width".to_owned(), Object::Integer(i64::from(image.width)));
    dictionary.insert(
        "Height".to_owned(),
        Object::Integer(i64::from(image.height)),
    );
    dictionary.insert(
        "ColorSpace".to_owned(),
        Object::Name("DeviceGray".to_owned()),
    );
    dictionary.insert("BitsPerComponent".to_owned(), Object::Integer(8));
    dictionary
}

/// Build the image paint content for a page `/Rotate`.
fn image_placement_content(rect: Rect, resource: &str, rotation: u16) -> String {
    if rotation.is_multiple_of(360) {
        return format!(
            "q\n{:.4} 0 0 {:.4} {:.4} {:.4} cm\n/{} Do\nQ\n",
            rect.width(),
            rect.height(),
            rect.x0(),
            rect.y0(),
            resource
        );
    }
    let matrix = image_placement_matrix(rect, rotation);
    format!(
        "q\n{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} cm\n/{} Do\nQ\n",
        matrix[0], matrix[1], matrix[2], matrix[3], matrix[4], matrix[5], resource
    )
}

/// The matrix that maps the image unit square onto `rect` as viewed.
///
/// The viewer applies the page `/Rotate` after page content, so a quarter turn
/// swaps the image axes and the caller passes the transposed PDF rectangle.
fn image_placement_matrix(rect: Rect, rotation: u16) -> [f64; 6] {
    let width = f64::from(rect.width());
    let height = f64::from(rect.height());
    let x0 = f64::from(rect.x0());
    let y0 = f64::from(rect.y0());
    let x1 = f64::from(rect.x1());
    let y1 = f64::from(rect.y1());
    match rotation % 360 {
        90 => [0.0, height, -width, 0.0, x1, y0],
        180 => [-width, 0.0, 0.0, -height, x1, y1],
        270 => [0.0, -height, width, 0.0, x0, y1],
        _ => [width, 0.0, 0.0, height, x0, y0],
    }
}

/// A byte replacement in a content stream.
struct ByteEdit {
    start: usize,
    end: usize,
    replacement: Vec<u8>,
}

/// Apply non-overlapping byte edits, oldest position last.
fn apply_edits(content: &[u8], mut edits: Vec<ByteEdit>) -> Result<Vec<u8>, ObjectEditError> {
    edits.sort_by_key(|edit| edit.start);
    let mut added = 0usize;
    for edit in &edits {
        added = added
            .checked_add(edit.replacement.len())
            .ok_or(ObjectEditError::ContentTooLarge)?;
    }
    let mut out = Vec::with_capacity(content.len().saturating_add(added));
    let mut cursor = 0usize;
    for edit in edits {
        if edit.end < edit.start || edit.end > content.len() || edit.start < cursor {
            return Err(ObjectEditError::InvalidSpan {
                start: edit.start,
                end: edit.end,
            });
        }
        out.extend_from_slice(&content[cursor..edit.start]);
        out.extend_from_slice(&edit.replacement);
        cursor = edit.end;
    }
    out.extend_from_slice(&content[cursor..]);
    Ok(out)
}

/// Format a finite coordinate without exponent notation or negative zero.
fn format_number(value: f64) -> Result<String, ObjectEditError> {
    if !value.is_finite() {
        return Err(ObjectEditError::NonFiniteDelta);
    }
    let mut text = format!("{value:.6}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    if text == "-0" {
        text = "0".to_owned();
    }
    Ok(text)
}

/// One image `Do` usage found in a page content stream.
struct ImageHit {
    resource: String,
    occurrence: usize,
    rect: Rect,
    do_start: usize,
    do_end: usize,
    object: Option<ObjectId>,
    in_text_object: bool,
    /// The most recent `cm` before the draw in the current graphics state.
    placement_cm: Option<ImagePlacementMatrix>,
    /// `true` when the draw is inside at least one `q`/`Q` pair.
    wrapped: bool,
    /// `true` when more than one draw shares the placement matrix.
    cm_shared: bool,
}

impl ImageHit {
    fn id(&self) -> String {
        image_object_id(&self.resource, self.occurrence)
    }
}

/// One `cm` operator that places an image.
#[derive(Clone)]
struct ImagePlacementMatrix {
    start: usize,
    end: usize,
    values: [f64; 6],
    prior_ctm: Matrix,
}

/// Enumerate the image XObjects drawn directly by one page's content stream.
fn scan_images(document: &Document, page_index: usize) -> Result<Vec<ImageHit>, ObjectEditError> {
    let page = document.page(page_index)?;
    let Some(resources) = page_resources(document, &page)? else {
        return Ok(Vec::new());
    };
    let Some(resources) = resources.as_dictionary() else {
        return Ok(Vec::new());
    };
    let Some(Object::Dictionary(xobjects)) = resolve(document, resources.get("XObject"))? else {
        return Ok(Vec::new());
    };
    let mut images: BTreeMap<String, Option<ObjectId>> = BTreeMap::new();
    for (name, value) in &xobjects {
        let Some(object) = resolve(document, Some(value))? else {
            continue;
        };
        let is_image = object
            .as_dictionary()
            .and_then(|dictionary| dictionary.get("Subtype"))
            .and_then(Object::as_name)
            .is_some_and(|subtype| subtype == "Image");
        if is_image {
            images.insert(name.clone(), value.as_reference());
        }
    }
    if images.is_empty() {
        return Ok(Vec::new());
    }

    let content = document.page_content(page_index)?;
    let operators = tokenize(&content)?;
    let mut state = GraphicsState::new();
    let mut saved: Vec<GraphicsState> = Vec::new();
    let mut in_text = 0usize;
    let mut occurrences: BTreeMap<String, usize> = BTreeMap::new();
    let mut last_cm: Option<ImagePlacementMatrix> = None;
    let mut cm_uses: BTreeMap<usize, usize> = BTreeMap::new();
    let mut hits = Vec::new();
    for operator in operators {
        match operator.name.as_str() {
            "q" => {
                saved.push(state.clone());
                last_cm = None;
            }
            "Q" => {
                if let Some(previous) = saved.pop() {
                    state = previous;
                }
                last_cm = None;
            }
            "cm" => {
                if let Some(matrix) = matrix_from(&operator.operands) {
                    let prior_ctm = state.ctm;
                    state.ctm = Matrix::multiply(matrix, state.ctm);
                    last_cm = Some(ImagePlacementMatrix {
                        start: operator.start,
                        end: operator.end,
                        values: matrix.0,
                        prior_ctm,
                    });
                }
            }
            "BT" => in_text = in_text.saturating_add(1),
            "ET" => in_text = in_text.saturating_sub(1),
            "Do" => {
                if let Some(Operand::Name(name)) = operator.operands.last()
                    && let Some(object) = images.get(name)
                {
                    let occurrence = occurrences.entry(name.clone()).or_insert(0);
                    let index = *occurrence;
                    *occurrence = occurrence.saturating_add(1);
                    if let Some(cm) = &last_cm {
                        let uses = cm_uses.entry(cm.start).or_insert(0);
                        *uses = uses.saturating_add(1);
                    }
                    hits.push(ImageHit {
                        resource: name.clone(),
                        occurrence: index,
                        rect: unit_square_rect(state.ctm),
                        do_start: operator.start,
                        do_end: operator.end,
                        object: *object,
                        in_text_object: in_text > 0,
                        placement_cm: last_cm.clone(),
                        wrapped: !saved.is_empty(),
                        cm_shared: false,
                    });
                }
            }
            _ => {}
        }
    }
    for hit in &mut hits {
        hit.cm_shared = hit
            .placement_cm
            .as_ref()
            .is_some_and(|cm| cm_uses.get(&cm.start).copied().unwrap_or(0) > 1);
    }
    Ok(hits)
}

/// Transform the image unit square by `ctm` and return its bounding box.
fn unit_square_rect(ctm: Matrix) -> Rect {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let px = ctm.0[0] * x + ctm.0[2] * y + ctm.0[4];
        let py = ctm.0[1] * x + ctm.0[3] * y + ctm.0[5];
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }
    Rect::saturating(min_x as f32, min_y as f32, max_x as f32, max_y as f32)
}

/// Return `true` when a matrix has no scale, rotation or skew.
fn linear_identity(matrix: Matrix) -> bool {
    const EPSILON: f64 = 1e-6;
    (matrix.0[0] - 1.0).abs() <= EPSILON
        && matrix.0[1].abs() <= EPSILON
        && matrix.0[2].abs() <= EPSILON
        && (matrix.0[3] - 1.0).abs() <= EPSILON
}

/// Convert a default user-space delta into a text-space delta for `ctm`.
///
/// A text matrix translation is applied before the content matrix, so the
/// requested user-space shift must be mapped back through the content matrix.
fn text_space_delta(ctm: Matrix, dx: f64, dy: f64) -> Result<(f64, f64), ObjectEditError> {
    let (a, b, c, d) = (ctm.0[0], ctm.0[1], ctm.0[2], ctm.0[3]);
    let determinant = a * d - b * c;
    if !determinant.is_finite() || determinant.abs() < 1e-9 {
        return Err(ObjectEditError::UnsupportedContent(
            "a singular content transform cannot be translated".to_owned(),
        ));
    }
    let x = (dx * d - dy * c) / determinant;
    let y = (dy * a - dx * b) / determinant;
    if !x.is_finite() || !y.is_finite() {
        return Err(ObjectEditError::CoordinateOutOfRange);
    }
    Ok((x, y))
}

/// One placement operator inside a text object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlacementKind {
    /// An absolute text matrix (`Tm`).
    Tm,
    /// A relative line move (`Td`).
    Td,
    /// A relative line move that also sets leading (`TD`).
    TdUpper,
}

/// One `Tm`/`Td`/`TD` operator with the graphics matrix in effect.
struct PlacementInfo {
    start: usize,
    end: usize,
    kind: PlacementKind,
    values: [f64; 6],
    ctm: Matrix,
}

/// One `Tf` operator inside a text object.
/// One text object (`BT` ... `ET`) with its placement and ownership facts.
struct TextObjectInfo {
    bt_start: usize,
    et_end: usize,
    first_show: Option<usize>,
    first_show_ctm: Matrix,
    placements: Vec<PlacementInfo>,
    owners: BTreeSet<usize>,
}

/// Scan text objects and attribute their visible shows to text blocks.
///
/// `usize::MAX` in [`TextObjectInfo::owners`] marks a visible show that the
/// text model did not record, so a block that shares a text object with it is
/// rejected rather than shifted or deleted.
fn scan_text_objects(
    content: &[u8],
    fonts: &BTreeMap<String, FontInfo>,
    model: &PageTextModel,
) -> Result<Vec<TextObjectInfo>, ObjectEditError> {
    let mut owners_by_show = BTreeMap::new();
    for block in &model.blocks {
        for run in &block.runs {
            owners_by_show.insert(run.show_start, block.index);
        }
    }

    let operators = tokenize(content)?;
    let mut state = GraphicsState::new();
    let mut saved: Vec<GraphicsState> = Vec::new();
    let mut current: Option<TextObjectInfo> = None;
    let mut objects = Vec::new();
    for operator in operators {
        match operator.name.as_str() {
            "q" => saved.push(state.clone()),
            "Q" => {
                if let Some(previous) = saved.pop() {
                    state = previous;
                }
            }
            "cm" => {
                if let Some(matrix) = matrix_from(&operator.operands) {
                    state.ctm = Matrix::multiply(matrix, state.ctm);
                }
            }
            "BT" => {
                if current.is_some() {
                    return Err(ObjectEditError::MalformedContent(
                        "nested text object".to_owned(),
                    ));
                }
                current = Some(TextObjectInfo {
                    bt_start: operator.start,
                    et_end: operator.end,
                    first_show: None,
                    first_show_ctm: state.ctm,
                    placements: Vec::new(),
                    owners: BTreeSet::new(),
                });
            }
            "Tf" => {
                if let Some(Operand::Name(name)) = operator.operands.first() {
                    state.font = name.clone();
                }
                if let Some(size) = operator.operands.get(1).and_then(Operand::as_number) {
                    state.font_size = size;
                }
            }
            "Tm" => {
                if let Some(object) = current.as_mut()
                    && let Some(matrix) = matrix_from(&operator.operands)
                {
                    object.placements.push(PlacementInfo {
                        start: operator.start,
                        end: operator.end,
                        kind: PlacementKind::Tm,
                        values: matrix.0,
                        ctm: state.ctm,
                    });
                }
            }
            "Td" | "TD" => {
                if let Some(object) = current.as_mut() {
                    let tx = operator
                        .operands
                        .first()
                        .and_then(Operand::as_number)
                        .unwrap_or(0.0);
                    let ty = operator
                        .operands
                        .get(1)
                        .and_then(Operand::as_number)
                        .unwrap_or(0.0);
                    object.placements.push(PlacementInfo {
                        start: operator.start,
                        end: operator.end,
                        kind: if operator.name == "TD" {
                            PlacementKind::TdUpper
                        } else {
                            PlacementKind::Td
                        },
                        values: [tx, ty, 0.0, 0.0, 0.0, 0.0],
                        ctm: state.ctm,
                    });
                }
            }
            "Tj" | "TJ" | "'" | "\"" => {
                if let Some(object) = current.as_mut() {
                    if object.first_show.is_none() {
                        object.first_show = Some(operator.start);
                        object.first_show_ctm = state.ctm;
                    }
                    match owners_by_show.get(&operator.start) {
                        Some(block) => {
                            object.owners.insert(*block);
                        }
                        None => {
                            if show_has_visible_text(&operator, fonts.get(&state.font)) {
                                object.owners.insert(usize::MAX);
                            }
                        }
                    }
                }
            }
            "ET" => {
                let mut object = current.take().ok_or_else(|| {
                    ObjectEditError::MalformedContent("unmatched ET operator".to_owned())
                })?;
                object.et_end = operator.end;
                objects.push(object);
            }
            _ => {}
        }
    }
    if current.is_some() {
        return Err(ObjectEditError::MalformedContent(
            "unterminated text object".to_owned(),
        ));
    }
    Ok(objects)
}

/// Return `true` when a show operator carries non-whitespace text.
fn show_has_visible_text(operator: &Operator, font: Option<&FontInfo>) -> bool {
    let has_visible = |bytes: &[u8]| match font {
        Some(font) => !font.decode(bytes).trim().is_empty(),
        None => bytes.iter().any(|byte| !byte.is_ascii_whitespace()),
    };
    match operator.name.as_str() {
        "Tj" | "'" | "\"" => match operator.operands.last() {
            Some(Operand::Text(bytes)) => has_visible(bytes),
            _ => false,
        },
        "TJ" => match operator.operands.last() {
            Some(Operand::Array(items)) => items.iter().any(|item| match item {
                Operand::Text(bytes) => has_visible(bytes),
                _ => false,
            }),
            _ => false,
        },
        _ => false,
    }
}

/// Build the placement edits that move a text block by `(dx, dy)`.
fn plan_text_move(
    objects: &[TextObjectInfo],
    block_index: usize,
    dx: f64,
    dy: f64,
) -> Result<Vec<ByteEdit>, ObjectEditError> {
    let targets: Vec<&TextObjectInfo> = objects
        .iter()
        .filter(|object| object.owners.contains(&block_index))
        .collect();
    if targets.is_empty() {
        return Err(ObjectEditError::UnsupportedContent(
            "the text block has no locatable text object".to_owned(),
        ));
    }
    for object in &targets {
        if object.owners.len() > 1 || object.owners.contains(&usize::MAX) {
            return Err(ObjectEditError::SharedTextObject { block_index });
        }
    }

    let mut edits = Vec::new();
    for object in targets {
        let first_show = object.first_show.ok_or_else(|| {
            ObjectEditError::UnsupportedContent("a text object has no show operator".to_owned())
        })?;
        let has_tm_before_first = object
            .placements
            .iter()
            .any(|placement| placement.kind == PlacementKind::Tm && placement.start < first_show);
        if !has_tm_before_first {
            let first_relative = object
                .placements
                .iter()
                .filter(|placement| {
                    placement.kind != PlacementKind::Tm && placement.start < first_show
                })
                .min_by_key(|placement| placement.start);
            match first_relative {
                Some(placement) => {
                    let (shift_x, shift_y) = text_space_delta(placement.ctm, dx, dy)?;
                    let name = match placement.kind {
                        PlacementKind::TdUpper => "TD",
                        _ => "Td",
                    };
                    edits.push(ByteEdit {
                        start: placement.start,
                        end: placement.end,
                        replacement: format!(
                            "{} {} {}",
                            format_number(placement.values[0] + shift_x)?,
                            format_number(placement.values[1] + shift_y)?,
                            name
                        )
                        .into_bytes(),
                    });
                }
                None => {
                    let (shift_x, shift_y) = text_space_delta(object.first_show_ctm, dx, dy)?;
                    edits.push(ByteEdit {
                        start: first_show,
                        end: first_show,
                        replacement: format!(
                            "1 0 0 1 {} {} Td\n",
                            format_number(shift_x)?,
                            format_number(shift_y)?
                        )
                        .into_bytes(),
                    });
                }
            }
        }
        for placement in &object.placements {
            if placement.kind != PlacementKind::Tm {
                continue;
            }
            let (shift_x, shift_y) = text_space_delta(placement.ctm, dx, dy)?;
            let values = placement.values;
            edits.push(ByteEdit {
                start: placement.start,
                end: placement.end,
                replacement: format!(
                    "{} {} {} {} {} {} Tm",
                    format_number(values[0])?,
                    format_number(values[1])?,
                    format_number(values[2])?,
                    format_number(values[3])?,
                    format_number(values[4] + shift_x)?,
                    format_number(values[5] + shift_y)?,
                )
                .into_bytes(),
            });
        }
    }
    Ok(edits)
}

fn reference_count(document: &Document, target: ObjectId) -> Result<usize, ObjectEditError> {
    let root = document.root()?;
    let mut counts: BTreeMap<ObjectId, usize> = BTreeMap::new();
    let mut visited: BTreeSet<ObjectId> = BTreeSet::new();
    let mut stack = vec![(root, 0usize)];
    while let Some((id, depth)) = stack.pop() {
        if depth > MAX_REFERENCE_DEPTH {
            return Err(ObjectEditError::MalformedReferenceGraph);
        }
        if !visited.insert(id) {
            continue;
        }
        if visited.len() > MAX_REFERENCE_OBJECTS {
            return Err(ObjectEditError::ReferenceGraphTooLarge);
        }
        let object = document.object(id)?;
        collect_references(&object, depth, &mut counts, &mut visited, &mut stack);
    }
    Ok(counts.get(&target).copied().unwrap_or(0))
}

/// Walk one object's immediate references and schedule its children.
fn collect_references(
    object: &Object,
    depth: usize,
    counts: &mut BTreeMap<ObjectId, usize>,
    visited: &mut BTreeSet<ObjectId>,
    stack: &mut Vec<(ObjectId, usize)>,
) {
    match object {
        Object::Reference(id) => {
            *counts.entry(*id).or_insert(0) += 1;
            if !visited.contains(id) {
                stack.push((*id, depth.saturating_add(1)));
            }
        }
        Object::Array(items) => {
            for item in items {
                collect_references(item, depth, counts, visited, stack);
            }
        }
        Object::Dictionary(dictionary) | Object::Stream { dictionary, .. } => {
            for value in dictionary.values() {
                collect_references(value, depth, counts, visited, stack);
            }
        }
        _ => {}
    }
}

/// Count how many `Do` usages in the document resolve to `target`.
fn image_usage_count(document: &Document, target: ObjectId) -> Result<usize, ObjectEditError> {
    let page_count = document.page_count()?;
    let mut total = 0usize;
    for page_index in 0..page_count {
        for image in scan_images(document, page_index)? {
            if image.object == Some(target) {
                total = total.saturating_add(1);
            }
        }
    }
    Ok(total)
}

/// Return `true` when another page shares this page's resource or XObject dict.
fn page_resource_dictionary_shared(
    document: &Document,
    page_index: usize,
) -> Result<bool, ObjectEditError> {
    let (resources_id, xobjects_id) = page_resource_identities(document, page_index)?;
    if resources_id.is_none() && xobjects_id.is_none() {
        return Ok(false);
    }
    let page_count = document.page_count()?;
    for other in 0..page_count {
        if other == page_index {
            continue;
        }
        let (other_resources, other_xobjects) = page_resource_identities(document, other)?;
        if resources_id.is_some() && resources_id == other_resources {
            return Ok(true);
        }
        if xobjects_id.is_some() && xobjects_id == other_xobjects {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Return the indirect object identities of a page's resources and XObject dict.
fn page_resource_identities(
    document: &Document,
    page_index: usize,
) -> Result<(Option<ObjectId>, Option<ObjectId>), ObjectEditError> {
    let page = document.page(page_index)?;
    let page_object = document.object(page.id)?;
    let (resources_id, resources) = match page_object.as_dictionary() {
        Some(dictionary) => match dictionary.get("Resources") {
            Some(Object::Reference(id)) => match document.object(*id)? {
                Object::Dictionary(dictionary) => (Some(*id), Some(dictionary)),
                _ => (Some(*id), None),
            },
            Some(Object::Dictionary(dictionary)) => (None, Some(dictionary.clone())),
            _ => (None, None),
        },
        None => (None, None),
    };
    let (resources_id, resources) = match resources {
        Some(resources) => (resources_id, Some(resources)),
        None => match page.resources {
            Some(id) => match document.object(id)? {
                Object::Dictionary(dictionary) => (Some(id), Some(dictionary)),
                _ => (Some(id), None),
            },
            None => (None, None),
        },
    };
    let xobjects_id = resources
        .as_ref()
        .and_then(|resources| resources.get("XObject"))
        .and_then(Object::as_reference);
    Ok((resources_id, xobjects_id))
}

// ---------------------------------------------------------------------------
// Effective document and layout metrics
// ---------------------------------------------------------------------------

/// Reparse the staged document through the core incremental writer.
fn effective_document(document: &Document) -> Result<Document, TextEditError> {
    let bytes = document.save_incremental()?;
    Ok(Document::from_bytes(bytes)?)
}

/// The bundled fallback font parsed for metrics and glyph identifiers.
fn fallback_font() -> Result<TrueTypeFont, TextEditError> {
    TrueTypeFont::parse(FALLBACK_FONT)
        .map_err(|error| TextEditError::FontProgram(error.to_string()))
}

/// The bundled fallback font parsed for metrics and glyph identifiers, plus the
/// deterministic CID assignment used by the embedded Type0 font.
///
/// CIDs are assigned in sorted character order starting at 1; CID 0 is left for
/// the notdef glyph. The same assignment drives `/W`, `/ToUnicode`, the encoded
/// content stream and the `/CIDToGIDMap` stream, so no reader has to guess how a
/// CID relates to a glyph.
#[derive(Clone)]
struct FallbackFont {
    ttf: TrueTypeFont,
    cid_of: BTreeMap<char, u16>,
}

impl FallbackFont {
    fn new(ttf: TrueTypeFont, characters: &BTreeSet<char>) -> Result<Self, TextEditError> {
        let mut cid_of = BTreeMap::new();
        let mut cid = 1u16;
        for character in characters {
            if character.is_control() {
                continue;
            }
            ttf.glyph_id(*character)
                .map_err(|_| TextEditError::UnsupportedCharacter {
                    character: *character as u32,
                })?;
            if cid == 0 {
                return Err(TextEditError::FontProgram(
                    "too many distinct characters for a CID font".to_owned(),
                ));
            }
            cid_of.insert(*character, cid);
            cid = cid.checked_add(1).ok_or_else(|| {
                TextEditError::FontProgram("too many distinct characters for a CID font".to_owned())
            })?;
        }
        if cid_of.is_empty() {
            return Err(TextEditError::EmptyText);
        }
        Ok(Self { ttf, cid_of })
    }

    fn advance_for_char(&self, character: char, font_size: f64) -> f64 {
        self.ttf.advance_for_char(character, font_size)
    }

    fn encode(&self, text: &str) -> Result<Vec<u8>, TextEditError> {
        let mut bytes = Vec::with_capacity(text.len().saturating_mul(2));
        for character in text.chars() {
            let cid = self.cid_of.get(&character).copied().ok_or(
                TextEditError::UnsupportedCharacter {
                    character: character as u32,
                },
            )?;
            bytes.extend_from_slice(&cid.to_be_bytes());
        }
        Ok(bytes)
    }
}

/// Metrics used for greedy wrapping and encoded line widths.
#[derive(Clone)]
enum LayoutMetrics {
    /// An existing simple font from the page.
    Existing(FontInfo, f64),
    /// The bundled fallback font with its CID assignment.
    Fallback(FallbackFont, f64),
}

impl LayoutMetrics {
    fn advance(&self, character: char) -> f64 {
        match self {
            Self::Existing(font, size) => font.advance_for_char(character, *size),
            Self::Fallback(font, size) => font.advance_for_char(character, *size),
        }
    }

    fn measure(&self, text: &str) -> f64 {
        text.chars().map(|character| self.advance(character)).sum()
    }

    /// Advance with the character and word spacing of `state`.
    fn shown_advance(&self, character: char, state: &ShowState) -> f64 {
        let mut advance = self.advance(character) + state.char_spacing;
        // Readers add word spacing to the one-byte code 32 only.
        if character == ' ' && matches!(self, Self::Existing(..)) {
            advance += state.word_spacing;
        }
        advance
    }

    fn shown_width(&self, text: &str, state: &ShowState) -> f64 {
        text.chars()
            .map(|character| self.shown_advance(character, state))
            .sum()
    }
}

/// Encode one line using the selected font.
fn encode_line(metrics: &LayoutMetrics, text: &str) -> Result<Vec<u8>, TextEditError> {
    match metrics {
        LayoutMetrics::Fallback(font, _) => font.encode(text),
        LayoutMetrics::Existing(font, _) => {
            let mut bytes = Vec::with_capacity(text.len());
            for character in text.chars() {
                let code = u32::from(character);
                if code > 0xFF || !font.can_encode_char(character) {
                    return Err(TextEditError::UnencodableText {
                        font: font.base_font.clone(),
                    });
                }
                bytes.push(code as u8);
            }
            Ok(bytes)
        }
    }
}

// ---------------------------------------------------------------------------
// Page editor: resources and contents
// ---------------------------------------------------------------------------

/// A named resource category (`/Font` or `/XObject`), direct or indirect.
struct NamedSlot {
    indirect: Option<ObjectId>,
    dictionary: Dictionary,
    changed: bool,
}

impl NamedSlot {
    fn new() -> Self {
        Self {
            indirect: None,
            dictionary: Dictionary::new(),
            changed: false,
        }
    }
}

/// Read and stage one page's resource and content entries.
struct PageEditor {
    page_id: ObjectId,
    dictionary: Dictionary,
    stream_data: Option<Vec<u8>>,
    resources_indirect: Option<ObjectId>,
    resources: Dictionary,
    fonts: NamedSlot,
    xobjects: NamedSlot,
    contents: Vec<ObjectId>,
}

impl PageEditor {
    fn new(document: &Document, page_index: usize) -> Result<Self, TextEditError> {
        let page = document.page(page_index)?;
        let (dictionary, stream_data) = match document.object(page.id)? {
            Object::Dictionary(dictionary) => (dictionary, None),
            Object::Stream { dictionary, data } => (dictionary, Some(data)),
            _ => return Err(TextEditError::UnsupportedPage(page_index)),
        };
        let (resources_indirect, resources) = match dictionary.get("Resources") {
            Some(Object::Reference(id)) => match document.object(*id)? {
                Object::Dictionary(dictionary) => (Some(*id), dictionary),
                _ => (None, Dictionary::new()),
            },
            Some(Object::Dictionary(dictionary)) => (None, dictionary.clone()),
            _ => match page.resources {
                Some(id) => match document.object(id)? {
                    Object::Dictionary(dictionary) => (Some(id), dictionary),
                    _ => (None, Dictionary::new()),
                },
                None => (None, Dictionary::new()),
            },
        };
        let fonts = read_named(document, &resources, "Font")?;
        let xobjects = read_named(document, &resources, "XObject")?;
        Ok(Self {
            page_id: page.id,
            dictionary,
            stream_data,
            resources_indirect,
            resources,
            fonts,
            xobjects,
            contents: page.contents.clone(),
        })
    }

    fn resource_name_for_font(&self, font_id: ObjectId) -> Option<&str> {
        self.fonts
            .dictionary
            .iter()
            .find(|(_, value)| value.as_reference() == Some(font_id))
            .map(|(name, _)| name.as_str())
    }

    fn ensure_xobject(&mut self, image_id: ObjectId) -> Result<String, TextEditError> {
        let name = unique_name(&self.xobjects.dictionary, "Im");
        self.xobjects
            .dictionary
            .insert(name.clone(), Object::Reference(image_id));
        self.xobjects.changed = true;
        Ok(name)
    }

    fn set_contents(&mut self, contents: Vec<ObjectId>) {
        self.contents = contents;
    }

    /// Remove one `/XObject` resource entry when present.
    fn remove_xobject(&mut self, name: &str) -> bool {
        if self.xobjects.dictionary.remove(name).is_some() {
            self.xobjects.changed = true;
            true
        } else {
            false
        }
    }

    fn commit(mut self, document: &mut Document) -> Result<(), TextEditError> {
        if self.fonts.changed {
            commit_slot(document, &mut self.resources, "Font", self.fonts)?;
        }
        if self.xobjects.changed {
            commit_slot(document, &mut self.resources, "XObject", self.xobjects)?;
        }
        match self.resources_indirect {
            Some(id) => document.set_object(id, Object::Dictionary(self.resources))?,
            None => {
                self.dictionary
                    .insert("Resources".to_owned(), Object::Dictionary(self.resources));
            }
        }
        let contents: Vec<Object> = self.contents.into_iter().map(Object::Reference).collect();
        self.dictionary
            .insert("Contents".to_owned(), Object::Array(contents));
        let page = match self.stream_data {
            Some(data) => Object::Stream {
                dictionary: self.dictionary,
                data,
            },
            None => Object::Dictionary(self.dictionary),
        };
        document.set_object(self.page_id, page)?;
        Ok(())
    }
}

/// Read a named page resource category, resolving an indirect dictionary.
fn read_named(
    document: &Document,
    resources: &Dictionary,
    key: &str,
) -> Result<NamedSlot, TextEditError> {
    match resources.get(key) {
        Some(Object::Reference(id)) => match document.object(*id)? {
            Object::Dictionary(dictionary) => Ok(NamedSlot {
                indirect: Some(*id),
                dictionary,
                changed: false,
            }),
            _ => Ok(NamedSlot::new()),
        },
        Some(Object::Dictionary(dictionary)) => Ok(NamedSlot {
            indirect: None,
            dictionary: dictionary.clone(),
            changed: false,
        }),
        _ => Ok(NamedSlot::new()),
    }
}

/// Write a named resource category into the parent resource dictionary.
fn commit_slot(
    document: &mut Document,
    resources: &mut Dictionary,
    key: &str,
    slot: NamedSlot,
) -> Result<(), TextEditError> {
    match slot.indirect {
        Some(id) => document.set_object(id, Object::Dictionary(slot.dictionary))?,
        None => {
            resources.insert(key.to_owned(), Object::Dictionary(slot.dictionary));
        }
    }
    Ok(())
}

/// Choose a deterministic, unused resource name with the given prefix.
fn unique_name(dictionary: &Dictionary, prefix: &str) -> String {
    for index in 0..100_000u32 {
        let candidate = format!("{prefix}{index}");
        if !dictionary.contains_key(&candidate) {
            return candidate;
        }
    }
    format!("{prefix}fallback")
}

// ---------------------------------------------------------------------------
// Font embedding
// ---------------------------------------------------------------------------

/// Embed the fallback font with the CID assignment used by the content stream.
///
/// A `/CIDToGIDMap` stream maps each CID to its real glyph identifier, `/W` is
/// emitted in the valid PDF forms (`c_first c_last w` or `c [w...]`), and the
/// widths are converted from font units to thousandths of a text space unit.
fn embed_fallback_font(
    document: &mut Document,
    editor: &mut PageEditor,
    metrics: &LayoutMetrics,
) -> Result<ObjectId, TextEditError> {
    let LayoutMetrics::Fallback(fallback, _) = metrics else {
        return Err(TextEditError::FontProgram(
            "fallback embedding needs fallback metrics".to_owned(),
        ));
    };
    let ttf = &fallback.ttf;
    let units_per_em = ttf.units_per_em();
    if units_per_em == 0 {
        return Err(TextEditError::FontProgram(
            "fallback font has no unitsPerEm".to_owned(),
        ));
    }

    let mut widths = Vec::with_capacity(fallback.cid_of.len());
    let mut unicode = Vec::with_capacity(fallback.cid_of.len());
    let mut cid_to_gid = BTreeMap::new();
    for (character, cid) in &fallback.cid_of {
        let glyph = ttf
            .glyph_id(*character)
            .map_err(|_| TextEditError::UnsupportedCharacter {
                character: *character as u32,
            })?;
        let width = scale_to_1000(ttf.advance_units(glyph), units_per_em);
        widths.push(GlyphWidth { cid: *cid, width });
        unicode.push(ToUnicodeEntry {
            cid: *cid,
            unicode: character.to_string(),
        });
        cid_to_gid.insert(*cid, glyph);
    }
    if widths.is_empty() {
        return Err(TextEditError::EmptyText);
    }

    let program = FontProgram::new(
        FALLBACK_BASE_FONT,
        FontProgramFormat::TrueType,
        FALLBACK_FONT.to_vec(),
    )?;
    let ids = allocate_ids(document, 6)?;
    let base_id = ids
        .first()
        .copied()
        .ok_or(TextEditError::ObjectSpaceExhausted)?;
    let cid_map_id = ids
        .get(5)
        .copied()
        .ok_or(TextEditError::ObjectSpaceExhausted)?;
    if cid_map_id.number != base_id.number.saturating_add(5) {
        return Err(TextEditError::ObjectSpaceExhausted);
    }

    let options = CidFontOptions {
        base_font: FALLBACK_BASE_FONT.to_owned(),
        decision: EmbeddingDecision::Embed,
        widths: widths.clone(),
        default_width: 600,
        unicode,
        ..CidFontOptions::default()
    };
    let mut plan = pdfxi_core::font::build_cid_font(&program, &options, base_id.number)?;
    if let Object::Stream { dictionary, data } = &mut plan.font_file {
        dictionary.insert("Length1".to_owned(), Object::Integer(data.len() as i64));
    }
    // The core helper emits the two-number form `c w` for a single glyph, which
    // PDF readers parse as a range. Replace it with the spec forms: a triple for
    // a run of equal widths, or `c [w]` for a one-CID run.
    plan.cid_font
        .insert("W".to_owned(), Object::Array(build_width_array(&widths)));
    plan.cid_font
        .insert("CIDToGIDMap".to_owned(), Object::Reference(cid_map_id));

    let font_id = pdfxi_core::font::stage_cid_font(document, &plan, base_id.number)?;
    let mut map_bytes =
        vec![0u8; (usize::from(cid_to_gid.keys().next_back().copied().unwrap_or(0),) + 1) * 2];
    for (cid, glyph) in &cid_to_gid {
        let offset = usize::from(*cid) * 2;
        if let Some(slot) = map_bytes.get_mut(offset..offset + 2) {
            slot.copy_from_slice(&glyph.to_be_bytes());
        }
    }
    document.set_object(
        cid_map_id,
        Object::Stream {
            dictionary: Dictionary::new(),
            data: map_bytes,
        },
    )?;

    let name = unique_name(&editor.fonts.dictionary, "FXF");
    editor
        .fonts
        .dictionary
        .insert(name, Object::Reference(font_id));
    editor.fonts.changed = true;
    Ok(font_id)
}

/// Convert a font-design-unit advance to thousandths of a text space unit.
fn scale_to_1000(advance: u16, units_per_em: u16) -> u16 {
    let numerator = u32::from(advance) * 1000 + u32::from(units_per_em) / 2;
    (numerator / u32::from(units_per_em)).min(u32::from(u16::MAX)) as u16
}

/// Build a spec-valid `/W` array from CID widths.
///
/// A run of two or more contiguous CIDs with the same width becomes
/// `c_first c_last w`; a one-CID run becomes `c [w]`.
fn build_width_array(widths: &[GlyphWidth]) -> Vec<Object> {
    let mut sorted = widths.to_vec();
    sorted.sort_by_key(|entry| entry.cid);
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < sorted.len() {
        let start = sorted[index].cid;
        let width = sorted[index].width;
        let mut end = start;
        let mut run_len = 1usize;
        while index + run_len < sorted.len()
            && sorted[index + run_len].cid == end.saturating_add(1)
            && sorted[index + run_len].width == width
        {
            end = sorted[index + run_len].cid;
            run_len += 1;
        }
        if run_len >= 2 {
            out.push(Object::Integer(i64::from(start)));
            out.push(Object::Integer(i64::from(end)));
            out.push(Object::Integer(i64::from(width)));
        } else {
            out.push(Object::Integer(i64::from(start)));
            out.push(Object::Array(vec![Object::Integer(i64::from(width))]));
        }
        index += run_len;
    }
    out
}

// ---------------------------------------------------------------------------
// Font resource parsing
// ---------------------------------------------------------------------------

/// Parsed metrics and decoding information for one page font resource.
#[derive(Clone, Debug)]
pub(crate) struct FontInfo {
    base_font: String,
    composite: bool,
    subset: bool,
    encoding: Option<String>,
    first_char: u32,
    widths: Vec<u16>,
    cid_widths: BTreeMap<u32, u16>,
    default_width: u16,
    missing_width: u16,
    /// The standard font readers draw when the file lists no widths.
    standard: Option<Standard14Font>,
    to_unicode: Option<ToUnicodeMap>,
}

/// Width used when neither the file nor a standard font gives one.
const UNKNOWN_WIDTH: f64 = 500.0;

impl FontInfo {
    fn can_encode(&self, paragraph: &str, replacement: &str) -> bool {
        if self.composite || self.subset {
            return false;
        }
        if !self.encoding.as_deref().is_none_or(|name| {
            name.eq_ignore_ascii_case("WinAnsiEncoding")
                || name.eq_ignore_ascii_case("MacRomanEncoding")
                || name.eq_ignore_ascii_case("StandardEncoding")
                || name.eq_ignore_ascii_case("PDFDocEncoding")
        }) {
            return false;
        }
        paragraph
            .chars()
            .chain(replacement.chars())
            .all(|character| self.can_encode_char(character))
    }

    fn can_encode_char(&self, character: char) -> bool {
        let code = u32::from(character);
        if !(0x20..=0xFF).contains(&code) {
            return false;
        }
        self.widths.is_empty()
            || code
                .checked_sub(self.first_char)
                .is_some_and(|index| (index as usize) < self.widths.len())
    }

    pub(crate) fn decode(&self, bytes: &[u8]) -> String {
        match &self.to_unicode {
            Some(map) => map.decode(bytes),
            None if self.composite => {
                let mut text = String::new();
                for pair in bytes.chunks(2) {
                    let code = match pair {
                        [high, low] => u32::from(u16::from_be_bytes([*high, *low])),
                        [single] => u32::from(*single),
                        _ => 0,
                    };
                    text.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                text
            }
            None => bytes.iter().map(|byte| char::from(*byte)).collect(),
        }
    }

    pub(crate) fn code_units(&self, bytes: &[u8]) -> Vec<(u32, usize)> {
        if self.composite {
            bytes
                .chunks(2)
                .map(|pair| match pair {
                    [high, low] => (u32::from(u16::from_be_bytes([*high, *low])), 2),
                    [single] => (u32::from(*single), 1),
                    _ => (0, 1),
                })
                .collect()
        } else {
            bytes.iter().map(|byte| (u32::from(*byte), 1)).collect()
        }
    }

    /// Glyph width in thousandths of the font size.
    ///
    /// A simple font without `/Widths` and `/MissingWidth` is measured with the
    /// standard font of the same name, or with half an em when there is none.
    /// It must never measure as zero: every glyph would then sit at the start
    /// of its line and redaction would miss them all (BUG-225).
    pub(crate) fn width_of_code(&self, code: u32) -> f64 {
        if !self.composite && self.widths.is_empty() && self.missing_width == 0 {
            return self.standard_width(code);
        }
        let width = if self.composite {
            self.cid_widths
                .get(&code)
                .copied()
                .unwrap_or(self.default_width)
        } else {
            code.checked_sub(self.first_char)
                .and_then(|index| self.widths.get(index as usize).copied())
                .unwrap_or(self.missing_width)
        };
        f64::from(width)
    }

    /// Whether word spacing applies to `code`: only to a one-byte space.
    pub(crate) fn is_word_space(&self, code: u32) -> bool {
        code == 32 && !self.composite
    }

    fn standard_width(&self, code: u32) -> f64 {
        let Some(font) = self.standard else {
            return UNKNOWN_WIDTH;
        };
        // Fonts without a WinAnsi or MacRoman encoding use StandardEncoding,
        // which draws curly quotes at the two ASCII quote codes.
        let named = self.encoding.as_deref().is_some_and(|name| {
            name.eq_ignore_ascii_case("WinAnsiEncoding")
                || name.eq_ignore_ascii_case("MacRomanEncoding")
        });
        let character = match code {
            0x27 if !named => Some('\u{2019}'),
            0x60 if !named => Some('\u{2018}'),
            0xAE if !named => Some('\u{FB01}'),
            0xAF if !named => Some('\u{FB02}'),
            _ => code_to_char(code, &FontEncoding::WinAnsiEncoding),
        };
        let width = character
            .and_then(|character| font.width_for_char(character))
            .unwrap_or_else(|| font.nominal_width());
        f64::from(width)
    }

    fn advance_for_char(&self, character: char, font_size: f64) -> f64 {
        let code = u32::from(character);
        // Mirrored text has a negative size, so only the glyph width counts.
        let width = self.width_of_code(code);
        let width = if width > 0.0 { width } else { 500.0 };
        width / 1000.0 * font_size
    }
}

/// Load every font resource in a page's resource dictionary.
pub(crate) fn load_fonts(
    document: &Document,
    page: &pdfxi_core::Page,
) -> Result<BTreeMap<String, FontInfo>, TextEditError> {
    let resources = page_resources(document, page)?;
    load_fonts_from_resources(document, resources.as_ref())
}

/// Load every `/Font` entry from an already resolved resource dictionary.
///
/// Form XObjects carry their own `/Resources`; when they do, those resources
/// replace (not merge with) the parent page's. Callers pass the form's resolved
/// `/Resources` value here, or pass `None` to inherit the parent's font map.
pub(crate) fn load_fonts_from_resources(
    document: &Document,
    resources: Option<&Object>,
) -> Result<BTreeMap<String, FontInfo>, TextEditError> {
    let mut fonts = BTreeMap::new();
    let Some(resources) = resources.and_then(Object::as_dictionary) else {
        return Ok(fonts);
    };
    let font_dictionary = match resolve(document, resources.get("Font"))? {
        Some(Object::Dictionary(dictionary)) => dictionary,
        _ => return Ok(fonts),
    };
    for (name, value) in &font_dictionary {
        let Some(Object::Dictionary(dictionary)) = resolve(document, Some(value))? else {
            continue;
        };
        fonts.insert(name.clone(), parse_font(document, &dictionary)?);
    }
    Ok(fonts)
}

/// Resolve a page's resource dictionary, including inherited resources.
pub(crate) fn page_resources(
    document: &Document,
    page: &pdfxi_core::Page,
) -> Result<Option<Object>, TextEditError> {
    let page_object = document.object(page.id)?;
    if let Some(dictionary) = page_object.as_dictionary() {
        match dictionary.get("Resources") {
            Some(Object::Reference(id)) => return Ok(Some(document.object(*id)?)),
            Some(value) => return Ok(Some(value.clone())),
            None => {}
        }
    }
    match page.resources {
        Some(id) => Ok(Some(document.object(id)?)),
        None => Ok(None),
    }
}

/// Resolve an indirect reference once; other values are cloned.
pub(crate) fn resolve(
    document: &Document,
    value: Option<&Object>,
) -> Result<Option<Object>, TextEditError> {
    match value {
        None | Some(Object::Null) => Ok(None),
        Some(Object::Reference(id)) => Ok(Some(document.object(*id)?)),
        Some(value) => Ok(Some(value.clone())),
    }
}

/// Parse one font dictionary into the metrics and decoding information we need.
fn parse_font(document: &Document, dictionary: &Dictionary) -> Result<FontInfo, TextEditError> {
    let base_font = dictionary
        .get("BaseFont")
        .and_then(Object::as_name)
        .unwrap_or("")
        .to_owned();
    let subtype = dictionary
        .get("Subtype")
        .and_then(Object::as_name)
        .unwrap_or("");
    let composite = subtype.eq_ignore_ascii_case("Type0");
    let subset = base_font.split_once('+').is_some_and(|(prefix, _)| {
        prefix.len() == 6 && prefix.bytes().all(|byte| byte.is_ascii_uppercase())
    });
    let encoding = dictionary
        .get("Encoding")
        .and_then(Object::as_name)
        .map(str::to_owned);
    let first_char = dictionary
        .get("FirstChar")
        .and_then(Object::as_i64)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0);
    let widths = match resolve(document, dictionary.get("Widths"))? {
        Some(Object::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_f64()
                    .filter(|value| *value >= 0.0)
                    .map(|value| value.round().min(f64::from(u16::MAX)) as u16)
                    .unwrap_or(0)
            })
            .collect(),
        _ => Vec::new(),
    };
    let (cid_widths, default_width) = if composite {
        parse_cid_widths(document, dictionary)?
    } else {
        (BTreeMap::new(), 0)
    };
    let missing_width = match resolve(document, dictionary.get("FontDescriptor"))? {
        Some(Object::Dictionary(descriptor)) => descriptor
            .get("MissingWidth")
            .and_then(Object::as_i64)
            .and_then(|value| u16::try_from(value).ok())
            .unwrap_or(0),
        _ => 0,
    };
    let to_unicode = match dictionary.get("ToUnicode") {
        Some(Object::Reference(id)) => parse_to_unicode(document, *id)?,
        Some(Object::Stream { dictionary, data }) => parse_to_unicode_stream(dictionary, data),
        _ => None,
    };
    let standard = Standard14Font::from_font_name(&base_font);
    Ok(FontInfo {
        base_font,
        composite,
        subset,
        encoding,
        first_char,
        widths,
        cid_widths,
        default_width,
        missing_width,
        standard,
        to_unicode,
    })
}

/// Parse `/W` and `/DW` from a Type0 font's descendant CIDFont.
///
/// This handles both `[c [w1 w2 ...]]` and `[c_first c_last w]` forms.
fn parse_cid_widths(
    document: &Document,
    dictionary: &Dictionary,
) -> Result<(BTreeMap<u32, u16>, u16), TextEditError> {
    let descendant = match resolve(document, dictionary.get("DescendantFonts"))? {
        Some(Object::Array(items)) => match items.first() {
            Some(Object::Reference(id)) => document.object(*id)?,
            Some(value) => value.clone(),
            None => return Ok((BTreeMap::new(), 1000)),
        },
        _ => return Ok((BTreeMap::new(), 1000)),
    };
    let Some(descendant) = descendant.as_dictionary() else {
        return Ok((BTreeMap::new(), 1000));
    };
    // `/W`, its lists and `/DW` may all be stored as separate objects.
    let default_width = resolve(document, descendant.get("DW"))?
        .as_ref()
        .and_then(Object::as_i64)
        .and_then(|value| u16::try_from(value).ok())
        .unwrap_or(1000);
    let mut widths = BTreeMap::new();
    let Some(Object::Array(items)) = resolve(document, descendant.get("W"))? else {
        return Ok((widths, default_width));
    };
    let items = items
        .iter()
        .map(|item| Ok(resolve(document, Some(item))?.unwrap_or(Object::Null)))
        .collect::<Result<Vec<Object>, TextEditError>>()?;
    let mut budget = 1_000_000i64;
    let mut index = 0usize;
    while index < items.len() {
        let Some(first) = items[index].as_i64() else {
            index += 1;
            continue;
        };
        match items.get(index + 1) {
            Some(Object::Array(values)) => {
                for (offset, value) in values.iter().take(65_536).enumerate() {
                    if let Some(width) = value.as_f64() {
                        let cid = first.saturating_add(offset as i64);
                        if let Ok(cid) = u32::try_from(cid) {
                            widths.insert(cid, width.round().clamp(0.0, 65535.0) as u16);
                        }
                    }
                }
                index += 2;
            }
            Some(second) => {
                let Some(last) = second.as_i64() else {
                    index += 1;
                    continue;
                };
                let Some(width) = items.get(index + 2).and_then(Object::as_f64) else {
                    index += 1;
                    continue;
                };
                // A few ranges cover every code; a file with endless ones must
                // not keep the program busy.
                let size = last.saturating_sub(first).clamp(0, 65_535);
                budget = budget.saturating_sub(size);
                if first <= last && budget > 0 {
                    for cid in first..=last.min(first.saturating_add(65_535)) {
                        if let Ok(cid) = u32::try_from(cid) {
                            widths.insert(cid, width.round().clamp(0.0, 65535.0) as u16);
                        }
                    }
                }
                index += 3;
            }
            None => break,
        }
    }
    Ok((widths, default_width))
}

/// Decode and parse a `/ToUnicode` stream object.
fn parse_to_unicode(
    document: &Document,
    id: ObjectId,
) -> Result<Option<ToUnicodeMap>, TextEditError> {
    let Ok(Object::Stream { dictionary, data }) = document.object(id) else {
        return Ok(None);
    };
    Ok(parse_to_unicode_stream(&dictionary, &data))
}

/// Decode one `/ToUnicode` stream payload with Flate support.
fn parse_to_unicode_stream(dictionary: &Dictionary, data: &[u8]) -> Option<ToUnicodeMap> {
    let decoded = match dictionary.get("Filter") {
        None => data.to_vec(),
        Some(Object::Name(name)) if name == "FlateDecode" => {
            decode_stream(data, &[Filter::FlateDecode(FlateParams::default())]).ok()?
        }
        _ => return None,
    };
    ToUnicodeMap::parse(&decoded).ok()
}

// ---------------------------------------------------------------------------
// Content stream scanner
// ---------------------------------------------------------------------------

/// One text-showing operator as found in the content stream.
#[derive(Clone, Debug)]
struct RawRun {
    text: String,
    font: String,
    font_size: f64,
    /// Quarter turns; the coordinates below are in that turned frame.
    turn: u8,
    start_x: f64,
    start_y: f64,
    end_x: f64,
    matrix: [f64; 6],
    block: Option<String>,
    show_start: usize,
    show_end: usize,
    show: ShowState,
}

/// A 2D affine matrix in PDF `[a b c d e f]` order.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Matrix(pub(crate) [f64; 6]);

impl Matrix {
    pub(crate) fn identity() -> Self {
        Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    }

    pub(crate) fn translate(tx: f64, ty: f64) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, tx, ty])
    }

    pub(crate) fn multiply(left: Self, right: Self) -> Self {
        let a = left.0;
        let b = right.0;
        Self([
            a[0] * b[0] + a[1] * b[2],
            a[0] * b[1] + a[1] * b[3],
            a[2] * b[0] + a[3] * b[2],
            a[2] * b[1] + a[3] * b[3],
            a[4] * b[0] + a[5] * b[2] + b[4],
            a[4] * b[1] + a[5] * b[3] + b[5],
        ])
    }

    pub(crate) fn point(self) -> (f64, f64) {
        (self.0[4], self.0[5])
    }
}

/// One operand parsed from a content stream.
#[derive(Clone, Debug)]
pub(crate) enum Operand {
    Number(f64),
    Name(String),
    Text(Vec<u8>),
    Array(Vec<Operand>),
    Dictionary(Vec<(String, Operand)>),
    Other,
}

impl Operand {
    pub(crate) fn as_name(&self) -> Option<&str> {
        match self {
            Self::Name(name) => Some(name),
            _ => None,
        }
    }

    pub(crate) fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }
}

/// Text state saved by `q` and restored by `Q`.
#[derive(Clone)]
struct GraphicsState {
    ctm: Matrix,
    font: String,
    font_size: f64,
    leading: f64,
    char_spacing: f64,
    word_spacing: f64,
    horizontal_scale: f64,
    fill: [Option<(usize, usize)>; 2],
}

impl GraphicsState {
    fn new() -> Self {
        Self {
            ctm: Matrix::identity(),
            font: String::new(),
            font_size: 0.0,
            leading: 0.0,
            char_spacing: 0.0,
            word_spacing: 0.0,
            horizontal_scale: 1.0,
            fill: [None; 2],
        }
    }
}

/// One marked-content section.
#[derive(Clone)]
struct BlockMark {
    key: String,
}

/// An inline image (`BI ... ID ... EI`) retained by the tokenizer.
///
/// `dictionary` holds the direct key/value pairs between `BI` and `ID`.
/// `sample_start..sample_end` is the exact byte range of the image samples: it
/// begins immediately after `ID` and its single white-space character and ends
/// immediately before the white-space that precedes `EI`. `object_end` is just
/// past `EI`, so a caller can replace the whole object in place.
#[derive(Clone, Debug)]
pub(crate) struct InlineImage {
    /// Direct dictionary entries written between `BI` and `ID`.
    pub(crate) dictionary: Vec<(String, Operand)>,
    /// Byte offset of the first sample byte.
    pub(crate) sample_start: usize,
    /// Byte offset just past the last sample byte.
    pub(crate) sample_end: usize,
    /// Byte offset just past the `EI` keyword.
    pub(crate) object_end: usize,
    /// `false` when the sample span could not be delimited with certainty and a
    /// caller must fail closed rather than guess where the data ends.
    pub(crate) sample_confident: bool,
}

/// A tokenized operator with its byte span.
#[derive(Debug)]
pub(crate) struct Operator {
    pub(crate) name: String,
    pub(crate) operands: Vec<Operand>,
    pub(crate) start: usize,
    pub(crate) end: usize,
    /// Populated only for `BI`: the retained inline-image dictionary and sample
    /// span. `None` for every other operator.
    pub(crate) inline: Option<InlineImage>,
}

/// Scan a content stream into text-showing runs with geometry.
fn scan_runs(
    content: &[u8],
    fonts: &BTreeMap<String, FontInfo>,
) -> Result<Vec<RawRun>, TextEditError> {
    let operators = tokenize(content)?;
    let mut runs = Vec::new();
    let mut state = GraphicsState::new();
    let mut saved: Vec<GraphicsState> = Vec::new();
    let mut text_matrix = Matrix::identity();
    let mut line_matrix = Matrix::identity();
    let mut marks: Vec<BlockMark> = Vec::new();
    let mut mark_counter = 0usize;

    for operator in operators {
        match operator.name.as_str() {
            "q" => saved.push(state.clone()),
            "Q" => {
                if let Some(previous) = saved.pop() {
                    state = previous;
                }
            }
            "cm" => {
                if let Some(matrix) = matrix_from(&operator.operands) {
                    state.ctm = Matrix::multiply(matrix, state.ctm);
                }
            }
            "BT" => {
                text_matrix = Matrix::identity();
                line_matrix = Matrix::identity();
            }
            "Tf" => {
                if let Some(Operand::Name(name)) = operator.operands.first() {
                    state.font = name.clone();
                }
                if let Some(size) = operator.operands.get(1).and_then(Operand::as_number) {
                    state.font_size = size;
                }
            }
            "Td" | "TD" => {
                let tx = operator
                    .operands
                    .first()
                    .and_then(Operand::as_number)
                    .unwrap_or(0.0);
                let ty = operator
                    .operands
                    .get(1)
                    .and_then(Operand::as_number)
                    .unwrap_or(0.0);
                if operator.name == "TD" {
                    state.leading = -ty;
                }
                line_matrix = Matrix::multiply(Matrix::translate(tx, ty), line_matrix);
                text_matrix = line_matrix;
            }
            "Tm" => {
                if let Some(matrix) = matrix_from(&operator.operands) {
                    text_matrix = matrix;
                    line_matrix = matrix;
                }
            }
            "T*" => {
                line_matrix = Matrix::multiply(Matrix::translate(0.0, -state.leading), line_matrix);
                text_matrix = line_matrix;
            }
            "TL" => {
                if let Some(leading) = operator.operands.first().and_then(Operand::as_number) {
                    state.leading = leading;
                }
            }
            "Tc" => {
                if let Some(value) = operator.operands.first().and_then(Operand::as_number) {
                    state.char_spacing = value;
                }
            }
            "Tw" => {
                if let Some(value) = operator.operands.first().and_then(Operand::as_number) {
                    state.word_spacing = value;
                }
            }
            "Tz" => {
                if let Some(value) = operator.operands.first().and_then(Operand::as_number) {
                    state.horizontal_scale = value / 100.0;
                }
            }
            "Ts" => {}
            "g" | "rg" | "k" | "cs" => {
                state.fill = [Some((operator.start, operator.end)), None];
            }
            "sc" | "scn" => state.fill[1] = Some((operator.start, operator.end)),
            "Tj" => {
                if let Some(Operand::Text(bytes)) = operator.operands.last() {
                    let start_matrix = text_matrix.0;
                    let start = Matrix::multiply(text_matrix, state.ctm).point();
                    let text = fonts.get(&state.font).map(|font| font.decode(bytes));
                    advance_over(bytes, fonts.get(&state.font), &state, &mut text_matrix);
                    let end = Matrix::multiply(text_matrix, state.ctm).point();
                    push_run(
                        &mut runs,
                        ShownRun {
                            text,
                            state: state.clone(),
                            start,
                            end,
                            matrix: start_matrix,
                            block: current_block(&marks),
                            show_start: operator.start,
                            show_end: operator.end,
                            operator: ShowOperator::Show,
                            line_matrix,
                            before: Matrix(start_matrix),
                            after: text_matrix,
                        },
                    );
                }
            }
            "TJ" => {
                if let Some(Operand::Array(items)) = operator.operands.last() {
                    let before = text_matrix;
                    let mut start_matrix = text_matrix.0;
                    let mut start = Matrix::multiply(text_matrix, state.ctm).point();
                    let mut text = String::new();
                    for item in items {
                        match item {
                            Operand::Text(bytes) => {
                                // Numbers before the first glyph only place it.
                                if text.is_empty() {
                                    start_matrix = text_matrix.0;
                                    start = Matrix::multiply(text_matrix, state.ctm).point();
                                }
                                if let Some(font) = fonts.get(&state.font) {
                                    text.push_str(&font.decode(bytes));
                                }
                                advance_over(
                                    bytes,
                                    fonts.get(&state.font),
                                    &state,
                                    &mut text_matrix,
                                );
                            }
                            Operand::Number(adjustment) => {
                                if -adjustment >= WORD_GAP
                                    && !text.is_empty()
                                    && !text.ends_with(char::is_whitespace)
                                {
                                    text.push(' ');
                                }
                                let shift =
                                    -adjustment / 1000.0 * state.font_size * state.horizontal_scale;
                                text_matrix =
                                    Matrix::multiply(Matrix::translate(shift, 0.0), text_matrix);
                            }
                            _ => {}
                        }
                    }
                    let end = Matrix::multiply(text_matrix, state.ctm).point();
                    push_run(
                        &mut runs,
                        ShownRun {
                            text: Some(text),
                            state: state.clone(),
                            start,
                            end,
                            matrix: start_matrix,
                            block: current_block(&marks),
                            show_start: operator.start,
                            show_end: operator.end,
                            operator: ShowOperator::Show,
                            line_matrix,
                            before,
                            after: text_matrix,
                        },
                    );
                }
            }
            "'" => {
                line_matrix = Matrix::multiply(Matrix::translate(0.0, -state.leading), line_matrix);
                text_matrix = line_matrix;
                if let Some(Operand::Text(bytes)) = operator.operands.last() {
                    let start_matrix = text_matrix.0;
                    let start = Matrix::multiply(text_matrix, state.ctm).point();
                    let text = fonts.get(&state.font).map(|font| font.decode(bytes));
                    advance_over(bytes, fonts.get(&state.font), &state, &mut text_matrix);
                    let end = Matrix::multiply(text_matrix, state.ctm).point();
                    push_run(
                        &mut runs,
                        ShownRun {
                            text,
                            state: state.clone(),
                            start,
                            end,
                            matrix: start_matrix,
                            block: current_block(&marks),
                            show_start: operator.start,
                            show_end: operator.end,
                            operator: ShowOperator::NextLine,
                            line_matrix,
                            before: line_matrix,
                            after: text_matrix,
                        },
                    );
                }
            }
            "\"" => {
                if operator.operands.len() >= 3 {
                    if let Some(value) = operator.operands[0].as_number() {
                        state.word_spacing = value;
                    }
                    if let Some(value) = operator.operands[1].as_number() {
                        state.char_spacing = value;
                    }
                }
                line_matrix = Matrix::multiply(Matrix::translate(0.0, -state.leading), line_matrix);
                text_matrix = line_matrix;
                if let Some(Operand::Text(bytes)) = operator.operands.last() {
                    let start_matrix = text_matrix.0;
                    let start = Matrix::multiply(text_matrix, state.ctm).point();
                    let text = fonts.get(&state.font).map(|font| font.decode(bytes));
                    advance_over(bytes, fonts.get(&state.font), &state, &mut text_matrix);
                    let end = Matrix::multiply(text_matrix, state.ctm).point();
                    push_run(
                        &mut runs,
                        ShownRun {
                            text,
                            state: state.clone(),
                            start,
                            end,
                            matrix: start_matrix,
                            block: current_block(&marks),
                            show_start: operator.start,
                            show_end: operator.end,
                            operator: ShowOperator::SpacedNextLine,
                            line_matrix,
                            before: line_matrix,
                            after: text_matrix,
                        },
                    );
                }
            }
            "BDC" | "BMC" => {
                mark_counter = mark_counter.saturating_add(1);
                let tag = operator
                    .operands
                    .first()
                    .and_then(Operand::as_name)
                    .unwrap_or("")
                    .to_owned();
                let mcid = operator
                    .operands
                    .get(1)
                    .and_then(|operand| match operand {
                        Operand::Dictionary(entries) => entries
                            .iter()
                            .find(|(key, _)| key == "MCID")
                            .and_then(|(_, value)| value.as_number()),
                        _ => None,
                    })
                    .map(|value| value as i64);
                let key = match mcid {
                    Some(mcid) => format!("{tag}#{mcid}"),
                    None => format!("{tag}#{mark_counter}"),
                };
                marks.push(BlockMark { key });
            }
            "EMC" => {
                marks.pop();
            }
            _ => {}
        }
    }
    Ok(runs)
}

/// Name of the current marked-content paragraph, when one is open.
fn current_block(marks: &[BlockMark]) -> Option<String> {
    marks.last().map(|mark| mark.key.clone())
}

/// One shown string ready to be recorded.
struct ShownRun {
    text: Option<String>,
    state: GraphicsState,
    start: (f64, f64),
    end: (f64, f64),
    matrix: [f64; 6],
    block: Option<String>,
    show_start: usize,
    show_end: usize,
    operator: ShowOperator,
    line_matrix: Matrix,
    /// Text matrix before and after the operator.
    before: Matrix,
    after: Matrix,
}

/// How far the start of `at` lies along the text line of `line`, in text space.
fn text_offset(line: Matrix, at: Matrix) -> f64 {
    let [right, up, _, _, x, y] = line.0;
    let [.., to_x, to_y] = at.0;
    let square = right * right + up * up;
    if square > 0.0 {
        ((to_x - x) * right + (to_y - y) * up) / square
    } else {
        0.0
    }
}

/// Record one shown string as a run when it has visible text.
fn push_run(runs: &mut Vec<RawRun>, shown: ShownRun) {
    let Some(text) = shown.text else {
        return;
    };
    if text.trim().is_empty() {
        return;
    }
    let placed = Matrix::multiply(Matrix(shown.matrix), shown.state.ctm);
    let turn = quarter_turn(placed);
    let [a, b, c, d, ..] = placed.0;
    let length = |x: f64, y: f64| {
        let length = x.hypot(y);
        if length.is_finite() && length > 0.0 {
            length
        } else {
            1.0
        }
    };
    let start = to_line_frame(turn, shown.start);
    runs.push(RawRun {
        text,
        font: shown.state.font,
        font_size: shown.state.font_size,
        turn,
        start_x: start.0,
        start_y: start.1,
        end_x: to_line_frame(turn, shown.end).0,
        matrix: shown.matrix,
        block: shown.block,
        show_start: shown.show_start,
        show_end: shown.show_end,
        show: ShowState {
            operator: shown.operator,
            line_matrix: shown.line_matrix.0,
            scale: (length(a, b), length(c, d)),
            char_spacing: shown.state.char_spacing,
            word_spacing: shown.state.word_spacing,
            horizontal_scale: shown.state.horizontal_scale,
            ctm: shown.state.ctm.0,
            fill: shown.state.fill,
            span: (
                text_offset(shown.line_matrix, shown.before),
                text_offset(shown.line_matrix, shown.after),
            ),
        },
    });
}

/// Counter-clockwise quarter turns that `matrix` gives to upright text.
///
/// Slanted, mirrored and skewed text reports zero and keeps the horizontal
/// approximation.
fn quarter_turn(matrix: Matrix) -> u8 {
    let [a, b, c, d, ..] = matrix.0;
    let small = |value: f64, other: f64| value.abs() <= other.abs() * 0.01;
    if small(a, b) && small(d, c) && b * c < 0.0 {
        if b > 0.0 { 1 } else { 3 }
    } else if small(b, a) && small(c, d) && a < 0.0 && d < 0.0 {
        2
    } else {
        0
    }
}

/// Turn a user-space point so that text with `turn` reads left to right.
fn to_line_frame(turn: u8, (x, y): (f64, f64)) -> (f64, f64) {
    match turn {
        1 => (y, -x),
        2 => (-x, -y),
        3 => (-y, x),
        _ => (x, y),
    }
}

/// The inverse of [`to_line_frame`].
fn from_line_frame(turn: u8, (along, up): (f64, f64)) -> (f64, f64) {
    match turn {
        1 => (-up, along),
        2 => (-along, -up),
        3 => (up, -along),
        _ => (along, up),
    }
}

/// The linear part of the text matrix for `turn`, as `a b c d` operands.
fn turn_operands(turn: u8) -> &'static str {
    match turn {
        1 => "0 1 -1 0",
        2 => "-1 0 0 -1",
        3 => "0 -1 1 0",
        _ => "1 0 0 1",
    }
}

/// A matrix as the six operands of `Tm`.
fn matrix_operands(matrix: Matrix) -> String {
    let [a, b, c, d, e, f] = matrix.0;
    format!("{a:.6} {b:.6} {c:.6} {d:.6} {e:.4} {f:.4}")
}

/// How long the lines in `rect` are, and how long they may grow on the page.
fn line_length_and_room(media_box: Rect, rect: Rect, turn: u8) -> (f64, f64) {
    let (length, room) = match turn {
        1 => (rect.height(), media_box.y1() - rect.y0()),
        2 => (rect.width(), rect.x1() - media_box.x0()),
        3 => (rect.height(), rect.y1() - media_box.y0()),
        _ => (rect.width(), media_box.x1() - rect.x0()),
    };
    (f64::from(length), f64::from(room))
}

/// Advance `text_matrix` over one shown string and return the text-space advance.
fn advance_over(
    bytes: &[u8],
    font: Option<&FontInfo>,
    state: &GraphicsState,
    text_matrix: &mut Matrix,
) -> f64 {
    let Some(font) = font else {
        return 0.0;
    };
    let mut advance = 0.0;
    for (code, _) in font.code_units(bytes) {
        let mut width = font.width_of_code(code) / 1000.0 * state.font_size;
        width += state.char_spacing;
        if code == 32 {
            width += state.word_spacing;
        }
        advance += width;
    }
    advance *= state.horizontal_scale;
    *text_matrix = Matrix::multiply(Matrix::translate(advance, 0.0), *text_matrix);
    advance
}

/// Build a matrix from the six leading numeric operands.
fn matrix_from(operands: &[Operand]) -> Option<Matrix> {
    if operands.len() < 6 {
        return None;
    }
    let values: Option<Vec<f64>> = operands.iter().take(6).map(Operand::as_number).collect();
    let values = values?;
    Some(Matrix([
        values[0], values[1], values[2], values[3], values[4], values[5],
    ]))
}

// ---------------------------------------------------------------------------
// Content tokenizer
// ---------------------------------------------------------------------------

/// Tokenize a content stream into operators with their byte spans.
///
/// Inline image data (`BI ... ID ... EI`) is skipped so binary bytes never
/// become operators. Malformed nesting and truncated strings are typed errors.
pub(crate) fn tokenize(content: &[u8]) -> Result<Vec<Operator>, TextEditError> {
    let mut parser = ContentParser {
        data: content,
        position: 0,
    };
    let mut operators = Vec::new();
    let mut operands = Vec::new();
    let mut first_operand: Option<usize> = None;
    loop {
        parser.skip_whitespace();
        if parser.position >= parser.data.len() {
            break;
        }
        let token_start = parser.position;
        let Some(operand) = parser.parse_operand()? else {
            break;
        };
        match operand {
            ParsedToken::Operator(name) => {
                let end = parser.position;
                let start = first_operand.take().unwrap_or(token_start);
                let inline = if name == "BI" {
                    Some(parser.parse_inline_image()?)
                } else {
                    None
                };
                operators.push(Operator {
                    name,
                    operands: std::mem::take(&mut operands),
                    start,
                    end,
                    inline,
                });
            }
            ParsedToken::Operand(value) => {
                if first_operand.is_none() {
                    first_operand = Some(token_start);
                }
                operands.push(value);
            }
        }
    }
    Ok(operators)
}

/// One parsed token.
enum ParsedToken {
    Operand(Operand),
    Operator(String),
}

/// A bounds-checked content-stream lexer.
struct ContentParser<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> ContentParser<'a> {
    fn byte(&self) -> Option<u8> {
        self.data.get(self.position).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(byte) = self.byte() {
            match byte {
                b'\0' | b'\t' | b'\n' | b'\x0C' | b'\r' | b' ' => self.position += 1,
                b'%' => {
                    while let Some(byte) = self.byte() {
                        self.position += 1;
                        if byte == b'\n' || byte == b'\r' {
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
    }

    fn parse_operand(&mut self) -> Result<Option<ParsedToken>, TextEditError> {
        self.skip_whitespace();
        let Some(byte) = self.byte() else {
            return Ok(None);
        };
        match byte {
            b'/' => {
                self.position += 1;
                Ok(Some(ParsedToken::Operand(Operand::Name(self.read_name()?))))
            }
            b'(' => {
                self.position += 1;
                Ok(Some(ParsedToken::Operand(Operand::Text(
                    self.read_literal_string()?,
                ))))
            }
            b'<' if self.data.get(self.position + 1) == Some(&b'<') => {
                self.position += 2;
                Ok(Some(ParsedToken::Operand(Operand::Dictionary(
                    self.read_dictionary()?,
                ))))
            }
            b'<' => {
                self.position += 1;
                Ok(Some(ParsedToken::Operand(Operand::Text(
                    self.read_hex_string()?,
                ))))
            }
            b'[' => {
                self.position += 1;
                Ok(Some(ParsedToken::Operand(Operand::Array(
                    self.read_array()?,
                ))))
            }
            b']' | b'>' | b')' | b'}' | b'{' => {
                self.position += 1;
                Ok(None)
            }
            _ => {
                let start = self.position;
                while let Some(byte) = self.byte() {
                    if is_delimiter(byte) || byte.is_ascii_whitespace() {
                        break;
                    }
                    self.position += 1;
                }
                if start == self.position {
                    self.position += 1;
                    return Ok(None);
                }
                let token = &self.data[start..self.position];
                if let Ok(text) = std::str::from_utf8(token) {
                    if let Ok(value) = text.parse::<f64>() {
                        return Ok(Some(ParsedToken::Operand(Operand::Number(value))));
                    }
                    if text == "true" || text == "false" || text == "null" {
                        return Ok(Some(ParsedToken::Operand(Operand::Other)));
                    }
                    return Ok(Some(ParsedToken::Operator(text.to_owned())));
                }
                Ok(None)
            }
        }
    }

    fn read_name(&mut self) -> Result<String, TextEditError> {
        let mut name = String::new();
        while let Some(byte) = self.byte() {
            if is_delimiter(byte) || byte.is_ascii_whitespace() {
                break;
            }
            if byte == b'#'
                && let (Some(high), Some(low)) = (
                    self.data.get(self.position + 1).copied(),
                    self.data.get(self.position + 2).copied(),
                )
                && let (Some(high), Some(low)) = (hex_value(high), hex_value(low))
            {
                name.push(char::from(high * 16 + low));
                self.position += 3;
                continue;
            }
            name.push(char::from(byte));
            self.position += 1;
        }
        Ok(name)
    }

    fn read_literal_string(&mut self) -> Result<Vec<u8>, TextEditError> {
        let mut out = Vec::new();
        let mut depth = 1usize;
        while let Some(byte) = self.byte() {
            self.position += 1;
            match byte {
                b'\\' => self.read_escape(&mut out)?,
                b'(' => {
                    depth += 1;
                    out.push(byte);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(out);
                    }
                    out.push(byte);
                }
                _ => out.push(byte),
            }
        }
        Err(TextEditError::MalformedContent(
            "unterminated literal string".to_owned(),
        ))
    }

    fn read_escape(&mut self, out: &mut Vec<u8>) -> Result<(), TextEditError> {
        let Some(byte) = self.byte() else {
            return Err(TextEditError::MalformedContent(
                "truncated string escape".to_owned(),
            ));
        };
        self.position += 1;
        match byte {
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'b' => out.push(0x08),
            b'f' => out.push(0x0C),
            b'(' | b')' | b'\\' => out.push(byte),
            b'\n' => {}
            b'\r' => {
                if self.byte() == Some(b'\n') {
                    self.position += 1;
                }
            }
            b'0'..=b'7' => {
                let mut value = u16::from(byte - b'0');
                for _ in 0..2 {
                    match self.byte() {
                        Some(next @ b'0'..=b'7') => {
                            value = value * 8 + u16::from(next - b'0');
                            self.position += 1;
                        }
                        _ => break,
                    }
                }
                out.push((value & 0xFF) as u8);
            }
            other => out.push(other),
        }
        Ok(())
    }

    fn read_hex_string(&mut self) -> Result<Vec<u8>, TextEditError> {
        let mut digits = Vec::new();
        while let Some(byte) = self.byte() {
            self.position += 1;
            if byte == b'>' {
                break;
            }
            if byte.is_ascii_whitespace() {
                continue;
            }
            let Some(value) = hex_value(byte) else {
                return Err(TextEditError::MalformedContent(
                    "invalid hex string digit".to_owned(),
                ));
            };
            digits.push(value);
        }
        if digits.len() % 2 == 1 {
            digits.push(0);
        }
        Ok(digits
            .chunks(2)
            .map(|pair| (pair[0] << 4) | pair[1])
            .collect())
    }

    fn read_array(&mut self) -> Result<Vec<Operand>, TextEditError> {
        let mut array = Vec::new();
        loop {
            self.skip_whitespace();
            match self.byte() {
                None => {
                    return Err(TextEditError::MalformedContent(
                        "unterminated array".to_owned(),
                    ));
                }
                Some(b']') => {
                    self.position += 1;
                    return Ok(array);
                }
                _ => {}
            }
            match self.parse_operand()? {
                Some(ParsedToken::Operand(value)) => array.push(value),
                Some(ParsedToken::Operator(_)) | None => {
                    return Err(TextEditError::MalformedContent(
                        "operator inside array".to_owned(),
                    ));
                }
            }
        }
    }

    fn read_dictionary(&mut self) -> Result<Vec<(String, Operand)>, TextEditError> {
        let mut dictionary = Vec::new();
        loop {
            self.skip_whitespace();
            if self.data.get(self.position..self.position + 2) == Some(b">>") {
                self.position += 2;
                return Ok(dictionary);
            }
            let Some(ParsedToken::Operand(Operand::Name(key))) = self.parse_operand()? else {
                return Err(TextEditError::MalformedContent(
                    "dictionary key is not a name".to_owned(),
                ));
            };
            let Some(ParsedToken::Operand(value)) = self.parse_operand()? else {
                return Err(TextEditError::MalformedContent(
                    "dictionary value is missing".to_owned(),
                ));
            };
            dictionary.push((key, value));
        }
    }

    /// Parse an inline image whose `BI` keyword has just been consumed.
    ///
    /// The dictionary key/value pairs are read with the normal content lexer up
    /// to the `ID` operator. When the dictionary gives enough information to
    /// compute an unfiltered sample length, that length is authoritative: the
    /// bytes before `EI` are fixed and a binary byte that merely spells `EI`
    /// cannot shift the span. For filtered images (notably `DCTDecode`) the
    /// length is not derivable, so `EI` is located with the PDF terminator rules
    /// — whitespace before `EI`, and whitespace, a delimiter or end of data
    /// after it — which keeps embedded `EI`-like bytes from being mistaken for
    /// the terminator.
    fn parse_inline_image(&mut self) -> Result<InlineImage, TextEditError> {
        let mut dictionary = Vec::new();
        loop {
            self.skip_whitespace();
            match self.parse_operand()? {
                Some(ParsedToken::Operator(name)) if name == "ID" => break,
                Some(ParsedToken::Operand(Operand::Name(key))) => {
                    let value = match self.parse_operand()? {
                        Some(ParsedToken::Operand(value)) => value,
                        _ => {
                            return Err(TextEditError::MalformedContent(
                                "inline image dictionary value is missing".to_owned(),
                            ));
                        }
                    };
                    dictionary.push((key, value));
                }
                _ => {
                    return Err(TextEditError::MalformedContent(
                        "inline image dictionary is malformed".to_owned(),
                    ));
                }
            }
        }

        // The spec requires exactly one white-space character after `ID`, and
        // it is not part of the sample data.
        if !self.byte().is_some_and(is_pdf_whitespace) {
            return Err(TextEditError::MalformedContent(
                "inline image ID is not followed by white space".to_owned(),
            ));
        }
        self.position += 1;
        let sample_start = self.position;

        let (sample_end, object_end, confident) = match unfiltered_sample_length(&dictionary) {
            Some(length) => {
                let candidate = sample_start.saturating_add(length);
                match self.ei_terminator_at(candidate) {
                    Some(after) => (candidate, after, true),
                    None => {
                        // The declared dimensions disagree with the bytes. The
                        // scanner still finds a boundary, but it is not certain.
                        let (end, after) = self.scan_ei(sample_start)?;
                        (end, after, false)
                    }
                }
            }
            None => {
                let (end, after) = self.scan_ei(sample_start)?;
                (end, after, true)
            }
        };
        self.position = object_end;
        Ok(InlineImage {
            dictionary,
            sample_start,
            sample_end,
            object_end,
            sample_confident: confident,
        })
    }

    /// Return the offset just past `EI` when the bytes at `at` are a conforming
    /// terminator: optional white space followed by `EI` and then white space,
    /// a delimiter or the end of the data.
    fn ei_terminator_at(&self, at: usize) -> Option<usize> {
        if at > self.data.len() {
            return None;
        }
        let mut cursor = at;
        while cursor < self.data.len() && is_pdf_whitespace(self.data[cursor]) {
            cursor += 1;
        }
        if self.data.get(cursor..cursor + 2) == Some(b"EI")
            && self
                .data
                .get(cursor + 2)
                .is_none_or(|byte| is_pdf_whitespace(*byte) || is_delimiter(*byte))
        {
            Some(cursor + 2)
        } else {
            None
        }
    }

    /// Find the first PDF-conforming `EI` terminator at or after `from`, and
    /// return `(sample_end, object_end)`. `sample_end` excludes the white-space
    /// that separates the samples from `EI`.
    fn scan_ei(&self, from: usize) -> Result<(usize, usize), TextEditError> {
        let mut cursor = from;
        while cursor + 1 < self.data.len() {
            if self.data.get(cursor..cursor + 2) == Some(b"EI")
                && (cursor == from || is_pdf_whitespace(self.data[cursor - 1]))
                && self
                    .data
                    .get(cursor + 2)
                    .is_none_or(|byte| is_pdf_whitespace(*byte) || is_delimiter(*byte))
            {
                let sample_end = if cursor > from && is_pdf_whitespace(self.data[cursor - 1]) {
                    cursor - 1
                } else {
                    cursor
                };
                return Ok((sample_end, cursor + 2));
            }
            cursor += 1;
        }
        Err(TextEditError::MalformedContent(
            "unterminated inline image".to_owned(),
        ))
    }
}

/// Return the expected length of an unfiltered inline image's samples, when the
/// dictionary provides enough information to compute it exactly.
fn unfiltered_sample_length(dictionary: &[(String, Operand)]) -> Option<usize> {
    let get = |key: &str| -> Option<&Operand> {
        dictionary
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    };
    // A filter changes the encoded length, so dimensions no longer bound it.
    if get("F").is_some() || get("Filter").is_some() {
        return None;
    }
    let integer = |key: &str| -> Option<usize> {
        let value = get(key)?.as_number()?;
        if value.is_finite() && value >= 0.0 && value.fract() == 0.0 {
            usize::try_from(value as u64).ok()
        } else {
            None
        }
    };
    let width = integer("W")?;
    let height = integer("H")?;
    if width == 0 || height == 0 {
        return None;
    }
    let bits = integer("BPC").unwrap_or(8);
    let components = inline_color_components(get("CS")?)?;
    let row_bits = width.checked_mul(components)?.checked_mul(bits)?;
    let row_bytes = row_bits.checked_add(7)? / 8;
    row_bytes.checked_mul(height)
}

/// Number of colour components declared by an inline `/CS` value, when known.
fn inline_color_components(value: &Operand) -> Option<usize> {
    match value {
        Operand::Name(name) => match name.as_str() {
            "G" | "DeviceGray" | "I" => Some(1),
            "RGB" | "DeviceRGB" => Some(3),
            "CMYK" | "DeviceCMYK" => Some(4),
            _ => None,
        },
        Operand::Array(items) => match items.first().and_then(Operand::as_name)? {
            "Indexed" | "I" => Some(1),
            "DeviceGray" | "G" | "CalGray" => Some(1),
            "DeviceRGB" | "RGB" | "CalRGB" | "Lab" => Some(3),
            "DeviceCMYK" | "CMYK" => Some(4),
            _ => None,
        },
        _ => None,
    }
}

/// PDF white-space bytes, used for inline-image terminator detection. Comments
/// are not white space in binary sample data, so they are deliberately absent.
fn is_pdf_whitespace(byte: u8) -> bool {
    matches!(byte, 0 | b'\t' | b'\n' | 0x0C | b'\r' | b' ')
}

/// Return `true` for a PDF delimiter byte.
fn is_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

/// Decode one hexadecimal digit.
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Model construction
// ---------------------------------------------------------------------------

/// Turn raw runs into ordered lines and blocks.
fn build_model(page_index: usize, page: &pdfxi_core::Page, raw: Vec<RawRun>) -> PageTextModel {
    let mut blocks: Vec<Vec<RawRun>> = Vec::new();
    let mut grouped: BTreeMap<String, Vec<RawRun>> = BTreeMap::new();
    let mut unstructured: Vec<RawRun> = Vec::new();
    for run in raw {
        match &run.block {
            Some(key) => grouped.entry(key.clone()).or_default().push(run),
            None => unstructured.push(run),
        }
    }
    // Marked-content paragraphs keep their logical order of first appearance.
    let mut keys: Vec<(usize, String)> = grouped
        .keys()
        .map(|key| {
            let position = grouped
                .get(key)
                .and_then(|runs| runs.first())
                .map(|run| run.show_start)
                .unwrap_or(usize::MAX);
            (position, key.clone())
        })
        .collect();
    keys.sort();
    for (_, key) in keys {
        if let Some(runs) = grouped.remove(&key) {
            blocks.push(runs);
        }
    }
    if !unstructured.is_empty() {
        blocks.extend(cluster_blocks(unstructured));
    }

    let mut model_blocks = Vec::new();
    let mut run_index = 0usize;
    for (block_index, raw_runs) in blocks.into_iter().enumerate() {
        let mut sorted = raw_runs;
        sorted.sort_by(|left, right| {
            left.turn
                .cmp(&right.turn)
                .then_with(|| {
                    right
                        .start_y
                        .partial_cmp(&left.start_y)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| {
                    left.start_x
                        .partial_cmp(&right.start_x)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
        let lines = group_lines(&sorted);
        let mut runs = Vec::new();
        let mut block_rect = None;
        let mut text_lines = Vec::new();
        for (line_index, line) in lines.iter().enumerate() {
            let mut line_rect = None;
            let mut line_indices = Vec::new();
            for raw in line {
                let size = raw.font_size.max(1.0);
                let height = size * 0.8;
                let descent = size * 0.2;
                let low = from_line_frame(raw.turn, (raw.start_x, raw.start_y - descent));
                let high = from_line_frame(raw.turn, (raw.end_x, raw.start_y + height));
                let rect =
                    Rect::saturating(low.0 as f32, low.1 as f32, high.0 as f32, high.1 as f32);
                let start = from_line_frame(raw.turn, (raw.start_x, raw.start_y));
                line_rect = Some(match line_rect {
                    Some(existing) => union(existing, rect),
                    None => rect,
                });
                block_rect = Some(match block_rect {
                    Some(existing) => union(existing, rect),
                    None => rect,
                });
                line_indices.push(run_index);
                runs.push(TextRun {
                    index: run_index,
                    block: block_index,
                    line: line_index,
                    font: raw.font.clone(),
                    font_size: raw.font_size,
                    text: raw.text.clone(),
                    start: Point::new(start.0 as f32, start.1 as f32),
                    matrix: raw.matrix,
                    rect,
                    turn: raw.turn,
                    show_start: raw.show_start,
                    show_end: raw.show_end,
                    state: raw.show,
                });
                run_index += 1;
            }
            if let Some(rect) = line_rect {
                text_lines.push(TextLine {
                    rect,
                    run_indices: line_indices,
                });
            }
        }
        let rect = block_rect.unwrap_or_else(|| {
            Rect::saturating(
                page.media_box.left as f32,
                page.media_box.bottom as f32,
                page.media_box.left as f32,
                page.media_box.bottom as f32,
            )
        });
        let turned = runs.first().is_some_and(|run| run.turn % 2 == 1);
        let length = if turned { rect.height() } else { rect.width() };
        model_blocks.push(TextBlock {
            page_index,
            index: block_index,
            rect,
            width: length.max(MIN_BLOCK_WIDTH as f32),
            lines: text_lines,
            runs,
        });
    }
    PageTextModel {
        page_index,
        blocks: model_blocks,
    }
}

/// Geometric fallback grouping for content without marked content.
fn cluster_blocks(runs: Vec<RawRun>) -> Vec<Vec<RawRun>> {
    let mut sorted = runs;
    sorted.sort_by(|left, right| {
        left.turn
            .cmp(&right.turn)
            .then_with(|| {
                right
                    .start_y
                    .partial_cmp(&left.start_y)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| {
                left.start_x
                    .partial_cmp(&right.start_x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    let mut blocks: Vec<Vec<RawRun>> = Vec::new();
    for run in sorted {
        let mut placed = false;
        if let Some(block) = blocks.last_mut()
            && let Some(previous) = block.last()
            && previous.turn == run.turn
        {
            let size = previous.font_size.max(1.0);
            let gap = previous.start_y - run.start_y;
            let horizontal_overlap =
                previous.start_x.min(run.end_x) - run.start_x.max(previous.start_x);
            let same_line = gap.abs() <= size * 0.5;
            let within_paragraph = gap >= 0.0 && gap <= size * 1.8;
            if same_line || (within_paragraph && horizontal_overlap >= 0.0) {
                block.push(run.clone());
                placed = true;
            }
        }
        if !placed {
            blocks.push(vec![run]);
        }
    }
    blocks
}

/// Split a block's baseline-sorted runs into lines.
fn group_lines(runs: &[RawRun]) -> Vec<Vec<RawRun>> {
    let mut lines: Vec<Vec<RawRun>> = Vec::new();
    for run in runs {
        let tolerance = run.font_size.max(1.0) * 0.5;
        if let Some(line) = lines.last_mut()
            && let Some(first) = line.first()
            && first.turn == run.turn
            && (first.start_y - run.start_y).abs() <= tolerance
        {
            line.push(run.clone());
            continue;
        }
        lines.push(vec![run.clone()]);
    }
    lines
}

/// Union of two rectangles.
fn union(left: Rect, right: Rect) -> Rect {
    Rect::saturating(
        left.x0().min(right.x0()),
        left.y0().min(right.y0()),
        left.x1().max(right.x1()),
        left.y1().max(right.y1()),
    )
}

// ---------------------------------------------------------------------------
// Byte helpers
// ---------------------------------------------------------------------------

/// Replace byte spans of a content stream, in stream order.
fn splice_spans(content: &[u8], mut spans: Vec<(usize, usize, String)>) -> Vec<u8> {
    spans.sort_by_key(|(start, ..)| *start);
    let mut out = Vec::with_capacity(content.len());
    let mut cursor = 0usize;
    for (start, end, replacement) in spans {
        if start < cursor || end > content.len() || start >= end {
            continue;
        }
        out.extend_from_slice(&content[cursor..start]);
        out.extend_from_slice(replacement.as_bytes());
        cursor = end;
    }
    out.extend_from_slice(&content[cursor..]);
    out
}

/// Lowercase hexadecimal encoding, deterministic and byte-bounded.
fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Allocate `count` unused object identifiers.
pub(crate) fn allocate_ids(
    document: &Document,
    count: usize,
) -> Result<Vec<ObjectId>, TextEditError> {
    let mut candidate = document.allocate_object_number()?;
    let mut ids = Vec::with_capacity(count);
    while ids.len() < count {
        if candidate == 0 || document.is_object_number_used(candidate) {
            candidate = candidate
                .checked_add(1)
                .ok_or(TextEditError::ObjectSpaceExhausted)?;
            continue;
        }
        ids.push(ObjectId::new(candidate, 0));
        candidate = candidate
            .checked_add(1)
            .ok_or(TextEditError::ObjectSpaceExhausted)?;
    }
    Ok(ids)
}

// ---------------------------------------------------------------------------
// Image decoding
// ---------------------------------------------------------------------------

/// One decoded image ready to embed.
struct ImageData {
    width: u32,
    height: u32,
    color_space: &'static str,
    data: Vec<u8>,
    /// Eight-bit alpha plane for `/SMask`, absent when every sample is opaque.
    alpha: Option<Vec<u8>>,
    jpeg: bool,
}

/// Hint shown by the Place signature card when a PNG cannot be decoded.
const PNG_PLACE_FORMAT_HINT: &str =
    "This PNG uses a format PDFXI cannot place. Save it as a normal 8-bit PNG and try again.";

impl ImageData {
    /// Decode an eight-bit PNG into greyscale or RGB samples plus alpha.
    ///
    /// Colour types 0, 2, 3, 4 and 6 are supported at eight bits. Palette,
    /// grey and RGB `tRNS` transparency becomes the alpha plane, which is
    /// dropped again when every sample is opaque so no unnecessary `/SMask` is
    /// written.
    fn from_png(bytes: &[u8]) -> Result<Self, TextEditError> {
        if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
            return Err(TextEditError::Png("missing signature".to_owned()));
        }
        let mut position = 8usize;
        let mut width = 0u32;
        let mut height = 0u32;
        let mut depth = 0u8;
        let mut color_type = 0u8;
        let mut palette: Vec<[u8; 3]> = Vec::new();
        let mut transparency: Option<Vec<u8>> = None;
        let mut idat = Vec::new();
        let mut saw_header = false;
        while position + 8 <= bytes.len() {
            let length = u32::from_be_bytes([
                bytes[position],
                bytes[position + 1],
                bytes[position + 2],
                bytes[position + 3],
            ]) as usize;
            let kind = &bytes[position + 4..position + 8];
            let start = position + 8;
            let end = start
                .checked_add(length)
                .ok_or_else(|| TextEditError::Png("chunk length overflow".to_owned()))?;
            if end + 4 > bytes.len() {
                return Err(TextEditError::Png("truncated chunk".to_owned()));
            }
            let payload = &bytes[start..end];
            match kind {
                b"IHDR" => {
                    if payload.len() < 13 {
                        return Err(TextEditError::Png("truncated IHDR".to_owned()));
                    }
                    width = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                    height = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
                    depth = payload[8];
                    color_type = payload[9];
                    if payload[12] != 0 {
                        return Err(TextEditError::Png(PNG_PLACE_FORMAT_HINT.to_owned()));
                    }
                    if payload[10] != 0 || payload[11] != 0 {
                        return Err(TextEditError::Png(
                            "unsupported PNG compression or filter method".to_owned(),
                        ));
                    }
                    saw_header = true;
                }
                b"PLTE" => {
                    palette = payload
                        .chunks(3)
                        .filter(|chunk| chunk.len() == 3)
                        .map(|chunk| [chunk[0], chunk[1], chunk[2]])
                        .collect();
                }
                b"tRNS" => transparency = Some(payload.to_vec()),
                b"IDAT" => idat.extend_from_slice(payload),
                b"IEND" => break,
                _ => {}
            }
            position = end + 4;
        }
        if !saw_header {
            return Err(TextEditError::Png("missing IHDR".to_owned()));
        }
        if width == 0 || height == 0 || width > 20_000 || height > 20_000 {
            return Err(TextEditError::Png("unsupported dimensions".to_owned()));
        }
        if depth != 8 {
            return Err(TextEditError::Png(PNG_PLACE_FORMAT_HINT.to_owned()));
        }
        let (components, color_space) = match color_type {
            0 => (1usize, "DeviceGray"),
            2 => (3usize, "DeviceRGB"),
            3 => (1usize, "DeviceRGB"),
            4 => (2usize, "DeviceGray"),
            6 => (4usize, "DeviceRGB"),
            other => {
                return Err(TextEditError::Png(format!(
                    "unsupported color type {other}"
                )));
            }
        };
        let palette_indexed = color_type == 3;
        if palette_indexed && palette.is_empty() {
            return Err(TextEditError::Png("palette image has no PLTE".to_owned()));
        }
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| TextEditError::Png("image size overflow".to_owned()))?;
        let stride = (width as usize)
            .checked_mul(components)
            .ok_or_else(|| TextEditError::Png("row stride overflow".to_owned()))?;
        let expected = stride
            .checked_add(1)
            .and_then(|row| row.checked_mul(height as usize))
            .ok_or_else(|| TextEditError::Png("image size overflow".to_owned()))?;
        let raw = decode_stream(&idat, &[Filter::FlateDecode(FlateParams::default())])?;
        if raw.len() < expected {
            return Err(TextEditError::Png("inflated data is truncated".to_owned()));
        }
        let mut samples = vec![
            0u8;
            stride.checked_mul(height as usize).ok_or_else(|| {
                TextEditError::Png("image size overflow".to_owned())
            })?
        ];
        unfilter_png(&raw, &mut samples, stride, height as usize, components)?;
        let (data, alpha) = match color_type {
            0 => {
                let mut alpha = vec![255u8; pixels];
                if let Some(key) = transparency.as_deref().and_then(gray_trns_key) {
                    for (index, sample) in samples.iter().enumerate() {
                        if *sample == key {
                            alpha[index] = 0;
                        }
                    }
                }
                (samples, opaque_or_none(alpha))
            }
            2 => {
                let mut alpha = vec![255u8; pixels];
                if let Some(key) = transparency.as_deref().and_then(rgb_trns_key) {
                    for (index, pixel) in samples.as_chunks::<3>().0.iter().enumerate() {
                        if pixel[0] == key[0] && pixel[1] == key[1] && pixel[2] == key[2] {
                            alpha[index] = 0;
                        }
                    }
                }
                (samples, opaque_or_none(alpha))
            }
            3 => {
                let mut rgb = Vec::with_capacity(
                    pixels
                        .checked_mul(3)
                        .ok_or_else(|| TextEditError::Png("image size overflow".to_owned()))?,
                );
                let mut alpha = vec![255u8; pixels];
                for (index, sample) in samples.iter().enumerate() {
                    let entry = palette
                        .get(usize::from(*sample))
                        .copied()
                        .unwrap_or([0, 0, 0]);
                    rgb.extend_from_slice(&entry);
                    if let Some(value) = transparency
                        .as_ref()
                        .and_then(|trns| trns.get(usize::from(*sample)))
                    {
                        alpha[index] = *value;
                    }
                }
                (rgb, opaque_or_none(alpha))
            }
            4 => {
                let mut gray = Vec::with_capacity(pixels);
                let mut alpha = Vec::with_capacity(pixels);
                for pixel in samples.as_chunks::<2>().0 {
                    gray.push(pixel[0]);
                    alpha.push(pixel[1]);
                }
                (gray, opaque_or_none(alpha))
            }
            _ => {
                let mut rgb = Vec::with_capacity(
                    pixels
                        .checked_mul(3)
                        .ok_or_else(|| TextEditError::Png("image size overflow".to_owned()))?,
                );
                let mut alpha = Vec::with_capacity(pixels);
                for pixel in samples.as_chunks::<4>().0 {
                    rgb.extend_from_slice(&pixel[..3]);
                    alpha.push(pixel[3]);
                }
                (rgb, opaque_or_none(alpha))
            }
        };
        Ok(Self {
            width,
            height,
            color_space,
            data,
            alpha,
            jpeg: false,
        })
    }

    /// Read dimensions and colour space from JPEG markers without re-encoding.
    fn from_jpeg(bytes: &[u8]) -> Result<Self, TextEditError> {
        if bytes.len() < 4 || bytes[..2] != [0xFF, 0xD8] {
            return Err(TextEditError::Jpeg("missing SOI marker".to_owned()));
        }
        let mut position = 2usize;
        while position + 4 <= bytes.len() {
            if bytes[position] != 0xFF {
                position += 1;
                continue;
            }
            let marker = bytes[position + 1];
            if marker == 0xD8 || marker == 0xD9 || (0xD0..=0xD7).contains(&marker) {
                position += 2;
                continue;
            }
            let length = u16::from_be_bytes([bytes[position + 2], bytes[position + 3]]) as usize;
            if length < 2 || position + 2 + length > bytes.len() {
                return Err(TextEditError::Jpeg("truncated marker segment".to_owned()));
            }
            if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                let payload = &bytes[position + 4..position + 2 + length];
                if payload.len() < 6 {
                    return Err(TextEditError::Jpeg("truncated frame header".to_owned()));
                }
                let precision = payload[0];
                if precision != 8 {
                    return Err(TextEditError::Jpeg(
                        "only 8-bit JPEG samples are supported".to_owned(),
                    ));
                }
                let height = u32::from(u16::from_be_bytes([payload[1], payload[2]]));
                let width = u32::from(u16::from_be_bytes([payload[3], payload[4]]));
                let components = payload[5];
                let color_space = match components {
                    1 => "DeviceGray",
                    3 => "DeviceRGB",
                    4 => "DeviceCMYK",
                    _ => {
                        return Err(TextEditError::Jpeg(format!(
                            "unsupported component count {components}"
                        )));
                    }
                };
                if width == 0 || height == 0 {
                    return Err(TextEditError::Jpeg("zero image dimension".to_owned()));
                }
                return Ok(Self {
                    width,
                    height,
                    color_space,
                    data: bytes.to_vec(),
                    alpha: None,
                    jpeg: true,
                });
            }
            position += 2 + length;
        }
        Err(TextEditError::Jpeg(
            "no frame header (SOF) found".to_owned(),
        ))
    }
}

/// The eight-bit grey sample that `tRNS` makes transparent, when it fits.
fn gray_trns_key(bytes: &[u8]) -> Option<u8> {
    let high = *bytes.first()?;
    let low = *bytes.get(1)?;
    u8::try_from(u16::from_be_bytes([high, low])).ok()
}

/// The RGB triple that `tRNS` makes transparent.
fn rgb_trns_key(bytes: &[u8]) -> Option<[u8; 3]> {
    if bytes.len() < 6 {
        return None;
    }
    let channel =
        |offset: usize| u8::try_from(u16::from_be_bytes([bytes[offset], bytes[offset + 1]])).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// Drop a fully opaque alpha plane so no `/SMask` is written.
fn opaque_or_none(alpha: Vec<u8>) -> Option<Vec<u8>> {
    if alpha.iter().all(|value| *value == 255) {
        None
    } else {
        Some(alpha)
    }
}

/// Reverse PNG scanline filters in place.
fn unfilter_png(
    raw: &[u8],
    output: &mut [u8],
    stride: usize,
    height: usize,
    bytes_per_pixel: usize,
) -> Result<(), TextEditError> {
    let mut previous = vec![0u8; stride];
    let mut current = vec![0u8; stride];
    for row in 0..height {
        let filter = raw[row * (stride + 1)];
        let start = row * (stride + 1) + 1;
        current.copy_from_slice(&raw[start..start + stride]);
        match filter {
            0 => {}
            1 => {
                for index in bytes_per_pixel..stride {
                    current[index] = current[index].wrapping_add(current[index - bytes_per_pixel]);
                }
            }
            2 => {
                for index in 0..stride {
                    current[index] = current[index].wrapping_add(previous[index]);
                }
            }
            3 => {
                for index in 0..stride {
                    let left = if index >= bytes_per_pixel {
                        u16::from(current[index - bytes_per_pixel])
                    } else {
                        0
                    };
                    let up = u16::from(previous[index]);
                    current[index] = current[index].wrapping_add(((left + up) / 2) as u8);
                }
            }
            4 => {
                for index in 0..stride {
                    current[index] = current[index].wrapping_add(paeth(
                        if index >= bytes_per_pixel {
                            current[index - bytes_per_pixel]
                        } else {
                            0
                        },
                        previous[index],
                        if index >= bytes_per_pixel {
                            previous[index - bytes_per_pixel]
                        } else {
                            0
                        },
                    ));
                }
            }
            other => {
                return Err(TextEditError::Png(format!(
                    "unsupported scanline filter {other}"
                )));
            }
        }
        output[row * stride..(row + 1) * stride].copy_from_slice(&current);
        previous.copy_from_slice(&current);
    }
    Ok(())
}

/// PNG Paeth predictor.
fn paeth(left: u8, up: u8, upper_left: u8) -> u8 {
    let left = i16::from(left);
    let up = i16::from(up);
    let upper_left = i16::from(upper_left);
    let estimate = left + up - upper_left;
    let distance_left = (estimate - left).abs();
    let distance_up = (estimate - up).abs();
    let distance_upper_left = (estimate - upper_left).abs();
    if distance_left <= distance_up && distance_left <= distance_upper_left {
        left as u8
    } else if distance_up <= distance_upper_left {
        up as u8
    } else {
        upper_left as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfxi_core::Document;

    fn fixture(name: &str) -> Document {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/realworld")
            .join(name);
        let bytes =
            std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        Document::from_bytes(bytes)
            .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()))
    }

    fn output_path(name: &str) -> std::path::PathBuf {
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/lanes/author2/t0233-out");
        std::fs::create_dir_all(&directory).expect("create output directory");
        directory.join(name)
    }

    #[test]
    fn fixture_model_has_heading_and_sentence_blocks() {
        let document = fixture("microsoft-excel-2019-sample.pdf");
        let model = text_blocks(&document, 0).expect("text model");
        assert!(!model.blocks.is_empty());
        let heading = model
            .blocks
            .iter()
            .find(|block| {
                block
                    .runs
                    .iter()
                    .any(|run| run.text.contains("PDFXI Real-World Sample"))
            })
            .expect("heading block");
        let sentence = model
            .blocks
            .iter()
            .find(|block| {
                block
                    .runs
                    .iter()
                    .any(|run| run.text.contains("orchestra rehearsed"))
            })
            .expect("sentence block");
        assert!(heading.rect.y0() > sentence.rect.y1());
        assert!(heading.rect.x0() >= 0.0);
        assert!(heading.rect.x1() <= 612.0);
        assert!(heading.rect.y1() <= 792.0);
        assert!(sentence.rect.x0() >= 0.0);
        assert!(sentence.rect.x1() <= 612.0);
        assert!(!heading.rect.intersects(&sentence.rect));
        assert_eq!(heading.runs[0].font, "F1");
        assert!((heading.runs[0].font_size - 11.04).abs() < 1e-6);
        assert!(heading.runs[0].rect.width() > 50.0);
    }

    #[test]
    fn replace_sentence_reflows_and_extracts() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let model = text_blocks(&document, 0).expect("text model");
        let sentence = model
            .blocks
            .iter()
            .find(|block| {
                block
                    .runs
                    .iter()
                    .any(|run| run.text.contains("orchestra rehearsed"))
            })
            .expect("sentence block");
        let run = sentence.runs.first().expect("sentence run");
        let new_text = "The replacement sentence was written by PDFXI and survives a full save and reopen, \
             and it is long enough to wrap at the page edge.";
        let outcome = replace_run_text(&mut document, 0, run.index, new_text).expect("replace run");
        assert_eq!(outcome.block_index, sentence.index);
        assert!(outcome.font.embedded);
        assert_eq!(outcome.font.base_font, FALLBACK_BASE_FONT);
        assert!(
            outcome.lines > 1,
            "the long replacement must exercise wrapping, got {} line(s)",
            outcome.lines
        );
        let saved = document.save().expect("full save");
        let reparse = Document::from_bytes(saved.clone()).expect("reparse");
        let text = reparse.page_text(0).expect("page text");
        assert!(text.contains(new_text), "extracted text was {text:?}");
        assert!(!text.contains("orchestra"), "old text survived: {text:?}");
        let heading = text.find("PDFXI Real-World Sample").expect("heading order");
        let replacement = text.find(new_text).expect("replacement order");
        assert!(heading < replacement, "heading must precede body");
    }

    #[test]
    fn add_text_and_png_on_page_two() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let text = add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 600.0, 420.0, 660.0),
            "Edited by PDFXI",
            14.0,
            TextAlign::Left,
        )
        .expect("add text");
        assert_eq!(text.lines, 1);
        assert!(text.font.embedded);
        let png = test_png(8, 8, [220, 40, 90]);
        let image = add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 480.0, 172.0, 560.0),
            &png,
            ImageFormat::Png,
        )
        .expect("add image");
        assert_eq!(image.pixel_width, 8);
        assert_eq!(image.pixel_height, 8);
        let saved = document.save().expect("full save");
        let reparse = Document::from_bytes(saved.clone()).expect("reparse");
        let page_text = reparse.page_text(1).expect("page text");
        assert!(page_text.contains("Edited by PDFXI"));
        let page = reparse.page(1).expect("page");
        let resources = page_resources(&reparse, &page)
            .expect("resources")
            .expect("resource object");
        let resources = resources.as_dictionary().expect("resource dictionary");
        let xobjects = resolve(&reparse, resources.get("XObject"))
            .expect("xobject")
            .expect("xobject object");
        let xobjects = xobjects.as_dictionary().expect("xobject dictionary");
        assert!(xobjects.values().any(|value| {
            value
                .as_reference()
                .and_then(|id| reparse.object(id).ok())
                .and_then(|object| {
                    object
                        .as_dictionary()
                        .and_then(|dictionary| dictionary.get("Subtype"))
                        .and_then(Object::as_name)
                        .map(|name| name == "Image")
                })
                .unwrap_or(false)
        }));
    }

    #[test]
    fn replace_heading_keeps_page_geometry() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let model = text_blocks(&document, 0).expect("text model");
        let heading = model
            .blocks
            .iter()
            .find(|block| {
                block
                    .runs
                    .iter()
                    .any(|run| run.text.contains("PDFXI Real-World Sample"))
            })
            .expect("heading block");
        let run = heading.runs.first().expect("heading run");
        let outcome =
            replace_run_text(&mut document, 0, run.index, "A New Heading").expect("replace");
        assert_eq!(outcome.lines, 1);
        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        let text = reparse.page_text(0).expect("text");
        assert!(text.contains("A New Heading"));
        assert!(text.contains("orchestra rehearsed"));
    }

    #[test]
    fn full_artifact_has_replacement_text_and_added_image() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let model = text_blocks(&document, 0).expect("text model");
        let sentence = model
            .blocks
            .iter()
            .find(|block| {
                block
                    .runs
                    .iter()
                    .any(|run| run.text.contains("orchestra rehearsed"))
            })
            .expect("sentence block");
        let run = sentence.runs.first().expect("sentence run");
        replace_run_text(
            &mut document,
            0,
            run.index,
            "PDFXI replaced this sentence and reflowed it on the first page.",
        )
        .expect("replace sentence");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 600.0, 420.0, 660.0),
            "Edited by PDFXI",
            14.0,
            TextAlign::Left,
        )
        .expect("add text");
        let png = test_png(8, 8, [20, 120, 220]);
        add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 480.0, 172.0, 560.0),
            &png,
            ImageFormat::Png,
        )
        .expect("add image");
        let saved = document.save().expect("full save");
        let reparse = Document::from_bytes(saved.clone()).expect("reparse");
        let first = reparse.page_text(0).expect("page one text");
        assert!(first.contains("PDFXI replaced this sentence and reflowed it on the first page."));
        assert!(!first.contains("orchestra"));
        let second = reparse.page_text(1).expect("page two text");
        assert!(second.contains("Edited by PDFXI"));
        std::fs::write(output_path("edited.pdf"), saved).expect("write artifact");
    }

    #[test]
    fn cid_assignment_and_width_array_use_spec_forms() {
        let ttf = TrueTypeFont::parse(FALLBACK_FONT).expect("bundled font must parse");
        let characters = BTreeSet::from(['a', 'b', ' ']);
        let fallback = FallbackFont::new(ttf, &characters).expect("CID assignment");
        assert_eq!(fallback.cid_of.get(&' '), Some(&1));
        assert_eq!(fallback.cid_of.get(&'a'), Some(&2));
        assert_eq!(fallback.cid_of.get(&'b'), Some(&3));
        assert_eq!(
            fallback.encode(" ab").expect("encode"),
            vec![0, 1, 0, 2, 0, 3]
        );

        let widths = [
            GlyphWidth { cid: 1, width: 600 },
            GlyphWidth { cid: 2, width: 600 },
            GlyphWidth { cid: 4, width: 500 },
        ];
        assert_eq!(
            build_width_array(&widths),
            vec![
                Object::Integer(1),
                Object::Integer(2),
                Object::Integer(600),
                Object::Integer(4),
                Object::Array(vec![Object::Integer(500)]),
            ]
        );
        assert_eq!(scale_to_1000(1228, 2048), 600);
    }

    #[test]
    fn png_decoding_rejects_bad_input() {
        assert!(matches!(
            ImageData::from_png(b"not png"),
            Err(TextEditError::Png(_))
        ));
        assert!(matches!(
            ImageData::from_jpeg(b"not jpeg"),
            Err(TextEditError::Jpeg(_))
        ));
    }

    /// BUG-058: the size used to fit a signature is the file's own pixel size.
    #[test]
    fn image_dimensions_reports_pixels_and_rejects_bad_files() {
        let png = test_png(7, 3, [10, 20, 30]);
        assert!(matches!(
            image_dimensions(&png, ImageFormat::Png),
            Ok((7, 3))
        ));
        assert!(image_dimensions(&png[..20], ImageFormat::Png).is_err());
        assert!(image_dimensions(&png, ImageFormat::Jpeg).is_err());
    }

    /// Add a PNG on page 1 so the written image dictionary can be inspected.
    fn place_test_png(png: &[u8]) -> (Document, ImagePlacement) {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let placement = add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 300.0, 172.0, 400.0),
            png,
            ImageFormat::Png,
        )
        .expect("the PNG decodes and places");
        (document, placement)
    }

    fn stream_parts(object: Object) -> (Dictionary, Vec<u8>) {
        match object {
            Object::Stream { dictionary, data } => (dictionary, data),
            other => panic!("expected an image stream, got {other:?}"),
        }
    }

    type ImageAndSmask = (Dictionary, Vec<u8>, Option<(Dictionary, Vec<u8>)>);

    /// Pull the image and its optional soft mask out of a document.
    fn image_and_smask(document: &Document, page: usize, resource: &str) -> ImageAndSmask {
        // The staged objects live in the appended revision, so read through the
        // effective view the same way the edit API does.
        let effective = effective_document(document).expect("effective document");
        let id = image_object_id_for(&effective, page, resource).expect("image object reference");
        let (dictionary, data) = stream_parts(effective.object(id).expect("image object"));
        let smask = dictionary
            .get("SMask")
            .and_then(Object::as_reference)
            .map(|smask| stream_parts(effective.object(smask).expect("smask object")));
        (dictionary, data, smask)
    }

    fn rgba_rows() -> Vec<Vec<u8>> {
        vec![
            vec![10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 0],
            vec![11, 21, 31, 250, 41, 51, 61, 100, 71, 81, 91, 10],
            vec![12, 22, 32, 200, 42, 52, 62, 50, 72, 82, 92, 255],
        ]
    }

    fn rgba_expected(rows: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
        let rgb = rows
            .iter()
            .flat_map(|row| {
                row.as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|pixel| pixel[..3].to_vec())
            })
            .collect();
        let alpha = rows
            .iter()
            .flat_map(|row| row.as_chunks::<4>().0.iter().map(|pixel| pixel[3]))
            .collect();
        (rgb, alpha)
    }

    #[test]
    fn png_rgba_decodes_with_every_scanline_filter_and_writes_an_smask() {
        let rows = rgba_rows();
        let (expected_rgb, expected_alpha) = rgba_expected(&rows);
        for filter in 0u8..=4 {
            let png = encode_test_png(3, 3, 6, 4, &rows, &[filter; 3], None, None);
            let (document, placement) = place_test_png(&png);
            let (dictionary, data, smask) = image_and_smask(&document, 1, &placement.resource);
            assert_eq!(
                dictionary.get("ColorSpace").and_then(Object::as_name),
                Some("DeviceRGB")
            );
            assert_eq!(dictionary.get("Width").and_then(Object::as_i64), Some(3));
            assert_eq!(dictionary.get("Height").and_then(Object::as_i64), Some(3));
            assert_eq!(data, expected_rgb, "RGB samples after filter {filter}");
            let (smask_dictionary, alpha) =
                smask.unwrap_or_else(|| panic!("RGBA filter {filter} must write an /SMask"));
            assert_eq!(
                smask_dictionary.get("ColorSpace").and_then(Object::as_name),
                Some("DeviceGray")
            );
            assert_eq!(
                smask_dictionary
                    .get("BitsPerComponent")
                    .and_then(Object::as_i64),
                Some(8)
            );
            assert_eq!(
                smask_dictionary.get("Width").and_then(Object::as_i64),
                Some(3)
            );
            assert_eq!(alpha, expected_alpha, "alpha samples after filter {filter}");
        }
    }

    #[test]
    fn png_gray_alpha_splits_colour_and_alpha() {
        let rows = vec![
            vec![40, 255, 80, 128, 120, 0],
            vec![41, 250, 81, 100, 121, 10],
        ];
        let png = encode_test_png(3, 2, 4, 2, &rows, &[0, 0], None, None);
        let (document, placement) = place_test_png(&png);
        let (dictionary, data, smask) = image_and_smask(&document, 1, &placement.resource);
        assert_eq!(
            dictionary.get("ColorSpace").and_then(Object::as_name),
            Some("DeviceGray")
        );
        assert_eq!(data, vec![40, 80, 120, 41, 81, 121]);
        let (_, alpha) = smask.expect("gray+alpha writes an /SMask");
        assert_eq!(alpha, vec![255, 128, 0, 250, 100, 10]);
    }

    #[test]
    fn opaque_alpha_does_not_write_an_smask() {
        let rows = vec![vec![1, 2, 3, 255, 4, 5, 6, 255]];
        let png = encode_test_png(2, 1, 6, 4, &rows, &[0], None, None);
        let (document, placement) = place_test_png(&png);
        let (dictionary, data, smask) = image_and_smask(&document, 1, &placement.resource);
        assert!(
            smask.is_none(),
            "fully opaque alpha must not write an /SMask"
        );
        assert!(!dictionary.contains_key("SMask"));
        assert_eq!(data, vec![1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn png_palette_trns_becomes_an_smask() {
        let palette = [[1u8, 2, 3], [4, 5, 6], [7, 8, 9]];
        let png = encode_test_png(
            3,
            1,
            3,
            1,
            &[vec![0, 1, 2]],
            &[0],
            Some(&palette),
            Some(&[0, 128]),
        );
        let (document, placement) = place_test_png(&png);
        let (dictionary, data, smask) = image_and_smask(&document, 1, &placement.resource);
        assert_eq!(
            dictionary.get("ColorSpace").and_then(Object::as_name),
            Some("DeviceRGB")
        );
        assert_eq!(data, vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
        let (_, alpha) = smask.expect("palette tRNS writes an /SMask");
        assert_eq!(alpha, vec![0, 128, 255]);
    }

    #[test]
    fn png_gray_and_rgb_trns_become_smasks() {
        let gray = encode_test_png(3, 1, 0, 1, &[vec![5, 10, 5]], &[0], None, Some(&[0, 5]));
        let (document, placement) = place_test_png(&gray);
        let (dictionary, data, smask) = image_and_smask(&document, 1, &placement.resource);
        assert_eq!(
            dictionary.get("ColorSpace").and_then(Object::as_name),
            Some("DeviceGray")
        );
        assert_eq!(data, vec![5, 10, 5]);
        let (_, alpha) = smask.expect("gray tRNS writes an /SMask");
        assert_eq!(alpha, vec![0, 255, 0]);

        let rgb = encode_test_png(
            2,
            1,
            2,
            3,
            &[vec![1, 2, 3, 4, 5, 6]],
            &[0],
            None,
            Some(&[0, 1, 0, 2, 0, 3]),
        );
        let (document, placement) = place_test_png(&rgb);
        let (_, data, smask) = image_and_smask(&document, 1, &placement.resource);
        assert_eq!(data, vec![1, 2, 3, 4, 5, 6]);
        let (_, alpha) = smask.expect("RGB tRNS writes an /SMask");
        assert_eq!(alpha, vec![0, 255]);
    }

    #[test]
    fn saved_pdf_keeps_the_alpha_soft_mask() {
        let rows = rgba_rows();
        let (expected_rgb, expected_alpha) = rgba_expected(&rows);
        let png = encode_test_png(3, 3, 6, 4, &rows, &[4; 3], None, None);
        let (document, placement) = place_test_png(&png);
        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        let (_, data, smask) = image_and_smask(&reparse, 1, &placement.resource);
        assert_eq!(data, expected_rgb);
        let (dictionary, alpha) = smask.expect("the reopened image keeps its /SMask");
        assert_eq!(alpha, expected_alpha);
        assert_eq!(
            dictionary.get("Width").and_then(Object::as_i64),
            Some(3),
            "the /SMask is the same pixel size"
        );
        assert_eq!(dictionary.get("Height").and_then(Object::as_i64), Some(3));
    }

    #[test]
    fn truncated_png_is_an_error_not_a_panic() {
        let png = test_png(8, 8, [10, 20, 30]);
        let cut = &png[..png.len().min(40)];
        assert!(
            ImageData::from_png(cut).is_err(),
            "a truncated PNG must return an error, never panic"
        );
    }

    #[test]
    fn unsupported_png_formats_report_a_plain_place_message() {
        const PLAIN: &str = "This PNG uses a format PDFXI cannot place. Save it as a normal 8-bit PNG and try again.";
        let mut deep = test_png(1, 1, [1, 2, 3]);
        deep[24] = 16;
        match ImageData::from_png(&deep) {
            Err(TextEditError::Png(message)) => assert_eq!(message, PLAIN),
            Err(other) => panic!("16-bit PNG must report the plain format message, got {other:?}"),
            Ok(_) => panic!("16-bit PNG must be rejected"),
        }
        let mut interlaced = test_png(1, 1, [1, 2, 3]);
        interlaced[28] = 1;
        match ImageData::from_png(&interlaced) {
            Err(TextEditError::Png(message)) => assert_eq!(message, PLAIN),
            Err(other) => {
                panic!("interlaced PNG must report the plain format message, got {other:?}")
            }
            Ok(_) => panic!("interlaced PNG must be rejected"),
        }
    }

    /// A transparent corner must show the page raster behind the placed image.
    #[test]
    fn a_transparent_png_corner_shows_the_page_behind() {
        use pdfxi_render::pdfium_backend::PdfiumRenderer;
        use pdfxi_render::{CancellationToken, PageIndex, Renderer};

        let rows = vec![
            vec![0, 0, 0, 0, 220, 40, 90, 255],
            vec![0, 0, 0, 0, 220, 40, 90, 255],
        ];
        let png = encode_test_png(2, 2, 6, 4, &rows, &[0, 0], None, None);
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let original = document.save().expect("save the fixture");
        add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 500.0, 172.0, 600.0),
            &png,
            ImageFormat::Png,
        )
        .expect("place the transparent PNG");
        let edited = document.save().expect("save the edited fixture");

        let render = |bytes: &[u8]| {
            let renderer =
                PdfiumRenderer::from_bytes(bytes.to_vec()).expect("PDFium must open the document");
            renderer
                .render_page(
                    PageIndex::new(1),
                    1.0,
                    &CancellationToken::new(),
                    &mut |_| {},
                )
                .expect("PDFium must rasterize the page")
        };
        let before = render(&original);
        let after = render(&edited);
        let width = after.width() as usize;
        let sample = |page: &pdfxi_render::RenderedPage, x: usize, y: usize| -> [u8; 4] {
            let index = (y * width + x) * 4;
            page.pixels()[index..index + 4]
                .try_into()
                .expect("four channels per pixel")
        };
        // The image top-left corner is transparent; the top-right is opaque red.
        assert_eq!(
            sample(&before, 76, 196),
            sample(&after, 76, 196),
            "a transparent corner must leave the page untouched"
        );
        assert_ne!(
            sample(&before, 168, 196),
            sample(&after, 168, 196),
            "the opaque half must paint"
        );
    }

    #[test]
    fn list_objects_reports_added_text_and_image() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 600.0, 420.0, 660.0),
            "Edited by PDFXI",
            14.0,
            TextAlign::Left,
        )
        .expect("add text");
        let png = test_png(8, 8, [220, 40, 90]);
        add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 480.0, 172.0, 560.0),
            &png,
            ImageFormat::Png,
        )
        .expect("add image");

        let objects = list_objects(&document, 1).expect("list objects");
        let text = objects
            .iter()
            .find(|object| object.text_preview.contains("Edited by PDFXI"))
            .expect("text block is listed");
        assert_eq!(text.kind, ObjectKind::TextBlock);
        assert_eq!(text.page, 1);
        assert!((text.rect.x0() - 72.0).abs() < 2.0);
        assert!(text.rect.y1() > 640.0 && text.rect.y1() <= 660.0);
        assert!(text.rect.width() > 50.0);

        let image = objects
            .iter()
            .find(|object| object.kind == ObjectKind::Image)
            .expect("image is listed");
        assert!(image.id.starts_with("image:"));
        assert!(image.text_preview.is_empty());
        assert!((image.rect.x0() - 72.0).abs() < 1e-3);
        assert!((image.rect.y0() - 480.0).abs() < 1e-3);
        assert!((image.rect.x1() - 172.0).abs() < 1e-3);
        assert!((image.rect.y1() - 560.0).abs() < 1e-3);
    }

    #[test]
    fn move_text_block_updates_geometry_and_extraction() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 600.0, 300.0, 640.0),
            "Move me",
            14.0,
            TextAlign::Left,
        )
        .expect("add text");
        let before = list_objects(&document, 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Move me"))
            .expect("text block");
        move_object(&mut document, 1, &before.id, 30.0, -40.0).expect("move text");
        let after = list_objects(&document, 1)
            .expect("list after move")
            .into_iter()
            .find(|object| object.text_preview.contains("Move me"))
            .expect("moved text block");
        assert!((after.rect.x0() - (before.rect.x0() + 30.0)).abs() < 0.5);
        assert!((after.rect.y0() - (before.rect.y0() - 40.0)).abs() < 0.5);

        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        let text = reparse.page_text(1).expect("text");
        assert!(text.contains("Move me"), "extracted text was {text:?}");
        let block = text_blocks(&reparse, 1)
            .expect("model")
            .blocks
            .into_iter()
            .find(|block| block.runs.iter().any(|run| run.text.contains("Move me")))
            .expect("moved block");
        assert!((block.rect.x0() - (before.rect.x0() + 30.0)).abs() < 0.5);
        assert!((block.rect.y0() - (before.rect.y0() - 40.0)).abs() < 0.5);
    }

    #[test]
    fn move_existing_fixture_heading_keeps_other_text() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let heading = list_objects(&document, 0)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("PDFXI Real-World Sample"))
            .expect("heading");
        let sentence = list_objects(&document, 0)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("orchestra rehearsed"))
            .expect("sentence");
        move_object(&mut document, 0, &heading.id, 30.0, -40.0).expect("move heading");
        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        let model = text_blocks(&reparse, 0).expect("model");
        let moved = model
            .blocks
            .iter()
            .find(|block| {
                block
                    .runs
                    .iter()
                    .any(|run| run.text.contains("PDFXI Real-World Sample"))
            })
            .expect("moved heading");
        assert!((moved.rect.x0() - (heading.rect.x0() + 30.0)).abs() < 0.75);
        assert!((moved.rect.y0() - (heading.rect.y0() - 40.0)).abs() < 0.75);
        let unchanged = model
            .blocks
            .iter()
            .find(|block| {
                block
                    .runs
                    .iter()
                    .any(|run| run.text.contains("orchestra rehearsed"))
            })
            .expect("sentence");
        assert!((unchanged.rect.x0() - sentence.rect.x0()).abs() < 0.01);
        assert!((unchanged.rect.y0() - sentence.rect.y0()).abs() < 0.01);
        let text = reparse.page_text(0).expect("text");
        assert!(text.contains("PDFXI Real-World Sample"));
        assert!(text.contains("orchestra rehearsed"));
    }

    #[test]
    fn move_image_changes_only_the_selected_usage() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let first = add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 400.0, 172.0, 500.0),
            &test_png(8, 8, [220, 40, 90]),
            ImageFormat::Png,
        )
        .expect("first image");
        let second = add_image(
            &mut document,
            1,
            Rect::saturating(300.0, 400.0, 400.0, 500.0),
            &test_png(8, 8, [20, 120, 220]),
            ImageFormat::Png,
        )
        .expect("second image");
        let objects = list_objects(&document, 1).expect("list");
        let first_object = objects
            .iter()
            .find(|object| object.id == image_object_id(&first.resource, 0))
            .expect("first image object");
        let second_object = objects
            .iter()
            .find(|object| object.id == image_object_id(&second.resource, 0))
            .expect("second image object");

        move_object(&mut document, 1, &first_object.id, 40.0, -30.0).expect("move image");
        let moved = list_objects(&document, 1).expect("list after move");
        let moved_first = moved
            .iter()
            .find(|object| object.id == first_object.id)
            .expect("moved first image");
        let unmoved_second = moved
            .iter()
            .find(|object| object.id == second_object.id)
            .expect("second image");
        assert!((moved_first.rect.x0() - (first_object.rect.x0() + 40.0)).abs() < 0.01);
        assert!((moved_first.rect.y0() - (first_object.rect.y0() - 30.0)).abs() < 0.01);
        assert!((unmoved_second.rect.x0() - second_object.rect.x0()).abs() < 0.01);
        assert!((unmoved_second.rect.y0() - second_object.rect.y0()).abs() < 0.01);
    }

    #[test]
    fn delete_text_block_keeps_the_rest_of_the_page() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 600.0, 300.0, 640.0),
            "Keep me",
            14.0,
            TextAlign::Left,
        )
        .expect("keep text");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 540.0, 300.0, 580.0),
            "Delete me",
            14.0,
            TextAlign::Left,
        )
        .expect("delete text");
        let target = list_objects(&document, 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Delete me"))
            .expect("target block");
        let keep = list_objects(&document, 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Keep me"))
            .expect("keep block");
        delete_object(&mut document, 1, &target.id).expect("delete block");
        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        let text = reparse.page_text(1).expect("text");
        assert!(text.contains("Keep me"), "extracted text was {text:?}");
        assert!(
            !text.contains("Delete me"),
            "deleted text survived: {text:?}"
        );
        let model = text_blocks(&reparse, 1).expect("model");
        assert!(
            !model
                .blocks
                .iter()
                .any(|block| block.runs.iter().any(|run| run.text.contains("Delete me")))
        );
        let kept = model
            .blocks
            .iter()
            .find(|block| block.runs.iter().any(|run| run.text.contains("Keep me")))
            .expect("kept block");
        assert!((kept.rect.x0() - keep.rect.x0()).abs() < 0.01);
        assert!((kept.rect.y0() - keep.rect.y0()).abs() < 0.01);
    }

    #[test]
    fn delete_unshared_image_removes_resource_and_object() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let placement = add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 480.0, 172.0, 560.0),
            &test_png(8, 8, [220, 40, 90]),
            ImageFormat::Png,
        )
        .expect("add image");
        let image_id = image_object_id(&placement.resource, 0);
        let image_object =
            image_object_id_for(&document, 1, &placement.resource).expect("image object reference");
        delete_object(&mut document, 1, &image_id).expect("delete image");
        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        assert!(matches!(reparse.object(image_object), Ok(Object::Null)));
        let page = reparse.page(1).expect("page");
        let resources = page_resources(&reparse, &page)
            .expect("resources")
            .expect("resource dictionary");
        let resources = resources.as_dictionary().expect("resources dictionary");
        let xobjects = match resolve(&reparse, resources.get("XObject")) {
            Ok(Some(value)) => value.as_dictionary().cloned().unwrap_or_default(),
            _ => Dictionary::new(),
        };
        let image_count = xobjects
            .values()
            .filter(|value| {
                resolve(&reparse, Some(value))
                    .ok()
                    .flatten()
                    .and_then(|object| {
                        object
                            .as_dictionary()
                            .and_then(|dictionary| dictionary.get("Subtype"))
                            .and_then(Object::as_name)
                            .map(|name| name == "Image")
                    })
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(image_count, 0, "unshared image resource survived");
        assert!(
            xobjects.keys().all(|name| name != &placement.resource),
            "resource entry {0} survived",
            placement.resource
        );
    }

    #[test]
    fn delete_shared_image_keeps_object_and_other_usage() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let placement = add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 480.0, 172.0, 560.0),
            &test_png(8, 8, [220, 40, 90]),
            ImageFormat::Png,
        )
        .expect("add image");
        let image_object =
            image_object_id_for(&document, 1, &placement.resource).expect("image object reference");
        append_page_content(
            &mut document,
            1,
            format!("q\n20 0 0 20 300 300 cm\n/{} Do\nQ\n", placement.resource).as_bytes(),
        )
        .expect("append second usage");
        let objects = list_objects(&document, 1).expect("list");
        let usages: Vec<&PageObject> = objects
            .iter()
            .filter(|object| object.kind == ObjectKind::Image)
            .collect();
        assert_eq!(usages.len(), 2);
        assert_eq!(usages[0].id, image_object_id(&placement.resource, 0));
        assert_eq!(usages[1].id, image_object_id(&placement.resource, 1));
        delete_object(&mut document, 1, &usages[0].id).expect("delete first usage");
        assert!(
            !matches!(document.object(image_object), Ok(Object::Null)),
            "shared image object must not be nulled"
        );
        let remaining = list_objects(&document, 1).expect("list after delete");
        assert_eq!(
            remaining
                .iter()
                .filter(|object| object.kind == ObjectKind::Image)
                .count(),
            1
        );
    }

    #[test]
    fn object_identifiers_are_validated() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        assert!(matches!(
            move_object(&mut document, 0, "paragraph:1", 1.0, 1.0),
            Err(ObjectEditError::InvalidObjectId { .. })
        ));
        assert!(matches!(
            move_object(&mut document, 0, "text:9999", 1.0, 1.0),
            Err(ObjectEditError::ObjectNotFound { .. })
        ));
        assert!(matches!(
            move_object(&mut document, 0, "text:0", f64::NAN, 1.0),
            Err(ObjectEditError::NonFiniteDelta)
        ));
        assert!(matches!(
            move_object(&mut document, 0, "text:0", 2_000_000.0, 0.0),
            Err(ObjectEditError::DeltaOutOfRange { .. })
        ));
        let heading = list_objects(&document, 0)
            .expect("list")
            .into_iter()
            .find(|object| object.kind == ObjectKind::TextBlock)
            .expect("first text block");
        assert!(matches!(
            move_object(&mut document, 0, &heading.id, 10_000.0, 0.0),
            Err(ObjectEditError::MoveOutOfBounds { .. })
        ));
    }

    #[test]
    fn session_undo_restores_text_object_geometry() {
        use pdfxi_document::{DocumentSession, SessionError};

        let bytes = std::fs::read(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf"),
        )
        .expect("read fixture");
        let mut session = DocumentSession::open_bytes(&bytes).expect("open session");
        session
            .edit(|document| {
                add_text_box(
                    document,
                    1,
                    Rect::saturating(72.0, 600.0, 300.0, 640.0),
                    "Undo me",
                    14.0,
                    TextAlign::Left,
                )
                .map(|_| ())
                .map_err(session_error)
            })
            .expect("add text through session");
        let added = session.bytes().to_vec();
        let before = list_objects(session.document(), 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Undo me"))
            .expect("text block");
        session
            .edit(|document| {
                move_object(document, 1, &before.id, 30.0, -40.0).map_err(session_error)
            })
            .expect("move through session");
        let moved = list_objects(session.document(), 1)
            .expect("list after move")
            .into_iter()
            .find(|object| object.text_preview.contains("Undo me"))
            .expect("moved block");
        assert!((moved.rect.x0() - (before.rect.x0() + 30.0)).abs() < 0.5);
        assert!(session.bytes().len() > added.len());

        session.undo().expect("undo move");
        assert_eq!(session.bytes(), added.as_slice());
        let restored = list_objects(session.document(), 1)
            .expect("list after undo")
            .into_iter()
            .find(|object| object.text_preview.contains("Undo me"))
            .expect("restored block");
        assert!((restored.rect.x0() - before.rect.x0()).abs() < 0.01);
        assert!((restored.rect.y0() - before.rect.y0()).abs() < 0.01);

        session.redo().expect("redo move");
        let redone = list_objects(session.document(), 1)
            .expect("list after redo")
            .into_iter()
            .find(|object| object.text_preview.contains("Undo me"))
            .expect("redone block");
        assert!((redone.rect.x0() - (before.rect.x0() + 30.0)).abs() < 0.5);

        fn session_error(error: impl std::fmt::Display) -> SessionError {
            SessionError::Io(std::io::Error::other(error.to_string()))
        }
    }

    #[test]
    fn resize_text_block_reflows_at_the_new_width() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 540.0, 272.0, 584.0),
            "Resize this paragraph and keep every word extractable",
            12.0,
            TextAlign::Left,
        )
        .expect("add text to resize");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 420.0, 300.0, 460.0),
            "Keep me untouched",
            10.0,
            TextAlign::Left,
        )
        .expect("add kept text");
        let before_object = list_objects(&document, 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Resize this paragraph"))
            .expect("text block to resize");
        let before_index = before_object
            .id
            .strip_prefix("text:")
            .expect("text id")
            .parse::<usize>()
            .expect("block index");
        let before_model =
            text_blocks(&effective_document(&document).expect("effective"), 1).expect("model");
        let before_block = before_model
            .blocks
            .iter()
            .find(|block| block.index == before_index)
            .expect("text block to resize");
        let before_width = before_block.width;
        let before_lines = before_block.lines.len();
        let before_font = before_block.runs[0].font_size;
        let before_id = text_object_id(before_block.index);
        let kept_before = list_objects(&document, 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Keep me untouched"))
            .expect("kept block");

        resize_object(&mut document, 1, &before_id, 1.5, 2.0).expect("resize text");

        let after_object = list_objects(&document, 1)
            .expect("list after resize")
            .into_iter()
            .find(|object| object.text_preview.contains("Resize this paragraph"))
            .expect("resized block");
        let after_index = after_object
            .id
            .strip_prefix("text:")
            .expect("text id")
            .parse::<usize>()
            .expect("block index");
        let after_model = text_blocks(&effective_document(&document).expect("effective"), 1)
            .expect("model after resize");
        let after_block = after_model
            .blocks
            .iter()
            .find(|block| block.index == after_index)
            .expect("resized block");
        assert!(
            (after_block.runs[0].font_size - before_font).abs() < 0.01,
            "font size changed from {before_font} to {}",
            after_block.runs[0].font_size
        );
        assert!(
            after_block.width >= before_width - 0.5,
            "width shrank from {before_width} to {}",
            after_block.width
        );
        assert!(
            after_block.lines.len() <= before_lines,
            "wider should not add lines: {} -> {}",
            before_lines,
            after_block.lines.len()
        );
        let kept_after = list_objects(&document, 1)
            .expect("list after resize")
            .into_iter()
            .find(|object| object.text_preview.contains("Keep me untouched"))
            .expect("kept block");
        assert!((kept_after.rect.x0() - kept_before.rect.x0()).abs() < 0.01);
        assert!((kept_after.rect.y0() - kept_before.rect.y0()).abs() < 0.01);

        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        let text = reparse.page_text(1).expect("text");
        assert!(text.contains("Resize this paragraph"), "text was {text:?}");
        assert!(text.contains("extractable"), "text was {text:?}");
        assert!(text.contains("Keep me untouched"), "text was {text:?}");
    }

    #[test]
    fn resize_image_scales_placement_only() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let first = add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 300.0, 172.0, 400.0),
            &test_png(8, 8, [220, 40, 90]),
            ImageFormat::Png,
        )
        .expect("first image");
        let second = add_image(
            &mut document,
            1,
            Rect::saturating(300.0, 300.0, 400.0, 400.0),
            &test_png(8, 8, [20, 120, 220]),
            ImageFormat::Png,
        )
        .expect("second image");
        let objects = list_objects(&document, 1).expect("list");
        let first_id = image_object_id(&first.resource, 0);
        let second_id = image_object_id(&second.resource, 0);
        let first_before = objects
            .iter()
            .find(|object| object.id == first_id)
            .expect("first image object")
            .clone();
        let second_before = objects
            .iter()
            .find(|object| object.id == second_id)
            .expect("second image object")
            .clone();

        resize_object(&mut document, 1, &first_id, 1.5, 0.5).expect("resize image");

        let after = list_objects(&document, 1).expect("list after resize");
        let first_after = after
            .iter()
            .find(|object| object.id == first_id)
            .expect("resized image");
        let second_after = after
            .iter()
            .find(|object| object.id == second_id)
            .expect("untouched image");
        assert!((first_after.rect.width() - first_before.rect.width() * 1.5).abs() < 0.01);
        assert!((first_after.rect.height() - first_before.rect.height() * 0.5).abs() < 0.01);
        assert!((first_after.rect.x0() - first_before.rect.x0()).abs() < 0.01);
        assert!((first_after.rect.y0() - first_before.rect.y0()).abs() < 0.01);
        assert!((second_after.rect.x0() - second_before.rect.x0()).abs() < 0.01);
        assert!((second_after.rect.y0() - second_before.rect.y0()).abs() < 0.01);
    }

    #[test]
    fn resize_rejects_invalid_scales_and_shared_placement() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 540.0, 272.0, 584.0),
            "Scale guard",
            12.0,
            TextAlign::Left,
        )
        .expect("add text");
        let text = list_objects(&document, 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Scale guard"))
            .expect("text block");
        for (sx, sy) in [(0.0, 1.0), (-1.0, 1.0), (f64::NAN, 1.0), (1.0, 1001.0)] {
            assert!(
                matches!(
                    resize_object(&mut document, 1, &text.id, sx, sy),
                    Err(ObjectEditError::InvalidScale { .. })
                ),
                "scale ({sx}, {sy}) must be rejected"
            );
        }

        let first = add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 300.0, 172.0, 400.0),
            &test_png(8, 8, [220, 40, 90]),
            ImageFormat::Png,
        )
        .expect("first image");
        let second = add_image(
            &mut document,
            1,
            Rect::saturating(300.0, 300.0, 400.0, 400.0),
            &test_png(8, 8, [20, 120, 220]),
            ImageFormat::Png,
        )
        .expect("second image");
        append_page_content(
            &mut document,
            1,
            format!(
                "q\n10 0 0 10 100 100 cm\n/{} Do\n/{} Do\nQ\n",
                first.resource, second.resource
            )
            .as_bytes(),
        )
        .expect("append shared placement");
        let shared_first = image_object_id(&first.resource, 1);
        assert!(matches!(
            resize_object(&mut document, 1, &shared_first, 2.0, 2.0),
            Err(ObjectEditError::UnsupportedContent(_))
        ));
    }

    #[test]
    fn replace_text_block_rewrites_content_and_extracts() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 540.0, 300.0, 584.0),
            "Old words here",
            12.0,
            TextAlign::Left,
        )
        .expect("add old text");
        add_text_box(
            &mut document,
            1,
            Rect::saturating(72.0, 420.0, 300.0, 460.0),
            "Keep this block",
            10.0,
            TextAlign::Left,
        )
        .expect("add kept text");
        let target = list_objects(&document, 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Old words here"))
            .expect("target block");
        let kept_before = list_objects(&document, 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Keep this block"))
            .expect("kept block");

        let outcome = replace_object(
            &mut document,
            1,
            &target.id,
            ObjectReplacement::Text(
                "Replacement text with several words that must reflow inside the same block",
            ),
        )
        .expect("replace text");
        assert_eq!(outcome.kind, ObjectKind::TextBlock);
        assert!(outcome.text_lines.is_some_and(|lines| lines >= 1));
        assert!(outcome.pixel_width.is_none());

        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        let text = reparse.page_text(1).expect("text");
        assert!(text.contains("Replacement text"), "text was {text:?}");
        assert!(text.contains("reflow"), "text was {text:?}");
        assert!(text.contains("Keep this block"), "text was {text:?}");
        assert!(
            !text.contains("Old words here"),
            "old text survived: {text:?}"
        );
        let kept_after = list_objects(&reparse, 1)
            .expect("list after replace")
            .into_iter()
            .find(|object| object.text_preview.contains("Keep this block"))
            .expect("kept block");
        assert!((kept_after.rect.x0() - kept_before.rect.x0()).abs() < 0.01);
        assert!((kept_after.rect.y0() - kept_before.rect.y0()).abs() < 0.01);
    }

    #[test]
    fn replace_image_swaps_stream_and_keeps_placement() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let placement = add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 300.0, 172.0, 400.0),
            &test_png(8, 8, [220, 40, 90]),
            ImageFormat::Png,
        )
        .expect("add image");
        let image_id = image_object_id(&placement.resource, 0);
        let object_id =
            image_object_id_for(&document, 1, &placement.resource).expect("image object reference");
        let before = list_objects(&document, 1)
            .expect("list")
            .into_iter()
            .find(|object| object.id == image_id)
            .expect("image object");

        let outcome = replace_object(
            &mut document,
            1,
            &image_id,
            ObjectReplacement::Image {
                bytes: &test_png(4, 4, [20, 120, 220]),
                format: ImageFormat::Png,
            },
        )
        .expect("replace image");
        assert_eq!(outcome.kind, ObjectKind::Image);
        assert_eq!(outcome.pixel_width, Some(4));
        assert_eq!(outcome.pixel_height, Some(4));
        assert!(outcome.text_lines.is_none());

        let after = list_objects(&document, 1)
            .expect("list after replace")
            .into_iter()
            .find(|object| object.id == image_id)
            .expect("replaced image");
        assert!((after.rect.x0() - before.rect.x0()).abs() < 0.01);
        assert!((after.rect.y0() - before.rect.y0()).abs() < 0.01);
        assert!((after.rect.width() - before.rect.width()).abs() < 0.01);
        assert!((after.rect.height() - before.rect.height()).abs() < 0.01);

        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        match reparse.object(object_id).expect("image object") {
            Object::Stream { dictionary, data } => {
                assert_eq!(dictionary.get("Width").and_then(Object::as_i64), Some(4));
                assert_eq!(dictionary.get("Height").and_then(Object::as_i64), Some(4));
                assert_eq!(
                    dictionary.get("ColorSpace").and_then(Object::as_name),
                    Some("DeviceRGB")
                );
                assert_eq!(data.len(), 4 * 4 * 3);
                assert_eq!(&data[..3], &[20, 120, 220]);
            }
            other => panic!("expected an image stream, got {other:?}"),
        }
    }

    #[test]
    fn replace_image_rejects_shared_resource() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let placement = add_image(
            &mut document,
            1,
            Rect::saturating(72.0, 300.0, 172.0, 400.0),
            &test_png(8, 8, [220, 40, 90]),
            ImageFormat::Png,
        )
        .expect("add image");
        append_page_content(
            &mut document,
            1,
            format!("q\n20 0 0 20 300 300 cm\n/{} Do\nQ\n", placement.resource).as_bytes(),
        )
        .expect("append second usage");
        assert!(matches!(
            replace_object(
                &mut document,
                1,
                &image_object_id(&placement.resource, 0),
                ObjectReplacement::Image {
                    bytes: &test_png(4, 4, [20, 120, 220]),
                    format: ImageFormat::Png,
                },
            ),
            Err(ObjectEditError::SharedImageResource { .. })
        ));
    }

    #[test]
    fn session_undo_restores_resized_and_replaced_objects() {
        use pdfxi_document::{DocumentSession, SessionError};

        let bytes = std::fs::read(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf"),
        )
        .expect("read fixture");
        let mut session = DocumentSession::open_bytes(&bytes).expect("open session");
        session
            .edit(|document| {
                add_text_box(
                    document,
                    1,
                    Rect::saturating(72.0, 540.0, 272.0, 584.0),
                    "Round B undo",
                    12.0,
                    TextAlign::Left,
                )
                .map(|_| ())
                .map_err(session_error)
            })
            .expect("add text through session");
        let added = session.bytes().to_vec();
        let target = list_objects(session.document(), 1)
            .expect("list")
            .into_iter()
            .find(|object| object.text_preview.contains("Round B undo"))
            .expect("text block");
        let before = target.rect;

        session
            .edit(|document| {
                resize_object(document, 1, &target.id, 1.5, 1.5).map_err(session_error)
            })
            .expect("resize through session");
        let resized = list_objects(session.document(), 1)
            .expect("list after resize")
            .into_iter()
            .find(|object| object.text_preview.contains("Round B undo"))
            .expect("resized block")
            .rect;
        assert!(
            resized.width() >= before.width() - 0.5,
            "resized width {} is narrower than {}",
            resized.width(),
            before.width()
        );

        session.undo().expect("undo resize");
        assert_eq!(session.bytes(), added.as_slice());
        let restored = list_objects(session.document(), 1)
            .expect("list after undo")
            .into_iter()
            .find(|object| object.text_preview.contains("Round B undo"))
            .expect("restored block")
            .rect;
        assert!((restored.width() - before.width()).abs() < 0.01);

        session
            .edit(|document| {
                replace_object(
                    document,
                    1,
                    &target.id,
                    ObjectReplacement::Text("Round B replaced text"),
                )
                .map(|_| ())
                .map_err(session_error)
            })
            .expect("replace through session");
        let replaced = session.document().page_text(1).expect("text");
        assert!(replaced.contains("Round B replaced text"));
        session.undo().expect("undo replace");
        assert_eq!(session.bytes(), added.as_slice());
        let restored_text = session.document().page_text(1).expect("text after undo");
        assert!(restored_text.contains("Round B undo"));

        fn session_error(error: impl std::fmt::Display) -> SessionError {
            SessionError::Io(std::io::Error::other(error.to_string()))
        }
    }

    /// Find the object reference behind a page image resource name.
    fn image_object_id_for(
        document: &Document,
        page_index: usize,
        resource: &str,
    ) -> Option<ObjectId> {
        let effective = effective_document(document).ok()?;
        let page = effective.page(page_index).ok()?;
        let resources = page_resources(&effective, &page).ok()??;
        let resources = resources.as_dictionary()?;
        let xobjects = resolve(&effective, resources.get("XObject")).ok()??;
        let xobjects = xobjects.as_dictionary()?;
        xobjects.get(resource).and_then(Object::as_reference)
    }

    /// Append one raw content stream to a page, preserving its resources.
    fn append_page_content(
        document: &mut Document,
        page_index: usize,
        content: &[u8],
    ) -> Result<(), TextEditError> {
        let effective = effective_document(document)?;
        let page = effective.page(page_index)?;
        let page_object = effective.object(page.id)?;
        let mut dictionary = page_object
            .as_dictionary()
            .cloned()
            .ok_or(TextEditError::UnsupportedPage(page_index))?;
        let stream_id = ObjectId::new(document.allocate_object_number()?, 0);
        document.set_object(
            stream_id,
            Object::Stream {
                dictionary: Dictionary::new(),
                data: content.to_vec(),
            },
        )?;
        let mut contents = page.contents.clone();
        contents.push(stream_id);
        dictionary.insert(
            "Contents".to_owned(),
            Object::Array(contents.into_iter().map(Object::Reference).collect()),
        );
        document.set_object(page.id, Object::Dictionary(dictionary))?;
        Ok(())
    }

    fn test_png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
        let mut raw = Vec::new();
        for _ in 0..height {
            raw.resize(raw.len() + 1, 0);
            for _ in 0..width {
                raw.extend_from_slice(&color);
            }
        }
        let zlib = zlib_stored(&raw);

        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        push_chunk(&mut png, b"IHDR", &ihdr);
        push_chunk(&mut png, b"IDAT", &zlib);
        push_chunk(&mut png, b"IEND", &[]);
        png
    }

    /// Encode a PNG whose scanlines use the requested PNG filters.
    ///
    /// `rows` are the unfiltered samples (palette indices for colour type 3);
    /// `filters` selects one filter per row, defaulting to 0. A `PLTE` chunk is
    /// written before `tRNS`, matching the order the decoder expects.
    #[allow(clippy::too_many_arguments)]
    fn encode_test_png(
        width: u32,
        height: u32,
        color_type: u8,
        channels: usize,
        rows: &[Vec<u8>],
        filters: &[u8],
        palette: Option<&[[u8; 3]]>,
        trns: Option<&[u8]>,
    ) -> Vec<u8> {
        assert_eq!(rows.len(), height as usize, "one row per pixel row");
        let stride = width as usize * channels;
        let mut raw = Vec::new();
        let mut previous = vec![0u8; stride];
        for (row_index, row) in rows.iter().enumerate() {
            assert_eq!(
                row.len(),
                stride,
                "row {row_index} has the declared channels"
            );
            let filter = filters.get(row_index).copied().unwrap_or(0);
            raw.push(filter);
            raw.extend(filtered_png_row(row, &previous, channels, filter));
            previous = row.clone();
        }
        let zlib = zlib_stored(&raw);

        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, color_type, 0, 0, 0]);
        push_chunk(&mut png, b"IHDR", &ihdr);
        if let Some(palette) = palette {
            let mut plte = Vec::new();
            for entry in palette {
                plte.extend_from_slice(entry);
            }
            push_chunk(&mut png, b"PLTE", &plte);
        }
        if let Some(trns) = trns {
            push_chunk(&mut png, b"tRNS", trns);
        }
        push_chunk(&mut png, b"IDAT", &zlib);
        push_chunk(&mut png, b"IEND", &[]);
        png
    }

    fn zlib_stored(raw: &[u8]) -> Vec<u8> {
        let mut zlib = vec![0x78, 0x01];
        let mut offset = 0usize;
        while offset < raw.len() {
            let length = (raw.len() - offset).min(65_535);
            let last = offset + length == raw.len();
            zlib.push(if last { 1 } else { 0 });
            zlib.extend_from_slice(&(length as u16).to_le_bytes());
            zlib.extend_from_slice(&(!(length as u16)).to_le_bytes());
            zlib.extend_from_slice(&raw[offset..offset + length]);
            offset += length;
        }
        zlib.extend_from_slice(&adler32(raw).to_be_bytes());
        zlib
    }

    fn filtered_png_row(
        row: &[u8],
        previous: &[u8],
        bytes_per_pixel: usize,
        filter: u8,
    ) -> Vec<u8> {
        row.iter()
            .enumerate()
            .map(|(index, value)| {
                let left = if index >= bytes_per_pixel {
                    row[index - bytes_per_pixel]
                } else {
                    0
                };
                let up = previous[index];
                let upper_left = if index >= bytes_per_pixel {
                    previous[index - bytes_per_pixel]
                } else {
                    0
                };
                let predictor = match filter {
                    0 => 0,
                    1 => left,
                    2 => up,
                    3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                    4 => paeth(left, up, upper_left),
                    other => panic!("unsupported test filter {other}"),
                };
                value.wrapping_sub(predictor)
            })
            .collect()
    }

    fn push_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        png.extend_from_slice(kind);
        png.extend_from_slice(data);
        png.extend_from_slice(&[0, 0, 0, 0]);
    }

    fn adler32(data: &[u8]) -> u32 {
        let mut a = 1u32;
        let mut b = 0u32;
        for byte in data {
            a = (a + u32::from(*byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        (b << 16) | a
    }

    #[test]
    fn tokenizer_keeps_inline_dictionary_and_exact_sample_span() {
        // 4 x 1 RGB samples = 12 bytes. Byte 3..7 spells a whitespace-delimited
        // `EI`, which must not be mistaken for the image terminator.
        let samples: [u8; 12] = [1, 2, 3, b' ', b'E', b'I', b' ', 7, 8, 9, 10, 11];
        let mut content = b"q 1 0 0 1 0 0 cm BI /W 4 /H 1 /BPC 8 /CS /RGB ID\n".to_vec();
        content.extend_from_slice(&samples);
        content.extend_from_slice(b"\nEI\nQ\n");

        let operators = tokenize(&content).expect("tokenize inline image");
        assert_eq!(operators.len(), 4, "operators: {operators:?}");
        let bi = &operators[2];
        let inline = bi.inline.as_ref().expect("BI carries inline image data");
        assert_eq!(bi.name, "BI");
        assert!(inline.sample_confident, "length-based span must be certain");
        assert_eq!(content[inline.sample_start..inline.sample_end], samples);
        let find = |key: &str| -> Option<&Operand> {
            inline
                .dictionary
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value)
        };
        assert_eq!(find("W").and_then(Operand::as_number), Some(4.0));
        assert_eq!(find("H").and_then(Operand::as_number), Some(1.0));
        assert_eq!(find("BPC").and_then(Operand::as_number), Some(8.0));
        assert_eq!(find("CS").and_then(Operand::as_name), Some("RGB"));
        assert_eq!(
            &content[inline.object_end..],
            b"\nQ\n",
            "object_end must be just past EI"
        );
    }

    #[test]
    fn restyle_sentence_applies_size_spacing_and_colour() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let model = text_blocks(&document, 0).expect("text model");
        let block = model
            .blocks
            .iter()
            .find(|block| {
                block
                    .runs
                    .iter()
                    .any(|run| run.text.contains("orchestra rehearsed"))
            })
            .expect("sentence block");
        let run = block.runs.first().expect("sentence run").clone();
        let style = RunStyleOverride::new()
            .with_font_size(18.0)
            .with_horizontal_scaling(90.0)
            .with_character_spacing(0.5)
            .with_word_spacing(1.0)
            .with_fill_color(1.0, 0.0, 0.0);
        let outcome = restyle_run_text(&mut document, 0, run.index, &style).expect("restyle run");
        assert_eq!(outcome.block_index, block.index);
        assert_eq!(outcome.new_text, run.text);

        let bytes = document.save().expect("save restyled document");
        let reopened = Document::from_bytes(bytes).expect("reopen restyled document");
        let content = reopened.page_content(0).expect("content stream");
        let text = String::from_utf8_lossy(&content);
        assert!(
            text.contains("0.5000 Tc 1.0000 Tw 90.0000 Tz 0 Ts 1.0000 0.0000 0.0000 rg"),
            "style prefix missing"
        );
        assert!(text.contains("18.0000 Tf"), "font size prefix missing");
        let extracted = reopened.page_text(0).expect("extract text");
        assert!(extracted.contains("orchestra rehearsed"), "{extracted}");
    }

    #[test]
    fn restyle_override_validation_is_typed() {
        let mut document = fixture("microsoft-excel-2019-sample.pdf");
        let model = text_blocks(&document, 0).expect("text model");
        let run = model.runs().next().expect("run").index;

        let bad_size = RunStyleOverride::new().with_font_size(0.0);
        assert!(matches!(
            restyle_run_text(&mut document, 0, run, &bad_size),
            Err(TextEditError::InvalidFontSize(0.0))
        ));

        let bad_scale = RunStyleOverride::new().with_horizontal_scaling(0.0);
        assert!(matches!(
            restyle_run_text(&mut document, 0, run, &bad_scale),
            Err(TextEditError::InvalidStyle(_))
        ));

        let bad_colour = RunStyleOverride::new().with_fill_color(2.0, 0.0, 0.0);
        assert!(matches!(
            restyle_run_text(&mut document, 0, run, &bad_colour),
            Err(TextEditError::InvalidStyle(_))
        ));

        let missing = RunStyleOverride::new().with_font_size(12.0);
        assert!(matches!(
            restyle_run_text(&mut document, 0, 99_999, &missing),
            Err(TextEditError::RunNotFound { .. })
        ));
    }

    #[test]
    fn ocr_editable_layer_replaces_page_text_with_words() {
        let mut document = standard_font_document();
        let words = vec![
            OcrWordPlacement {
                text: "Hello".to_owned(),
                x: 72.0,
                y: 60.0,
                width: 60.0,
                height: 20.0,
            },
            OcrWordPlacement {
                text: "OCR".to_owned(),
                x: 140.0,
                y: 60.0,
                width: 40.0,
                height: 20.0,
            },
            OcrWordPlacement {
                text: "editing".to_owned(),
                x: 190.0,
                y: 60.0,
                width: 70.0,
                height: 20.0,
            },
        ];
        let outcome = apply_ocr_text_layer(&mut document, 0, &words, OcrLayerMode::Editable)
            .expect("editable OCR layer");
        assert_eq!(outcome.words, 3);
        assert!(outcome.font.embedded);
        let saved = document.save().expect("save the OCR layer");
        let reparse = Document::from_bytes(saved).expect("reparse the OCR layer");
        let text = reparse.page_text(0).expect("page text");
        assert!(text.contains("Hello"), "text {text:?}");
        assert!(text.contains("OCR"), "text {text:?}");
        assert!(text.contains("editing"), "text {text:?}");
        assert!(
            !text.contains("Hello from PDFXI"),
            "the old page text must be replaced: {text:?}"
        );
        let model = text_blocks(&reparse, 0).expect("text model");
        let runs: usize = model.blocks.iter().map(|block| block.runs.len()).sum();
        assert_eq!(runs, 3, "one run per recognized word");
    }

    #[test]
    fn ocr_editable_layer_orders_words_geometrically() {
        let mut document = standard_font_document();
        // OCR lists the taller word first and its computed baseline is higher;
        // the layer must still emit left-to-right on the shared line.
        let words = vec![
            OcrWordPlacement {
                text: "OCR".to_owned(),
                x: 140.0,
                y: 56.0,
                width: 40.0,
                height: 24.0,
            },
            OcrWordPlacement {
                text: "Hello".to_owned(),
                x: 72.0,
                y: 60.0,
                width: 60.0,
                height: 20.0,
            },
        ];
        apply_ocr_text_layer(&mut document, 0, &words, OcrLayerMode::Editable)
            .expect("editable OCR layer");
        let saved = document.save().expect("save the OCR layer");
        let reparse = Document::from_bytes(saved).expect("reparse the OCR layer");
        let text = reparse.page_text(0).expect("page text");
        let hello = text.find("Hello").expect("Hello in text");
        let ocr = text.find("OCR").expect("OCR in text");
        assert!(hello < ocr, "reading order is wrong: {text:?}");
    }

    #[test]
    fn ocr_searchable_layer_keeps_content_and_adds_invisible_text() {
        let mut document = standard_font_document();
        let words = vec![OcrWordPlacement {
            text: "Searchable".to_owned(),
            x: 72.0,
            y: 60.0,
            width: 90.0,
            height: 20.0,
        }];
        let outcome = apply_ocr_text_layer(&mut document, 0, &words, OcrLayerMode::Searchable)
            .expect("searchable OCR layer");
        assert_eq!(outcome.mode, OcrLayerMode::Searchable);
        let saved = document.save().expect("save the OCR layer");
        let reparse = Document::from_bytes(saved).expect("reparse the OCR layer");
        let text = reparse.page_text(0).expect("page text");
        assert!(
            text.contains("Hello from PDFXI"),
            "the original content remains: {text:?}"
        );
        assert!(text.contains("Searchable"), "OCR text added: {text:?}");
        let content = reparse.page_content(0).expect("page content");
        assert!(
            String::from_utf8_lossy(&content).contains("3 Tr"),
            "the layer must be invisible"
        );
    }

    /// BUG-166: words on a turned page are written turned, and editing or
    /// resizing them keeps their place and direction.
    #[test]
    fn turned_ocr_text_keeps_its_place_and_direction_when_edited() {
        let word = |text: &str, y: f32| OcrWordPlacement {
            text: text.to_owned(),
            x: 72.0,
            y,
            width: 60.0,
            height: 20.0,
        };
        for degrees in [0_u16, 90, 180, 270] {
            let mut document = standard_font_document();
            let id = document.page(0).expect("page").id;
            let mut dictionary = document
                .object(id)
                .expect("page object")
                .as_dictionary()
                .expect("page dictionary")
                .clone();
            dictionary.insert("Rotate".to_owned(), Object::Integer(i64::from(degrees)));
            document
                .set_object(id, Object::Dictionary(dictionary))
                .expect("turn the page");
            let (width, height) = displayed_page_size(&document, 0).expect("size");
            assert_eq!(width > height, degrees % 180 == 90);
            apply_ocr_text_layer(
                &mut document,
                0,
                &[word("Beta", 85.0), word("Alpha", 60.0)],
                OcrLayerMode::Editable,
            )
            .expect("OCR layer");

            // 80 points down to the box bottom, plus the 18-point descender.
            let up = height - 80.0 + 18.0 * 0.18;
            let expected = match degrees {
                90 => (612.0 - up, 72.0),
                180 => (612.0 - 72.0, 792.0 - up),
                270 => (up, 792.0 - 72.0),
                _ => (72.0, up),
            };
            let block = |document: &Document| {
                let saved = document.save().expect("save");
                let document = Document::from_bytes(saved).expect("reparse");
                let mut model = text_blocks(&document, 0).expect("model");
                assert_eq!(model.blocks.len(), 1, "{degrees}");
                let block = model.blocks.remove(0);
                let start = block.runs[0].start;
                assert!(
                    (f64::from(start.x) - expected.0).abs() < 0.01
                        && (f64::from(start.y) - expected.1).abs() < 0.01,
                    "{degrees}: {start:?} is not {expected:?}"
                );
                let across = if degrees % 180 == 90 {
                    block.lines[0].rect.width()
                } else {
                    block.lines[0].rect.height()
                };
                assert!((across - 18.0).abs() < 0.01, "{degrees}: line height");
                (block.lines.len(), block.width)
            };
            let (lines, before) = block(&document);
            assert_eq!(lines, 2, "{degrees}");
            replace_text_block_inline(&mut document, 0, 0, "Alpha and Beta and more words")
                .expect("edit");
            let (lines, after) = block(&document);
            assert_eq!(lines, 1, "{degrees}: the line grows toward the page edge");
            assert!(after > before * 3.0, "{degrees}: {before} to {after}");
            resize_object(&mut document, 0, &text_object_id(0), 0.5, 0.5).expect("resize");
            let (lines, narrow) = block(&document);
            assert!(lines > 1 && narrow < after, "{degrees}: it wraps again");
        }
    }

    #[test]
    fn ocr_layer_rejects_bad_boxes_and_bounds() {
        let mut document = standard_font_document();
        let base = OcrWordPlacement {
            text: "x".to_owned(),
            x: 10.0,
            y: 10.0,
            width: 5.0,
            height: 5.0,
        };
        let mut bad = base.clone();
        bad.width = f32::NAN;
        assert!(matches!(
            apply_ocr_text_layer(&mut document, 0, &[bad], OcrLayerMode::Editable),
            Err(TextEditError::InvalidRect(_))
        ));
        assert!(matches!(
            apply_ocr_text_layer(&mut document, 0, &[], OcrLayerMode::Editable),
            Err(TextEditError::EmptyText)
        ));
        let long = OcrWordPlacement {
            text: "x".repeat(MAX_OCR_WORD_CHARACTERS + 1),
            ..base.clone()
        };
        assert!(matches!(
            apply_ocr_text_layer(&mut document, 0, &[long], OcrLayerMode::Editable),
            Err(TextEditError::InvalidRect(_))
        ));
        let off_page = OcrWordPlacement {
            text: "off".to_owned(),
            x: 1000.0,
            y: 1000.0,
            width: 10.0,
            height: 10.0,
        };
        assert!(matches!(
            apply_ocr_text_layer(&mut document, 0, &[off_page], OcrLayerMode::Editable),
            Err(TextEditError::EmptyText)
        ));
    }

    #[test]
    fn inline_replacement_extends_the_line_instead_of_wrapping() {
        let mut document = standard_font_document();
        let model = text_blocks(&document, 0).expect("text model");
        let block = &model.blocks[0];
        let before_width = block.width;
        let outcome = replace_text_block_inline(
            &mut document,
            0,
            block.index,
            "Hello brave from PDFXI with extra words",
        )
        .expect("inline replacement");
        assert_eq!(outcome.lines, 1, "added words should stay on one line");
        let saved = document.save().expect("save");
        let reparse = Document::from_bytes(saved).expect("reparse");
        let rebuilt = text_blocks(&reparse, 0).expect("rebuilt model");
        let block = &rebuilt.blocks[0];
        assert_eq!(block.lines.len(), 1, "one line after the edit");
        assert!(
            block.width > before_width,
            "width {} should grow past {before_width}",
            block.width
        );
        assert!(
            reparse.page_text(0).expect("text").contains("brave"),
            "replacement text is extractable"
        );
    }

    fn standard_font_document() -> Document {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/text-hello.pdf");
        let bytes = std::fs::read(&path).expect("read text-hello.pdf");
        Document::from_bytes(bytes).expect("parse text-hello.pdf")
    }

    #[test]
    fn standard_type1_font_without_widths_has_measurable_text() {
        let document = standard_font_document();
        let model = text_blocks(&document, 0).expect("text model");
        let block = model.blocks.first().expect("one text block");
        assert_eq!(
            block.runs.first().map(|run| run.text.as_str()),
            Some("Hello from PDFXI")
        );
        assert!(block.rect.width() > 100.0, "width {}", block.rect.width());
        assert!(block.runs[0].rect.width() > 100.0);
        let objects = list_objects(&document, 0).expect("list objects");
        assert_eq!(objects.len(), 1);
        assert!(objects[0].rect.width() > 100.0);
    }

    #[test]
    fn replacing_standard_type1_text_keeps_the_font_resource() {
        let mut document = standard_font_document();
        let model = text_blocks(&document, 0).expect("text model");
        let run = model.blocks[0].runs[0].index;
        let outcome = replace_run_text(&mut document, 0, run, "Hello brave from PDFXI")
            .expect("replace the text");
        assert!(!outcome.font.embedded, "the existing font should be reused");
        assert_eq!(outcome.font.resource, "F1");
        assert_eq!(outcome.font.base_font, "Helvetica");

        let saved = document.save().expect("save the replacement");
        let reparse = Document::from_bytes(saved).expect("reparse the replacement");
        let rebuilt = text_blocks(&reparse, 0).expect("rebuilt text model");
        let text = rebuilt
            .runs()
            .map(|run| run.text.as_str())
            .collect::<String>();
        assert!(text.contains("Hello brave from PDFXI"), "text {text:?}");
        assert_eq!(rebuilt.blocks[0].runs[0].font, "F1");
        assert!(
            rebuilt.blocks[0].lines.len() <= 2,
            "the replacement should reflow to at most two lines, got {}",
            rebuilt.blocks[0].lines.len()
        );
        assert!(
            rebuilt.blocks[0].rect.width() > 100.0,
            "width {}",
            rebuilt.blocks[0].rect.width()
        );
    }

    /// A one-page document with this page content and Helvetica as `/F1`.
    fn document_with_content(content: &str) -> Document {
        let mut document = standard_font_document();
        let page = document.page(0).expect("page");
        let id = page.contents[0];
        document
            .set_object(
                id,
                Object::Stream {
                    dictionary: Dictionary::new(),
                    data: content.as_bytes().to_vec(),
                },
            )
            .expect("page content");
        Document::from_bytes(document.save().expect("save")).expect("reparse")
    }

    fn reopened(document: &Document) -> Document {
        Document::from_bytes(document.save().expect("save")).expect("reparse")
    }

    /// Text, start and font size of every run.
    fn placed(document: &Document) -> Vec<(String, f32, f32, String)> {
        text_blocks(document, 0)
            .expect("model")
            .runs()
            .map(|run| {
                (
                    run.text.trim().to_owned(),
                    run.start.x,
                    run.start.y,
                    run.font.clone(),
                )
            })
            .collect()
    }

    fn assert_placed(document: &Document, expected: &[(&str, f32, f32)]) {
        let found = placed(document);
        assert_eq!(found.len(), expected.len(), "{found:?}");
        for ((text, x, y, _), (wanted, wx, wy)) in found.iter().zip(expected) {
            assert_eq!(text, wanted);
            assert!(
                (x - wx).abs() < 0.05 && (y - wy).abs() < 0.05,
                "{text}: {x} {y} is not {wx} {wy}"
            );
        }
    }

    /// BUG-230: one changed word joined every line of the block.
    #[test]
    fn editing_one_line_keeps_every_other_byte() {
        let content = "q 1 0 0 rg BT /F1 12 Tf 14 TL 2 Tw 72 700 Td (First line) Tj \
                       T* (Second line) Tj (Third line) ' 1 0.5 (Fourth line) \" \
                       0 -14 Td (Fifth line) Tj ET Q BT /F1 9 Tf 72 100 Td (Footer) Tj ET";
        let mut document = document_with_content(content);
        let model = text_blocks(&document, 0).expect("model");
        let text = model.blocks[0].text();
        assert_eq!(
            text,
            "First line\nSecond line\nThird line\nFourth line\nFifth line"
        );

        let outcome =
            replace_text_block_inline(&mut document, 0, 0, &text.replace("Third", "Changed third"))
                .expect("edit");
        assert_eq!(outcome.lines, 5);
        assert!(!outcome.font.embedded);
        let document = reopened(&document);
        let after = String::from_utf8(document.page_content(0).expect("content")).expect("text");
        let hex = hex_encode(b"Changed third line");
        assert_eq!(
            after.trim_end(),
            content.replace("(Third line) '", &format!(" T* <{hex}> Tj ")),
            "only the changed string differs"
        );
        assert_placed(
            &document,
            &[
                ("First line", 72.0, 700.0),
                ("Second line", 72.0, 686.0),
                ("Changed third line", 72.0, 672.0),
                ("Fourth line", 72.0, 658.0),
                ("Fifth line", 72.0, 644.0),
                ("Footer", 72.0, 100.0),
            ],
        );

        // The operator that also sets the spacing keeps doing so.
        let mut document = document;
        replace_text_block_inline(
            &mut document,
            0,
            0,
            &text
                .replace("Fourth", "4th")
                .replace("Third", "Changed third"),
        )
        .expect("edit");
        assert_placed(
            &reopened(&document),
            &[
                ("First line", 72.0, 700.0),
                ("Second line", 72.0, 686.0),
                ("Changed third line", 72.0, 672.0),
                ("4th line", 72.0, 658.0),
                ("Fifth line", 72.0, 644.0),
                ("Footer", 72.0, 100.0),
            ],
        );
    }

    #[test]
    fn replacing_one_run_keeps_the_other_lines() {
        let mut document = document_with_content(
            "BT /F1 12 Tf 14 TL 72 700 Td (First line) Tj T* (Second line) Tj T* (Third line) Tj ET",
        );
        let outcome = replace_run_text(&mut document, 0, 1, "Second word").expect("replace");
        assert_eq!(outcome.new_text, "Second word");
        assert_placed(
            &reopened(&document),
            &[
                ("First line", 72.0, 700.0),
                ("Second word", 72.0, 686.0),
                ("Third line", 72.0, 672.0),
            ],
        );
    }

    /// Some writers end every string with a line feed.
    #[test]
    fn white_space_at_the_ends_of_a_string_stays() {
        let content = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (First line\\n) Tj \
                       1 0 0 1 72 686 Tm ( Second line\\n) Tj 1 0 0 1 72 672 Tm (Third line\\n) Tj ET";
        let mut document = document_with_content(content);
        replace_text_block_inline(&mut document, 0, 0, "First line\nSecond word\nThird line")
            .expect("edit");
        let after = reopened(&document).page_content(0).expect("content");
        let after = String::from_utf8(after).expect("text");
        let hex = hex_encode(b" Second word\n");
        assert_eq!(
            after.split_whitespace().collect::<Vec<_>>(),
            content
                .replace("( Second line\\n)", &format!("<{hex}>"))
                .split_whitespace()
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_character_outside_the_font_changes_the_font_of_its_line_only() {
        let mut document = document_with_content(
            "BT /F1 12 Tf 14 TL 72 700 Td (First line) Tj T* (Second line) Tj T* (Third line) Tj ET",
        );
        let outcome = replace_text_block_inline(
            &mut document,
            0,
            0,
            "First line\nSecond \u{2014} line\nThird line",
        )
        .expect("edit");
        assert!(outcome.font.embedded);
        let document = reopened(&document);
        assert_placed(
            &document,
            &[
                ("First line", 72.0, 700.0),
                ("Second \u{2014} line", 72.0, 686.0),
                ("Third line", 72.0, 672.0),
            ],
        );
        let fonts: Vec<bool> = placed(&document)
            .iter()
            .map(|(.., font)| font == "F1")
            .collect();
        assert_eq!(fonts, [true, false, true]);

        let mut document = document;
        assert!(matches!(
            replace_text_block_inline(
                &mut document,
                0,
                0,
                "First line\nSecond \u{1F600} line\nThird line"
            ),
            Err(ObjectEditError::Text(
                TextEditError::UnsupportedCharacter { .. }
            ))
        ));
    }

    #[test]
    fn columns_on_one_line_stay_in_place() {
        let row = "BT /F1 12 Tf 72 700 Td (Rent) Tj 200 0 Td (900) Tj 100 0 Td (paid) Tj ET";
        let mut document = document_with_content(row);
        let model = text_blocks(&document, 0).expect("model");
        assert_eq!(model.blocks[0].text(), "Rent 900 paid");
        replace_text_block_inline(&mut document, 0, 0, "Rent 1250 paid").expect("edit");
        assert_placed(
            &reopened(&document),
            &[
                ("Rent", 72.0, 700.0),
                ("1250", 272.0, 700.0),
                ("paid", 372.0, 700.0),
            ],
        );
        // Words that would run into the next column take over the line.
        let mut document = document_with_content(row);
        replace_text_block_inline(
            &mut document,
            0,
            0,
            "Rent for the whole of the last quarter of the year 900 paid",
        )
        .expect("edit");
        assert_placed(
            &reopened(&document),
            &[(
                "Rent for the whole of the last quarter of the year 900 paid",
                72.0,
                700.0,
            )],
        );
    }

    fn content_text(document: &Document) -> String {
        let content = document.page_content(0).expect("content");
        String::from_utf8(content)
            .expect("text")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Position numbers place words and columns; they must survive an edit.
    #[test]
    fn position_numbers_around_the_changed_word_stay() {
        let line =
            "BT /F1 12 Tf 72 700 Td [(Al) 20 (pha) -300 (Be) 15 (ta) -5000 (Gam) 10 (ma)] TJ ET";
        let mut document = document_with_content(line);
        let model = text_blocks(&document, 0).expect("model");
        assert_eq!(model.blocks[0].text(), "Alpha Beta Gamma");
        let end = model.blocks[0].rect.x1();

        replace_text_block_inline(&mut document, 0, 0, "Alpha Bet Gamma").expect("edit");
        let after = reopened(&document);
        let text = content_text(&after);
        let hex = |text: &str| hex_encode(text.as_bytes());
        let start = format!(
            "[<{}> 20.0000 <{}> -300.0000 <{}> 15.0000 <{}> -5",
            hex("Al"),
            hex("pha"),
            hex("Be"),
            hex("t")
        );
        assert!(text.contains(&start), "{text}");
        assert!(
            text.contains(&format!("<{}> 10.0000 <{}>] TJ", hex("Gam"), hex("ma"))),
            "{text}"
        );
        // The next column did not move.
        let model = text_blocks(&after, 0).expect("model");
        assert!((model.blocks[0].rect.x1() - end).abs() < 0.05);
        assert_eq!(model.blocks[0].text(), "Alpha Bet Gamma");

        // Another font for one word leaves the next column alone as well.
        let mut document = document_with_content(line);
        replace_text_block_inline(&mut document, 0, 0, "Alpha \u{2014} Gamma").expect("edit");
        let after = reopened(&document);
        assert!(content_text(&after).contains(&format!("10.0000 <{}>] TJ", hex("ma"))));
        let model = text_blocks(&after, 0).expect("model");
        assert!((model.blocks[0].rect.x1() - end).abs() < 0.05);
        assert_eq!(model.blocks[0].text(), "Alpha \u{2014} Gamma");
    }

    /// Real files: changing or adding a line leaves every other line alone.
    #[test]
    fn edits_in_real_files_leave_the_other_lines_in_place() {
        let mut edits = 0;
        for name in [
            "browser-print.pdf",
            "microsoft-excel-2019-sample.pdf",
            "powerpoint-slides.pdf",
        ] {
            let source = fixture(name);
            for page in 0..source.page_count().expect("pages") {
                let model = text_blocks(&source, page).expect("model");
                for block in model.blocks.iter().take(8) {
                    let text = block.text();
                    let last = block.lines.len() - 1;
                    // Words at the end of the last line, then a line below it.
                    for (wanted, kept) in [
                        (format!("{text} x"), last),
                        (format!("{text}\nAdded"), last + 1),
                    ] {
                        let mut document = fixture(name);
                        replace_text_block_inline(&mut document, page, block.index, &wanted)
                            .expect("edit");
                        edits += 1;
                        let after = text_blocks(&reopened(&document), page).expect("model");
                        for run in block.runs.iter().filter(|run| run.line < kept) {
                            assert!(
                                after.runs().any(|new| {
                                    new.text.trim() == run.text.trim()
                                        && new.font == run.font
                                        && (new.rect.x0() - run.rect.x0()).abs() < 0.1
                                        && (new.rect.x1() - run.rect.x1()).abs() < 0.1
                                        && (new.start.y - run.start.y).abs() < 0.1
                                }),
                                "{name} page {page} block {}: {run:?} moved",
                                block.index
                            );
                        }
                    }
                }
            }
        }
        assert!(edits >= 20, "only {edits} edits");
    }

    #[test]
    fn a_line_feed_in_a_string_is_not_drawn_as_a_space_in_another_font() {
        let mut document = document_with_content(
            "BT /F1 12 Tf 14 TL 72 700 Td (First line) Tj T* (\\nSecond line\\n) Tj ET",
        );
        replace_text_block_inline(&mut document, 0, 0, "First line\nSecond \u{2014} line")
            .expect("edit");
        let text = content_text(&reopened(&document));
        assert!(text.contains("T* <0a> Tj /"), "{text}");
        assert!(text.contains("Tf <0a> Tj"), "{text}");
    }

    #[test]
    fn a_removed_column_leaves_the_others_in_place() {
        let row = "BT /F1 12 Tf 72 700 Td (Rent) Tj 200 0 Td (900) Tj 100 0 Td (paid) Tj ET";
        for (text, expected) in [
            ("Rent 900", [("Rent", 72.0, 700.0), ("900", 272.0, 700.0)]),
            ("Rent paid", [("Rent", 72.0, 700.0), ("paid", 372.0, 700.0)]),
            ("900 paid", [("900", 272.0, 700.0), ("paid", 372.0, 700.0)]),
        ] {
            let mut document = document_with_content(row);
            replace_text_block_inline(&mut document, 0, 0, text).expect("edit");
            assert_placed(&reopened(&document), &expected);
        }
    }

    /// An added line must not change the look of the lines around it.
    #[test]
    fn a_rebuild_keeps_the_spacing_and_fonts_of_unchanged_lines() {
        let content = "/P <</MCID 0>> BDC q 1 0 0 1 72 700 cm BT /F1 12 Tf 80 Tz 2 Tw 0.5 Tc 14 TL \
                       (First line) Tj T* 4 Tw [-1500 (Sec) 20 (ond) -4000 (line)] TJ \
                       0 -20 TD 120 Tz (Third line) Tj ET Q EMC";
        let mut document = document_with_content(content);
        let before = text_blocks(&document, 0).expect("model");
        assert_eq!(
            before.blocks[0].text(),
            "First line\nSecond line\nThird line"
        );
        let outcome = replace_text_block_inline(
            &mut document,
            0,
            0,
            "First line\nSecond line\nAdded line\nThird line",
        )
        .expect("add a line");
        assert_eq!(outcome.lines, 4);
        let after = text_blocks(&reopened(&document), 0).expect("model");
        let (old, new): (Vec<_>, Vec<_>) = (before.runs().collect(), after.runs().collect());
        assert_eq!(new.len(), 4, "{new:?}");
        for (from, to, moved) in [(0, 0, 0.0), (1, 1, 0.0), (2, 3, -20.0)] {
            let (old, new): (&TextRun, &TextRun) = (old[from], new[to]);
            assert_eq!(old.text.trim(), new.text.trim());
            assert_eq!(old.state.horizontal_scale, new.state.horizontal_scale);
            assert_eq!(old.state.word_spacing, new.state.word_spacing);
            assert_eq!(old.state.char_spacing, new.state.char_spacing);
            assert!((new.rect.x0() - old.rect.x0()).abs() < 0.05);
            assert!(
                (new.rect.x1() - old.rect.x1()).abs() < 0.05,
                "{old:?} {new:?}"
            );
            assert!(
                (new.start.y - old.start.y - moved).abs() < 0.05,
                "{old:?} {new:?}"
            );
        }
        // The new line looks like the line whose place it took.
        assert_eq!(new[2].text.trim(), "Added line");
        assert_eq!(new[2].state.horizontal_scale, 1.2);
    }

    /// Text that continues without a position of its own follows the new text.
    #[test]
    fn a_rebuild_keeps_the_text_that_continues_after_it() {
        let content = "/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (Hello ) Tj \
                       /Span <</MCID 1>> BDC [-250 (wor) 20 (ld)] TJ EMC ( again) Tj \
                       0 -20 Td (Below) Tj ET EMC";
        for (size, colour) in [(12.0, None), (24.0, None), (12.0, Some([1.0, 0.0, 0.0]))] {
            let mut document = document_with_content(content);
            let before = text_blocks(&document, 0).expect("model");
            let find = |model: &PageTextModel, text: &str| {
                model
                    .runs()
                    .find(|run| run.text.trim() == text)
                    .cloned()
                    .unwrap_or_else(|| panic!("no {text}"))
            };
            let index = find(&before, "world").index;
            let style = RunStyleOverride {
                font_size: Some(size),
                fill_color: colour,
                ..RunStyleOverride::default()
            };
            restyle_run_text(&mut document, 0, index, &style).expect("restyle");
            let after = text_blocks(&reopened(&document), 0).expect("model");
            let (word, again) = (find(&after, "world"), find(&after, "again"));
            assert!(
                (again.start.x - word.rect.x1()).abs() < 0.5,
                "{size}: {word:?} {again:?}"
            );
            assert_eq!(again.start.y, word.start.y);
            for text in ["Hello", "Below"] {
                let (old, new) = (find(&before, text), find(&after, text));
                assert!((old.start.x - new.start.x).abs() < 0.01, "{text}");
                assert!((old.start.y - new.start.y).abs() < 0.01, "{text}");
            }
        }
    }

    /// The same for mirrored text, runs out of order, gaps and text without a size.
    #[test]
    fn continued_text_keeps_its_place_in_unusual_lines() {
        let find = |document: &Document, text: &str| {
            let model = text_blocks(document, 0).expect("model");
            let run = model.runs().find(|run| run.text.trim() == text).cloned();
            run.unwrap_or_else(|| panic!("no {text}"))
        };
        let red = RunStyleOverride {
            fill_color: Some([1.0, 0.0, 0.0]),
            ..RunStyleOverride::default()
        };
        // Nothing but the colour changes, so the next text stays.
        for word in [
            "BT /F1 12 Tf -100 Tz 72 700 Td (Word) Tj",
            "BT /F1 12 Tf 150 Tz 2 Tc 72 700 Td (Word  ) Tj",
            "BT /F1 12 Tf 72 700 Td [(Word) -900] TJ",
            "BT /F1 12 Tf 14 TL 72 714 Td (Word) '",
            "BT /F1 12 Tf 0 1 -1 0 72 300 Tm (Word) Tj",
            "BT /F1 -12 Tf 72 700 Td (Word) Tj",
        ] {
            let mut document =
                document_with_content(&format!("/Span <</MCID 1>> BDC {word} EMC (Next) Tj ET"));
            let old = find(&document, "Next");
            let index = find(&document, "Word").index;
            restyle_run_text(&mut document, 0, index, &red).expect("restyle");
            let new = find(&reopened(&document), "Next");
            assert!(
                (old.start.x - new.start.x).abs() < 0.05
                    && (old.start.y - new.start.y).abs() < 0.05,
                "{word}: {old:?} {new:?}"
            );
        }
        // The first word of the line is the last one in the page content.
        let mut document = document_with_content(
            "/Span <</MCID 1>> BDC BT /F1 12 Tf 100 700 Td (Two) Tj -28 0 Td (One) Tj EMC \
             (Next) Tj ET",
        );
        let index = find(&document, "One").index;
        restyle_run_text(&mut document, 0, index, &red).expect("restyle");
        let document = reopened(&document);
        let model = text_blocks(&document, 0).expect("model");
        let end = model.runs().filter(|run| run.text.trim() != "Next");
        let end = end.map(|run| run.rect.x1()).fold(0.0, f32::max);
        let next = find(&document, "Next");
        assert!((next.start.x - end).abs() < 0.5, "{end} {next:?}");
        // Letter spacing moves the text position although the size is zero.
        let mut document = document_with_content(
            "/Span <</MCID 1>> BDC BT /F1 0 Tf 20 Tc 72 700 Td (Word) Tj EMC \
             /F1 12 Tf 0 Tc (Next) Tj ET",
        );
        let index = find(&document, "Word").index;
        let style = RunStyleOverride {
            font_size: Some(12.0),
            ..RunStyleOverride::default()
        };
        restyle_run_text(&mut document, 0, index, &style).expect("restyle");
        let document = reopened(&document);
        let (word, next) = (find(&document, "Word"), find(&document, "Next"));
        assert!(
            next.start.x > 152.0 && (next.start.x - word.rect.x1()).abs() < 0.5,
            "{word:?} {next:?}"
        );
    }

    #[test]
    fn a_new_colour_ends_with_its_block() {
        let mut document = document_with_content(
            "/P <</MCID 0>> BDC BT 0 g /F1 12 Tf 72 700 Td (First) Tj ET EMC \
             /P <</MCID 1>> BDC BT /F1 12 Tf 72 650 Td (Second) Tj ET EMC",
        );
        let style = RunStyleOverride {
            fill_color: Some([1.0, 0.0, 0.0]),
            ..RunStyleOverride::default()
        };
        restyle_run_text(&mut document, 0, 0, &style).expect("restyle");
        let document = reopened(&document);
        let content = document.page_content(0).expect("content");
        let model = text_blocks(&document, 0).expect("model");
        let colours: Vec<String> = model
            .runs()
            .map(|run| run.state.fill_operators(&content).trim().to_owned())
            .collect();
        assert_eq!(colours, ["1.0000 0.0000 0.0000 rg", "0 g"]);
    }

    /// A page can hold a font size of zero; an edit must still write numbers.
    #[test]
    fn a_zero_font_size_never_writes_an_infinite_number() {
        for size in ["0", "NaN", "inf", "1e400"] {
            let mut document = document_with_content(&format!(
                "BT /F1 12 Tf /F1 {size} Tf 20 Tc 72 700 Td [(Hello) -5000 (World)] TJ ET"
            ));
            let _ = replace_run_text(&mut document, 0, 0, "Helo World");
            let _ = replace_text_block_inline(&mut document, 0, 0, "Helo World\nMore");
            let content = document.page_content(0).expect("content");
            let written = String::from_utf8_lossy(&content).replace(&format!("/F1 {size} Tf"), "");
            assert!(!written.contains("inf"), "{written}");
            assert!(!written.contains("NaN"), "{written}");
        }
    }

    #[test]
    fn a_rebuild_keeps_the_colour_of_every_line() {
        let mut document = document_with_content(
            "/P <</MCID 0>> BDC BT 1 0 0 rg /F1 12 Tf 14 TL 72 700 Td (Red) Tj T* \
             0 0 1 rg (Blue) Tj T* /DeviceCMYK cs 0 0 0 1 scn (Black) Tj ET EMC \
             BT /F1 9 Tf 72 100 Td (Footer) Tj ET",
        );
        let colours = |document: &Document| -> Vec<(String, String)> {
            let content = document.page_content(0).expect("content");
            text_blocks(document, 0)
                .expect("model")
                .runs()
                .map(|run| {
                    let colour = run.state.fill_operators(&content).trim().to_owned();
                    (run.text.trim().to_owned(), colour)
                })
                .collect()
        };
        replace_text_block_inline(&mut document, 0, 0, "Red\nBlue\nNew\nBlack").expect("edit");
        let expected = [
            ("Red", "1 0 0 rg"),
            ("Blue", "0 0 1 rg"),
            ("New", "/DeviceCMYK cs 0 0 0 1 scn"),
            ("Black", "/DeviceCMYK cs 0 0 0 1 scn"),
            ("Footer", "/DeviceCMYK cs 0 0 0 1 scn"),
        ]
        .map(|(text, colour)| (text.to_owned(), colour.to_owned()));
        assert_eq!(colours(&reopened(&document)), expected);
    }

    #[test]
    fn added_and_removed_lines_keep_the_line_breaks_and_indents() {
        let content = "/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (Title) Tj 18 -20 Td (Point one) Tj \
                       0 -20 Td (Point two) Tj -18 -20 Td (End) Tj ET EMC \
                       BT 0 0 1 rg 72 300 Td (After) Tj ET";
        let mut document = document_with_content(content);
        replace_text_block_inline(
            &mut document,
            0,
            0,
            "Title\nPoint one\nPoint one and a half\nPoint two\nEnd",
        )
        .expect("add a line");
        let mut document = reopened(&document);
        assert_placed(
            &document,
            &[
                ("Title", 72.0, 700.0),
                ("Point one", 90.0, 680.0),
                ("Point one and a half", 90.0, 660.0),
                ("Point two", 90.0, 640.0),
                ("End", 72.0, 620.0),
                ("After", 72.0, 300.0),
            ],
        );
        replace_text_block_inline(&mut document, 0, 0, "Title\nPoint two\nEnd")
            .expect("remove two lines");
        assert_placed(
            &reopened(&document),
            &[
                ("Title", 72.0, 700.0),
                ("Point two", 90.0, 680.0),
                ("End", 72.0, 660.0),
                ("After", 72.0, 300.0),
            ],
        );
    }

    #[test]
    fn scaled_and_flipped_pages_keep_text_in_place() {
        // Browsers and Word draw with a flipped, scaled page matrix.
        let content = "q 0.5 0 0 -0.5 0 792 cm BT /F1 1 Tf 24 0 0 -24 144 184 Tm (First line) Tj \
                       24 0 0 -24 144 224 Tm (Second line) Tj ET Q";
        let first = document_with_content(content);
        let model = text_blocks(&first, 0).expect("model");
        let count = model.blocks.len();
        let last = count - 1;
        let changed = model.blocks[last]
            .text()
            .replace("Second line", "Second word");
        let mut document = document_with_content(content);
        replace_text_block_inline(&mut document, 0, last, &changed).expect("edit in place");
        assert_placed(
            &reopened(&document),
            &[("First line", 72.0, 700.0), ("Second word", 72.0, 680.0)],
        );

        let long = "word ".repeat(60);
        let mut document = document_with_content(content);
        let outcome = replace_text_block_inline(&mut document, 0, last, long.trim()).expect("wrap");
        assert!((3..=5).contains(&outcome.lines), "{} lines", outcome.lines);
        let document = reopened(&document);
        let runs = placed(&document);
        let start = &runs[runs.len() - outcome.lines];
        let expected = if count == 1 { 700.0 } else { 680.0 };
        assert!(
            (start.1 - 72.0).abs() < 0.05 && (start.2 - expected).abs() < 0.05,
            "{runs:?}"
        );
        for run in text_blocks(&document, 0).expect("model").runs() {
            assert!(run.rect.x1() <= 612.5, "{run:?}");
            assert!((run.state.scale.1 - 12.0).abs() < 0.01, "{run:?}");
        }
    }
}
