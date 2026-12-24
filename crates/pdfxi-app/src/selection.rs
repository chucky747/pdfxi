//! Text-selection model: drag points to ordered `(page, char offset)` ranges.
//!
//! Like [`crate::canvas`], this module is dependency-free. Rather than depend on
//! `pdfxi-text` (or any other crate), it defines the small [`SelectableTextPage`]
//! trait describing just the geometry selection needs. A caller that already
//! has `pdfxi_text::TextPage` values can implement this local trait for that
//! foreign type in its own crate (the trait is local, so the orphan rule
//! permits it), mapping bottom-up PDF baselines into the top-left-origin,
//! y-down page coordinates documented on [`SpanView`]. An owned
//! [`OwnedTextPage`] is provided for callers that do not have a backend.
//!
//! Offsets are **character** (Unicode scalar) offsets into a page's recovered
//! text, which makes slicing safe and deterministic for multibyte text. Drag
//! anchors and heads are normalized into an ordered [`Selection`] so selecting
//! forward or backward yields the same result. [`SelectionModel::selected_text`]
//! joins fragments from multiple pages with a newline.

use crate::canvas::{CanvasLayout, CanvasPoint, CanvasRect};

/// A borrowed view of one text span's geometry.
///
/// Coordinates are in PDF points with the origin at the page's top-left corner
/// and `y` increasing downward. `width`/`height` are the span's bounding box.
/// `chars` has the real box of every character; without it the positions are
/// interpolated evenly across `width`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpanView<'a> {
    /// The span's UTF-8 text.
    pub text: &'a str,
    /// Left edge of the span's box, in points.
    pub x: f32,
    /// Top edge of the span's box, in points (y-down).
    pub y: f32,
    /// Width of the span's box, in points.
    pub width: f32,
    /// Height of the span's box, in points.
    pub height: f32,
    /// One box for each `char` of `text`, or empty when they are not known. A
    /// character without a place on the page has an empty box.
    pub chars: &'a [CanvasRect],
    /// Where the PDF places each `char`, in its own coordinates, or empty.
    pub origins: &'a [Option<[f32; 2]>],
    /// Direction in which the text is read, for a span of one character.
    pub reading: (f32, f32),
}

/// A minimal text-page interface required by [`SelectionModel`].
///
/// Implement this for any backend text page. It intentionally exposes only the
/// page number and span geometry needed for hit testing, keeping this crate
/// dependency-light.
pub trait SelectableTextPage {
    /// The zero-based page number this text belongs to.
    fn page_number(&self) -> usize;

    /// Borrowed geometry for every span, in reading order.
    fn spans(&self) -> Vec<SpanView<'_>>;
}

/// An owned text span used by [`OwnedTextPage`].
#[derive(Clone, Debug, PartialEq)]
pub struct OwnedSpan {
    /// The span's UTF-8 text.
    pub text: String,
    /// Left edge of the span's box, in points.
    pub x: f32,
    /// Top edge of the span's box, in points (y-down).
    pub y: f32,
    /// Width of the span's box, in points.
    pub width: f32,
    /// Height of the span's box, in points.
    pub height: f32,
    /// One box for each `char` of `text`, or empty when they are not known.
    pub chars: Vec<CanvasRect>,
    /// Where the PDF places each `char`, in its own coordinates, or empty.
    pub origins: Vec<Option<[f32; 2]>>,
    /// Direction in which the text is read; `(1.0, 0.0)` is to the right.
    pub reading: (f32, f32),
}

impl OwnedSpan {
    /// Create a span with `text` at `(x, y)` and the given box size.
    pub fn new(text: impl Into<String>, x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            text: text.into(),
            x,
            y,
            width,
            height,
            chars: Vec::new(),
            origins: Vec::new(),
            reading: (1.0, 0.0),
        }
    }

    /// Attach one box for each `char` and the reading direction.
    #[must_use]
    pub fn with_chars(mut self, chars: Vec<CanvasRect>, reading: (f32, f32)) -> Self {
        self.chars = chars;
        self.reading = reading;
        self
    }

    /// Attach the PDF's own place of each `char`.
    #[must_use]
    pub fn with_origins(mut self, origins: Vec<Option<[f32; 2]>>) -> Self {
        self.origins = origins;
        self
    }
}

/// A backend-free text page implementing [`SelectableTextPage`].
#[derive(Clone, Debug, PartialEq)]
pub struct OwnedTextPage {
    page: usize,
    spans: Vec<OwnedSpan>,
}

impl OwnedTextPage {
    /// Create a text page from its zero-based `page` number and spans.
    pub fn new(page: usize, spans: Vec<OwnedSpan>) -> Self {
        Self { page, spans }
    }

    /// Create an empty text page.
    pub fn empty(page: usize) -> Self {
        Self::new(page, Vec::new())
    }

    /// The zero-based page number.
    pub fn page_number(&self) -> usize {
        self.page
    }

    /// The spans in reading order.
    pub fn spans(&self) -> &[OwnedSpan] {
        &self.spans
    }
}

impl SelectableTextPage for OwnedTextPage {
    fn page_number(&self) -> usize {
        self.page
    }

    fn spans(&self) -> Vec<SpanView<'_>> {
        self.spans
            .iter()
            .map(|span| SpanView {
                text: &span.text,
                x: span.x,
                y: span.y,
                width: span.width,
                height: span.height,
                chars: &span.chars,
                origins: &span.origins,
                reading: span.reading,
            })
            .collect()
    }
}

/// One end of a text selection: a page and a character offset into its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextAnchor {
    /// Zero-based page number.
    pub page: usize,
    /// Character offset into the page's concatenated text.
    pub offset: usize,
}

impl TextAnchor {
    /// Create an anchor for `page` at character `offset`.
    pub const fn new(page: usize, offset: usize) -> Self {
        Self { page, offset }
    }

    /// Ordering key used to normalize a selection.
    fn key(self) -> (usize, usize) {
        (self.page, self.offset)
    }
}

/// An ordered, normalized range of text across one or more pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// The earlier end (by page, then offset).
    pub start: TextAnchor,
    /// The later end (by page, then offset).
    pub end: TextAnchor,
}

impl Selection {
    /// Return `true` when the selection covers no characters.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// The selected character offsets of `page`, open-ended on a page the
    /// selection continues after.
    fn range_on(&self, page: usize) -> Option<(usize, usize)> {
        if !(self.start.page..=self.end.page).contains(&page) {
            return None;
        }
        let from = if page == self.start.page {
            self.start.offset
        } else {
            0
        };
        let to = if page == self.end.page {
            self.end.offset
        } else {
            usize::MAX
        };
        Some((from, to))
    }

    /// Return `true` when the selection spans more than one page.
    pub fn spans_pages(&self) -> bool {
        self.start.page != self.end.page
    }

    /// The number of pages touched by this selection (at least one).
    pub fn page_span(&self) -> usize {
        self.end.page.saturating_sub(self.start.page) + 1
    }
}

/// Tracks a text-selection drag and produces deterministic copy text.
///
/// Call [`Self::begin_at`] on pointer-down, [`Self::update_to`] while dragging,
/// and read [`Self::selection`] / [`Self::selected_text`] at any time. Anchors
/// may also be set directly with [`Self::set_anchor`] / [`Self::set_head`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionModel {
    anchor: Option<TextAnchor>,
    head: Option<TextAnchor>,
    dragging: bool,
}

impl SelectionModel {
    /// Create an empty selection model.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a selection exists (an anchor is set).
    ///
    /// This stays true after the button is released. Use
    /// [`Self::is_dragging`] to ask whether the pointer still owns it.
    pub fn is_active(&self) -> bool {
        self.anchor.is_some()
    }

    /// Whether a drag that began on the page is still in progress.
    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// End the drag and keep the selection it made.
    pub fn end_drag(&mut self) {
        self.dragging = false;
    }

    /// The drag anchor, if any.
    pub fn anchor(&self) -> Option<TextAnchor> {
        self.anchor
    }

    /// The current drag head, if any.
    pub fn head(&self) -> Option<TextAnchor> {
        self.head
    }

    /// Clear the selection entirely.
    pub fn clear(&mut self) {
        self.anchor = None;
        self.head = None;
        self.dragging = false;
    }

    /// Set the anchor directly (the head follows it until moved).
    pub fn set_anchor(&mut self, anchor: TextAnchor) {
        self.anchor = Some(anchor);
        if self.head.is_none() {
            self.head = Some(anchor);
        }
    }

    /// Set the head directly.
    pub fn set_head(&mut self, head: TextAnchor) {
        self.head = Some(head);
        if self.anchor.is_none() {
            self.anchor = Some(head);
        }
    }

    /// Set both ends at once, in any order.
    pub fn drag(&mut self, from: TextAnchor, to: TextAnchor) {
        self.anchor = Some(from);
        self.head = Some(to);
    }

    /// Start a drag at a canvas point.
    ///
    /// The point is mapped through `layout` to a page-local coordinate, then the
    /// nearest character on the matching [`SelectableTextPage`] becomes the
    /// anchor. If the point is off-page or the page has no characters, the model
    /// is cleared.
    pub fn begin_at<P: SelectableTextPage>(
        &mut self,
        point: CanvasPoint,
        layout: &CanvasLayout,
        pages: &[P],
    ) {
        self.clear();
        if let Some(anchor) = anchor_at(point, layout, pages) {
            self.anchor = Some(anchor);
            self.head = Some(anchor);
            self.dragging = true;
        }
    }

    /// Move the head of an active drag to a canvas point.
    ///
    /// Ignored when no drag is active or the point cannot be resolved.
    pub fn update_to<P: SelectableTextPage>(
        &mut self,
        point: CanvasPoint,
        layout: &CanvasLayout,
        pages: &[P],
    ) {
        if self.anchor.is_none() {
            return;
        }
        if let Some(anchor) = anchor_at(point, layout, pages) {
            self.head = Some(anchor);
        }
    }

    /// The normalized selection, or `None` when no drag is active.
    pub fn selection(&self) -> Option<Selection> {
        let anchor = self.anchor?;
        let head = self.head?;
        let (start, end) = if anchor.key() <= head.key() {
            (anchor, head)
        } else {
            (head, anchor)
        };
        Some(Selection { start, end })
    }

    /// Produce deterministic copy text for the current selection.
    ///
    /// Fragments from each touched page are concatenated in ascending page
    /// order and separated by a single newline. Returns an empty string when no
    /// selection exists, it is zero-length, or none of its pages are supplied.
    pub fn selected_text<P: SelectableTextPage>(&self, pages: &[P]) -> String {
        let Some(selection) = self.selection() else {
            return String::new();
        };
        if selection.is_empty() {
            return String::new();
        }

        let mut fragments: Vec<String> = Vec::new();
        for page_number in selection.start.page..=selection.end.page {
            let Some(page) = pages.iter().find(|page| page.page_number() == page_number) else {
                continue;
            };
            let chars = page_chars(page);
            let from = if page_number == selection.start.page {
                selection.start.offset
            } else {
                0
            };
            let to = if page_number == selection.end.page {
                selection.end.offset
            } else {
                chars.len()
            };
            let from = from.min(chars.len());
            let to = to.min(chars.len());
            if from < to {
                fragments.push(chars[from..to].iter().collect());
            }
        }
        fragments.join("\n")
    }

    /// The areas the selected characters cover, for each page in order.
    ///
    /// Every tool that marks the selection uses these areas: what is painted
    /// on the page is what is highlighted or redacted (BUG-237). They are in
    /// the coordinates of [`SpanView`], one for each span, and end before the
    /// characters that are not selected.
    pub fn selected_areas<P: SelectableTextPage>(
        &self,
        pages: &[P],
    ) -> Vec<(usize, Vec<CanvasRect>)> {
        self.areas_with_margin(pages, true, -AREA_INSET)
    }

    /// The areas that cover the selected characters completely.
    ///
    /// They are a little larger than [`Self::selected_areas`] and may touch
    /// other characters. Redaction uses them for the pixels of a scanned page,
    /// where nothing of the selected words may stay.
    pub fn covering_areas<P: SelectableTextPage>(
        &self,
        pages: &[P],
    ) -> Vec<(usize, Vec<CanvasRect>)> {
        self.areas_with_margin(pages, false, COVER_MARGIN)
    }

    /// The characters of each selected page that the PDF contains, split into
    /// the selected ones and the others. Pages without known places are left
    /// out.
    ///
    /// A character without a size, such as a joining mark, goes with the one
    /// before it: the pointer cannot select it alone.
    pub fn selected_letters<P: SelectableTextPage>(&self, pages: &[P]) -> Vec<SelectedLetters> {
        let Some(selection) = self.selection().filter(|found| !found.is_empty()) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for page in pages {
            let Some((from, to)) = selection.range_on(page.page_number()) else {
                continue;
            };
            let mut letters = SelectedLetters {
                page: page.page_number(),
                ..SelectedLetters::default()
            };
            let mut offset = 0usize;
            let mut known = true;
            for span in page.spans() {
                let mut taken = false;
                let count = span.text.chars().count();
                known &= span.origins.len() == count;
                for (position, char) in span.text.chars().enumerate() {
                    let sized = span.chars.get(position).is_none_or(has_size);
                    let inside = (from..to).contains(&(offset + position));
                    taken = inside || (taken && !sized);
                    if let Some(area) = span.chars.get(position).filter(|_| taken) {
                        letters.extent = letters.extent.max(area.width).max(area.height);
                    }
                    if let Some(origin) = span.origins.get(position).copied().flatten() {
                        if taken {
                            letters.selected.push((char, origin));
                        } else {
                            letters.kept.push((char, origin));
                        }
                    }
                }
                offset += count;
            }
            if known {
                found.push(letters);
            }
        }
        found
    }

    fn areas_with_margin<P: SelectableTextPage>(
        &self,
        pages: &[P],
        trim: bool,
        margin: f32,
    ) -> Vec<(usize, Vec<CanvasRect>)> {
        let Some(selection) = self.selection().filter(|found| !found.is_empty()) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for number in selection.start.page..=selection.end.page {
            let Some(page) = pages.iter().find(|page| page.page_number() == number) else {
                continue;
            };
            let Some((from, to)) = selection.range_on(number) else {
                continue;
            };
            let areas: Vec<CanvasRect> = areas_between(&page.spans(), from, to, trim)
                .into_iter()
                .map(|area| {
                    let margin = area.width.min(area.height) * margin;
                    CanvasRect::new(
                        area.x - margin,
                        area.y - margin,
                        area.width + 2.0 * margin,
                        area.height + 2.0 * margin,
                    )
                })
                .collect();
            if !areas.is_empty() {
                found.push((number, areas));
            }
        }
        found
    }
}

/// Share of the height left free around an area. Letters that only touch it
/// because of rounding are then never taken for a part of it.
const AREA_INSET: f32 = 0.02;

/// Share of the height added around an area that has to cover its letters.
const COVER_MARGIN: f32 = 0.05;

/// The characters of one page, split by [`SelectionModel::selected_letters`].
/// Each has the place the PDF gives it, in the coordinates of the PDF.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectedLetters {
    /// Zero-based page number.
    pub page: usize,
    /// The selected characters.
    pub selected: Vec<(char, [f32; 2])>,
    /// The largest side of a selected character, in points.
    pub extent: f32,
    /// All other characters of the page.
    pub kept: Vec<(char, [f32; 2])>,
}

/// One character with a place on the page.
struct PlacedChar {
    /// Index of its span.
    span: usize,
    /// Character offset in the page text.
    offset: usize,
    area: CanvasRect,
}

fn has_size(area: &CanvasRect) -> bool {
    area.width.is_finite() && area.height.is_finite() && area.width > 0.0 && area.height > 0.0
}

fn middle(area: &CanvasRect) -> (f32, f32) {
    (area.x + area.width * 0.5, area.y + area.height * 0.5)
}

/// Every character of `spans` that has a place on the page, in text order.
fn placed_chars(spans: &[SpanView<'_>]) -> Vec<PlacedChar> {
    let mut placed = Vec::new();
    let mut offset = 0usize;
    for (index, span) in spans.iter().enumerate() {
        let count = span.text.chars().count();
        let step = span.width / count.max(1) as f32;
        for position in 0..count {
            let area = if span.chars.len() == count {
                span.chars[position]
            } else {
                CanvasRect::new(span.x + position as f32 * step, span.y, step, span.height)
            };
            if has_size(&area) {
                placed.push(PlacedChar {
                    span: index,
                    offset: offset + position,
                    area,
                });
            }
        }
        offset += count;
    }
    placed
}

/// `area` without the part that `other`, a character next to it, also covers.
///
/// Kerning moves letters into each other. At least half of `area` always stays.
fn beside(area: CanvasRect, other: &CanvasRect) -> CanvasRect {
    let (at, next) = (middle(&area), middle(other));
    let (across, down) = (next.0 - at.0, next.1 - at.1);
    let cut = |low: f32, size: f32, other_low: f32, other_size: f32, delta: f32| {
        let half = low + size * 0.5;
        if delta > 0.0 {
            (low, (low + size).min(other_low.max(half)))
        } else if delta < 0.0 {
            (low.max((other_low + other_size).min(half)), low + size)
        } else {
            (low, low + size)
        }
    };
    if across.abs() >= down.abs() {
        let (low, high) = cut(area.x, area.width, other.x, other.width, across);
        CanvasRect::new(low, area.y, high - low, area.height)
    } else {
        let (low, high) = cut(area.y, area.height, other.y, other.height, down);
        CanvasRect::new(area.x, low, area.width, high - low)
    }
}

/// One area for each span with a character in `from..to`.
pub(crate) fn areas_of_range(spans: &[SpanView<'_>], from: usize, to: usize) -> Vec<CanvasRect> {
    areas_between(spans, from, to, true)
}

/// [`areas_of_range`]; without `trim` an area keeps the part that a character
/// outside the range also covers.
fn areas_between(spans: &[SpanView<'_>], from: usize, to: usize, trim: bool) -> Vec<CanvasRect> {
    let placed = placed_chars(spans);
    let mut areas: Vec<(usize, CanvasRect)> = Vec::new();
    for (index, char) in placed.iter().enumerate() {
        let inside = |other: &PlacedChar| other.offset >= from && other.offset < to;
        if !inside(char) {
            continue;
        }
        let mut area = char.area;
        let before = index.checked_sub(1).and_then(|before| placed.get(before));
        for other in [before, placed.get(index + 1)].into_iter().flatten() {
            if trim && !inside(other) {
                area = beside(area, &other.area);
            }
        }
        match areas.last_mut() {
            Some((span, whole)) if *span == char.span => {
                let left = whole.x.min(area.x);
                let top = whole.y.min(area.y);
                let right = (whole.x + whole.width).max(area.x + area.width);
                let bottom = (whole.y + whole.height).max(area.y + area.height);
                *whole = CanvasRect::new(left, top, right - left, bottom - top);
            }
            _ => areas.push((char.span, area)),
        }
    }
    areas.into_iter().map(|(_, area)| area).collect()
}

/// Resolve a canvas point to the nearest character anchor on its page.
fn anchor_at<P: SelectableTextPage>(
    point: CanvasPoint,
    layout: &CanvasLayout,
    pages: &[P],
) -> Option<TextAnchor> {
    let (page_index, x_pt, y_pt) = layout.page_point(point)?;
    let page = pages.iter().find(|page| page.page_number() == page_index)?;
    nearest_anchor(page, x_pt, y_pt)
}

/// Find the boundary between two characters that is closest to `(x_pt, y_pt)`.
///
/// Every character offers the edge where reading enters it and the edge where
/// reading leaves it, so the pointer decides letter by letter which ones are
/// selected. The end of the last character is an edge too: a drag that finishes
/// past the end of the last line includes every glyph (T-0453).
fn nearest_anchor<P: SelectableTextPage>(page: &P, x_pt: f32, y_pt: f32) -> Option<TextAnchor> {
    let spans = page.spans();
    let placed = placed_chars(&spans);
    let mut best: Option<(usize, f64)> = None;
    for (index, char) in placed.iter().enumerate() {
        let neighbour = |other: Option<&PlacedChar>, sign: f32| {
            other.filter(|other| other.span == char.span).map(|other| {
                let (at, to) = (middle(&char.area), middle(&other.area));
                ((to.0 - at.0) * sign, (to.1 - at.1) * sign)
            })
        };
        let before = index.checked_sub(1).and_then(|before| placed.get(before));
        let reading = neighbour(placed.get(index + 1), 1.0)
            .or_else(|| neighbour(before, -1.0))
            .unwrap_or(spans[char.span].reading);
        let (x, y) = middle(&char.area);
        let (half_x, half_y) = if reading.0.abs() >= reading.1.abs() {
            (char.area.width * 0.5 * reading.0.signum(), 0.0)
        } else {
            (0.0, char.area.height * 0.5 * reading.1.signum())
        };
        // The letters of a ligature share one place and are selected together.
        let same = |other: &&PlacedChar| other.span == char.span && other.area == char.area;
        let start = placed[..index].iter().rev().take_while(same).count();
        let end = placed[index..].iter().take_while(same).count();
        let (start, end) = (
            placed[index - start].offset,
            placed[index + end - 1].offset + 1,
        );
        consider_anchor(&mut best, start, x - half_x, y - half_y, x_pt, y_pt);
        consider_anchor(&mut best, end, x + half_x, y + half_y, x_pt, y_pt);
    }
    if best.is_none() {
        // No character has a size; the ends of the spans are all there is.
        let mut offset = 0usize;
        for span in &spans {
            let count = span.text.chars().count();
            let y = span.y + span.height * 0.5;
            if count > 0 {
                consider_anchor(&mut best, offset, span.x, y, x_pt, y_pt);
                let end = span.x + span.width;
                consider_anchor(&mut best, offset + count, end, y, x_pt, y_pt);
            }
            offset += count;
        }
    }
    best.map(|(offset, _)| TextAnchor::new(page.page_number(), offset))
}

/// Keep the closest candidate offset, preferring the later offset on a tie.
fn consider_anchor(
    best: &mut Option<(usize, f64)>,
    offset: usize,
    x: f32,
    y: f32,
    x_pt: f32,
    y_pt: f32,
) {
    let dx = f64::from(x - x_pt);
    let dy = f64::from(y - y_pt);
    let distance = dx * dx + dy * dy;
    if best.is_none_or(|(best_offset, best_distance)| {
        distance < best_distance || (distance == best_distance && offset > best_offset)
    }) {
        *best = Some((offset, distance));
    }
}

/// Concatenate all span characters of a page into one vector.
fn page_chars<P: SelectableTextPage>(page: &P) -> Vec<char> {
    let mut chars = Vec::new();
    for span in page.spans() {
        chars.extend(span.text.chars());
    }
    chars
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{CanvasSize, PageSize};
    use crate::view::{ViewMode, Zoom};

    fn page_zero() -> OwnedTextPage {
        OwnedTextPage::new(0, vec![OwnedSpan::new("Hello", 0.0, 0.0, 50.0, 10.0)])
    }

    fn page_one() -> OwnedTextPage {
        OwnedTextPage::new(1, vec![OwnedSpan::new("World", 0.0, 0.0, 50.0, 10.0)])
    }

    fn single_page_layout() -> CanvasLayout {
        CanvasLayout::standard(
            ViewMode::Continuous,
            Zoom::custom(1.0),
            CanvasSize::new(800.0, 900.0),
            &[PageSize::new(612.0, 792.0)],
        )
    }

    #[test]
    fn selection_normalization_in_both_drag_directions() {
        let mut forward = SelectionModel::new();
        forward.drag(TextAnchor::new(0, 2), TextAnchor::new(0, 5));
        let mut backward = SelectionModel::new();
        backward.drag(TextAnchor::new(0, 5), TextAnchor::new(0, 2));
        assert_eq!(forward.selection(), backward.selection());
        assert_eq!(
            forward.selection(),
            Some(Selection {
                start: TextAnchor::new(0, 2),
                end: TextAnchor::new(0, 5),
            })
        );

        // Reversed page order is normalized by (page, offset).
        let mut cross = SelectionModel::new();
        cross.drag(TextAnchor::new(1, 3), TextAnchor::new(0, 1));
        let selection = cross.selection().expect("normalized");
        assert_eq!(selection.start, TextAnchor::new(0, 1));
        assert_eq!(selection.end, TextAnchor::new(1, 3));
        assert_eq!(selection.page_span(), 2);
    }

    #[test]
    fn empty_selection_copies_to_empty_string() {
        let pages = [page_zero(), page_one()];
        let mut model = SelectionModel::new();
        assert_eq!(model.selected_text(&pages), "");
        assert!(model.selection().is_none());

        model.drag(TextAnchor::new(0, 3), TextAnchor::new(0, 3));
        assert!(
            model
                .selection()
                .is_some_and(|selection| selection.is_empty())
        );
        assert_eq!(model.selected_text(&pages), "");

        model.clear();
        assert!(!model.is_active());
        assert_eq!(model.selected_text(&pages), "");
    }

    #[test]
    fn cross_page_selection_copy_joins_with_newline_in_page_order() {
        let pages = [page_zero(), page_one()]; // "Hello" / "World"
        let mut model = SelectionModel::new();
        // From character 3 of page 0 ("lo") through character 3 of page 1 ("Wor").
        model.drag(TextAnchor::new(0, 3), TextAnchor::new(1, 3));
        assert_eq!(model.selected_text(&pages), "lo\nWor");

        // Supplying pages out of order still produces ascending page order.
        let reversed = [page_one(), page_zero()];
        assert_eq!(model.selected_text(&reversed), "lo\nWor");
    }

    #[test]
    fn same_page_selection_copy_uses_character_offsets() {
        let pages = [page_zero()];
        let mut model = SelectionModel::new();
        model.drag(TextAnchor::new(0, 1), TextAnchor::new(0, 4));
        assert_eq!(model.selected_text(&pages), "ell");
    }

    #[test]
    fn multibyte_copy_slices_on_character_boundaries() {
        let pages = [OwnedTextPage::new(
            0,
            vec![OwnedSpan::new("café", 0.0, 0.0, 40.0, 10.0)],
        )];
        let mut model = SelectionModel::new();
        // "café" has four characters; offset 3 is the 'é' (2 bytes).
        model.drag(TextAnchor::new(0, 2), TextAnchor::new(0, 4));
        assert_eq!(model.selected_text(&pages), "fé");
    }

    #[test]
    fn begin_and_update_map_points_to_characters() {
        let layout = single_page_layout();
        let pages = [page_zero()]; // "ABCD"-style evenly spaced text on page 0
        let rect = layout.page(0).expect("page 0").rect;

        let mut model = SelectionModel::new();
        // Span x=0 width=50 for "Hello": the letters meet at 10, 20, 30 and 40.
        // x=37 is in the right half of the second 'l', so its end is closest.
        model.begin_at(
            CanvasPoint::new(rect.x + 37.0, rect.y + 5.0),
            &layout,
            &pages,
        );
        assert_eq!(model.anchor(), Some(TextAnchor::new(0, 4)));
        assert_eq!(model.head(), Some(TextAnchor::new(0, 4)));

        // Drag backward to x=3, the left half of 'H'.
        model.update_to(
            CanvasPoint::new(rect.x + 3.0, rect.y + 5.0),
            &layout,
            &pages,
        );
        assert_eq!(model.head(), Some(TextAnchor::new(0, 0)));
        assert_eq!(model.selected_text(&pages), "Hell");
    }

    /// "WiW" with real widths: 20, 4 and 20 points. An even split would put
    /// the narrow letter between 14.7 and 29.3.
    fn uneven_page() -> OwnedTextPage {
        let boxes = [(0.0, 20.0), (20.0, 4.0), (24.0, 20.0)]
            .map(|(x, width)| CanvasRect::new(x, 0.0, width, 10.0));
        OwnedTextPage::new(
            0,
            vec![
                OwnedSpan::new("WiW", 0.0, 0.0, 44.0, 10.0).with_chars(boxes.to_vec(), (1.0, 0.0)),
            ],
        )
    }

    /// BUG-237: the area ends where the selected characters end.
    #[test]
    fn a_selected_letter_is_marked_alone() {
        let layout = single_page_layout();
        let rect = layout.page(0).expect("page 0").rect;
        let pages = [uneven_page()];
        let mut model = SelectionModel::new();
        let at = |x: f32| CanvasPoint::new(rect.x + x, rect.y + 5.0);
        model.begin_at(at(20.5), &layout, &pages);
        model.update_to(at(23.5), &layout, &pages);
        assert_eq!(model.selected_text(&pages), "i");
        let areas = model.selected_areas(&pages);
        assert_eq!(areas.len(), 1);
        let [area] = areas[0].1[..] else {
            panic!("one area: {areas:?}");
        };
        assert!(area.x > 20.0 && area.x + area.width < 24.0, "{area:?}");
        assert!(area.width > 3.5 && area.height > 9.5, "{area:?}");

        // Everything, both ways round, and nothing.
        model.drag(TextAnchor::new(0, 3), TextAnchor::new(0, 0));
        let whole = model.selected_areas(&pages)[0].1[0];
        assert!(whole.x < 0.5 && whole.width > 43.0, "{whole:?}");
        model.drag(TextAnchor::new(0, 1), TextAnchor::new(0, 1));
        assert!(model.selected_areas(&pages).is_empty());
    }

    /// Kerning lets letters overlap; the letter beside the selection is free.
    #[test]
    fn an_area_stops_at_the_letter_beside_it() {
        let boxes = [(0.0, 10.0), (8.0, 10.0), (16.0, 10.0)];
        for turned in [false, true] {
            let place = |(at, size): (f32, f32)| {
                if turned {
                    CanvasRect::new(0.0, at, 10.0, size)
                } else {
                    CanvasRect::new(at, 0.0, size, 10.0)
                }
            };
            // One span for each letter when the text is turned, as extracted.
            let spans = if turned {
                boxes
                    .iter()
                    .map(|found| {
                        let area = place(*found);
                        OwnedSpan::new("A", area.x, area.y, area.width, area.height)
                            .with_chars(vec![area], (0.0, 1.0))
                    })
                    .collect()
            } else {
                vec![
                    OwnedSpan::new("AVA", 0.0, 0.0, 26.0, 10.0)
                        .with_chars(boxes.map(place).to_vec(), (1.0, 0.0)),
                ]
            };
            let pages = [OwnedTextPage::new(0, spans)];
            let mut model = SelectionModel::new();
            model.drag(TextAnchor::new(0, 1), TextAnchor::new(0, 2));
            let area = model.selected_areas(&pages)[0].1[0];
            let (low, high) = if turned {
                (area.y, area.y + area.height)
            } else {
                (area.x, area.x + area.width)
            };
            assert!(low > 10.0 && high < 16.0 && high - low > 5.0, "{area:?}");

            // Pressing on the letter picks its nearest end in reading order.
            let page = &pages[0];
            let nearest = |along: f32| {
                let (x, y) = if turned { (5.0, along) } else { (along, 5.0) };
                nearest_anchor(page, x, y).expect("an end").offset
            };
            assert_eq!((nearest(-3.0), nearest(9.0), nearest(26.0)), (0, 1, 3));
        }
    }

    /// Text read from right to left: the first letter is on the right.
    #[test]
    fn text_read_to_the_left_is_selected_letter_by_letter() {
        let boxes = [20.0, 10.0, 0.0].map(|x| CanvasRect::new(x, 0.0, 10.0, 10.0));
        let page = OwnedTextPage::new(
            0,
            vec![
                OwnedSpan::new("abc", 0.0, 0.0, 30.0, 10.0).with_chars(boxes.to_vec(), (1.0, 0.0)),
            ],
        );
        let nearest = |x: f32| nearest_anchor(&page, x, 5.0).expect("an end").offset;
        assert_eq!((nearest(29.0), nearest(19.0), nearest(1.0)), (0, 1, 3));
        let pages = [page];
        let mut model = SelectionModel::new();
        model.drag(TextAnchor::new(0, 0), TextAnchor::new(0, 1));
        let area = model.selected_areas(&pages)[0].1[0];
        assert!(area.x > 20.0 && area.x + area.width < 30.0, "{area:?}");
    }

    #[test]
    fn off_page_begin_clears_the_model_and_update_is_ignored() {
        let layout = single_page_layout();
        let pages = [page_zero()];
        let mut model = SelectionModel::new();
        model.drag(TextAnchor::new(0, 1), TextAnchor::new(0, 2));
        model.begin_at(CanvasPoint::new(-20.0, -20.0), &layout, &pages);
        assert!(!model.is_active());
        assert_eq!(model.selected_text(&pages), "");

        model.set_anchor(TextAnchor::new(0, 0));
        let before = model.head();
        model.update_to(CanvasPoint::new(-20.0, -20.0), &layout, &pages);
        assert_eq!(model.head(), before);
    }

    #[test]
    fn dragging_past_the_right_edge_includes_the_last_character() {
        let layout = single_page_layout();
        let pages = [page_zero()]; // "Hello" at x=0..50
        let rect = layout.page(0).expect("page 0").rect;
        let mut model = SelectionModel::new();
        // Start just inside the page left of the first glyph center (offset 0),
        // then drag well past the span's right edge.
        model.begin_at(
            CanvasPoint::new(rect.x + 1.0, rect.y + 5.0),
            &layout,
            &pages,
        );
        model.update_to(
            CanvasPoint::new(rect.x + 120.0, rect.y + 5.0),
            &layout,
            &pages,
        );
        assert_eq!(model.head(), Some(TextAnchor::new(0, 5)));
        assert_eq!(model.selected_text(&pages), "Hello");
    }

    #[test]
    fn a_drag_below_the_last_line_reaches_the_end_of_the_text() {
        // Two lines, each its own span: "ab" then "cd" at y=20.
        let page = OwnedTextPage::new(
            0,
            vec![
                OwnedSpan::new("ab", 0.0, 0.0, 20.0, 10.0),
                OwnedSpan::new("cd", 0.0, 20.0, 20.0, 10.0),
            ],
        );
        let layout = single_page_layout();
        let pages = [page];
        let rect = layout.page(0).expect("page 0").rect;
        let mut model = SelectionModel::new();
        model.begin_at(
            CanvasPoint::new(rect.x + 2.0, rect.y + 5.0),
            &layout,
            &pages,
        );
        // Below and to the right of every span: the nearest line is the last
        // one, and its right end is the end boundary of the page text.
        model.update_to(
            CanvasPoint::new(rect.x + 180.0, rect.y + 80.0),
            &layout,
            &pages,
        );
        assert_eq!(model.head(), Some(TextAnchor::new(0, 4)));
        assert_eq!(model.selected_text(&pages), "abcd");
    }

    #[test]
    fn empty_page_produces_no_anchor() {
        let layout = single_page_layout();
        let pages = [OwnedTextPage::empty(0)];
        let rect = layout.page(0).expect("page 0").rect;
        let mut model = SelectionModel::new();
        model.begin_at(
            CanvasPoint::new(rect.x + 10.0, rect.y + 5.0),
            &layout,
            &pages,
        );
        assert!(!model.is_active());
    }

    /// BUG-237: a pointer never selects half of a ligature, and a mark without
    /// a size goes with the letter before it.
    #[test]
    fn a_ligature_is_selected_whole() {
        let shared = CanvasRect::new(10.0, 0.0, 10.0, 10.0);
        let boxes = vec![
            CanvasRect::new(0.0, 0.0, 10.0, 10.0),
            shared,
            shared,
            CanvasRect::new(0.0, 0.0, 0.0, 0.0),
            CanvasRect::new(20.0, 0.0, 10.0, 10.0),
        ];
        let origins = [0.0, 10.0, 10.0, 20.0, 20.0].map(|x| Some([x, 2.0]));
        let page = OwnedTextPage::new(
            0,
            vec![
                OwnedSpan::new("afi\u{200d}b", 0.0, 0.0, 30.0, 10.0)
                    .with_chars(boxes, (1.0, 0.0))
                    .with_origins(origins.to_vec()),
            ],
        );
        let at = |x: f32| nearest_anchor(&page, x, 5.0).expect("a place").offset;
        assert_eq!([at(1.0), at(11.0), at(14.0)], [0, 1, 1]);
        assert!(at(16.0) >= 3, "{}", at(16.0));
        let mut selection = SelectionModel::new();
        selection.drag(TextAnchor::new(0, 1), TextAnchor::new(0, 3));
        let letters = selection.selected_letters(&[page]);
        let text = |found: &[(char, [f32; 2])]| found.iter().map(|(char, _)| *char).collect();
        let selected: String = text(&letters[0].selected);
        let kept: String = text(&letters[0].kept);
        assert_eq!((selected.as_str(), kept.as_str()), ("fi\u{200d}", "ab"));
    }
}
