//! The empty-document Home (empty state) surface.

use crate::design::{Icon, Palette, icon};
use crate::ui::library::RecentEntry;
use crate::ui::{AppCommand, PdfxiApp};
use std::path::{Path, PathBuf};

use super::widgets::primary_button;

/// Scroll-area result returned by the compact recent list.
type RecentScrollOutput = egui::containers::scroll_area::ScrollAreaOutput<()>;

/// Height of one compact recent row, in UI points.
const ROW_HEIGHT: f32 = 48.0;
/// Narrowest comfortable recent column, in UI points.
const MIN_COLUMN_WIDTH: f32 = 280.0;
/// Most columns the responsive recent grid ever uses.
const MAX_COLUMNS: usize = 3;
/// Gap between recent rows and columns, in UI points.
const COLUMN_GAP: f32 = 8.0;

/// Pure responsive geometry for the Recent list.
///
/// Columns are derived from the available width and clamped to `1..=3`; rows
/// are `ceil(entries / columns)`. Keeping this free of `egui` lets a widget test
/// assert compactness without depending on the painted geometry.
#[derive(Debug, Clone, Copy)]
struct RecentLayout {
    columns: usize,
    rows: usize,
    row_height: f32,
    column_width: f32,
}

impl RecentLayout {
    /// Compute the layout for `entry_count` entries in `available_width`.
    fn new(available_width: f32, entry_count: usize) -> Self {
        let fit = ((available_width + COLUMN_GAP) / (MIN_COLUMN_WIDTH + COLUMN_GAP)).floor();
        let columns = (fit as isize).clamp(1, MAX_COLUMNS as isize) as usize;
        let column_width = (available_width - COLUMN_GAP * (columns - 1) as f32) / columns as f32;
        let rows = if entry_count == 0 {
            0
        } else {
            entry_count.div_ceil(columns)
        };
        Self {
            columns,
            rows,
            row_height: ROW_HEIGHT,
            column_width,
        }
    }
}

/// The ten-character day prefix of a stored RFC 3339 opening time.
///
/// The Home row paints this once at its right edge; it is deliberately not
/// repeated in [`recent_meta_line`] (BUG-075).
fn recent_day(last_opened: &str) -> String {
    last_opened.chars().take(10).collect()
}

/// The metadata line under a recent title: the folder and, when the document
/// was left past page one, the last page. It never repeats the day.
fn recent_meta_line(folder: &str, last_page: usize) -> String {
    if last_page > 1 {
        format!("{folder}  p{last_page}")
    } else {
        folder.to_owned()
    }
}

/// Gap between an elided recent title and the right-aligned day, in points.
const DAY_GAP: f32 = 12.0;

/// Neutral label for a filesystem root, a relative parent, or an unknown
/// profile root.
const NEUTRAL_FOLDER_LABEL: &str = "Files";

/// Label for a document opened directly in the user's profile root.
const PROFILE_ROOT_FOLDER_LABEL: &str = "Documents";

/// Suffix that tells the user a recent file is gone.
const MISSING_SUFFIX: &str = " (missing)";

/// How long a cached missing/available state is trusted before it is checked
/// again with the filesystem, in seconds of frame time.
const MISSING_REFRESH_SECONDS: f64 = 2.0;

/// Per-thread Home frame cache. The viewer has one Home surface and paints it
/// on one thread, so a thread-local keeps every repaint free of file stats while
/// still refreshing when the recent list changes or the TTL passes.
#[derive(Default)]
struct HomeFrameCache {
    paths: Vec<PathBuf>,
    missing: Vec<bool>,
    refreshed_at: f64,
}

thread_local! {
    static HOME_CACHE: std::cell::RefCell<HomeFrameCache> =
        std::cell::RefCell::new(HomeFrameCache::default());
}

// Test-only count of filesystem missing checks, per test thread.
#[cfg(test)]
thread_local! {
    static MISSING_STATS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test-only: how many missing checks have run on this thread.
#[cfg(test)]
fn missing_stat_count() -> usize {
    MISSING_STATS.with(std::cell::Cell::get)
}

/// Test-only: forget the thread's cached Home state and stat counter.
#[cfg(test)]
fn reset_home_cache() {
    HOME_CACHE.with(|cache| *cache.borrow_mut() = HomeFrameCache::default());
    MISSING_STATS.with(|count| count.set(0));
}

/// Whether `path` is gone. This is the only filesystem check in the Home list
/// and it runs only from a cache refresh.
fn entry_is_missing(path: &Path) -> bool {
    #[cfg(test)]
    MISSING_STATS.with(|count| count.set(count.get() + 1));
    !path.is_file()
}

/// Missing flags aligned with `recents`.
///
/// Refreshes the thread's cache when the path list changes or when
/// [`MISSING_REFRESH_SECONDS`] of frame time has passed; every other frame only
/// clones the cached booleans, so the repaint never stats a file.
fn cached_missing(recents: &[RecentEntry], now: f64) -> Vec<bool> {
    HOME_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        let same = cache.paths.len() == recents.len()
            && cache
                .paths
                .iter()
                .zip(recents)
                .all(|(path, entry)| path == &entry.path);
        let fresh =
            now >= cache.refreshed_at && (now - cache.refreshed_at) < MISSING_REFRESH_SECONDS;
        if !same || !fresh {
            cache.paths = recents.iter().map(|entry| entry.path.clone()).collect();
            cache.missing = recents
                .iter()
                .map(|entry| entry_is_missing(&entry.path))
                .collect();
            cache.refreshed_at = now;
        }
        cache.missing.clone()
    })
}

/// Canonical user profile folder, resolved at most once per process.
///
/// The recent rows repaint every frame; they must never call the filesystem.
/// The one resolution happens here and every later lookup is a cheap cache hit.
static PROFILE_ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

/// Test-only count of profile-root resolutions.
#[cfg(test)]
static PROFILE_RESOLUTIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Test-only: how many profile-root resolutions have run.
#[cfg(test)]
fn profile_resolution_count() -> usize {
    PROFILE_RESOLUTIONS.load(std::sync::atomic::Ordering::Relaxed)
}

/// The current user's canonical profile folder, if it can be resolved.
fn profile_root() -> Option<&'static Path> {
    PROFILE_ROOT
        .get_or_init(|| {
            #[cfg(test)]
            PROFILE_RESOLUTIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
            let home = PathBuf::from(home);
            Some(std::fs::canonicalize(&home).unwrap_or(home))
        })
        .as_deref()
}

/// Pure folder-label decision with an injected profile root.
///
/// Never touches the filesystem. A document opened directly in the user's
/// profile root would otherwise print the account name, so that one case shows
/// the neutral "Documents". A relative parent, a filesystem/UNC root, another
/// account's home under a `Users` folder, or an unknown profile root shows the
/// neutral "Files"; every other folder keeps its own name.
fn recent_folder_label_with_root(path: &Path, profile_root: Option<&Path>) -> String {
    let Some(parent) = path.parent() else {
        return NEUTRAL_FOLDER_LABEL.to_owned();
    };
    if !parent.is_absolute() || is_filesystem_root(parent) || parent.file_name().is_none() {
        return NEUTRAL_FOLDER_LABEL.to_owned();
    }
    match profile_root {
        Some(home) if normalized_path(parent) == normalized_path(home) => {
            PROFILE_ROOT_FOLDER_LABEL.to_owned()
        }
        // Another account's home under a Users folder reveals the account name;
        // show the neutral label. A deeper folder (D:\Users\bob\work) keeps its
        // own name below.
        Some(_) if is_direct_child_of_users(parent) => NEUTRAL_FOLDER_LABEL.to_owned(),
        Some(_) => parent
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| NEUTRAL_FOLDER_LABEL.to_owned()),
        // Without a known profile root, never guess a folder name: it could be
        // the account name.
        None => NEUTRAL_FOLDER_LABEL.to_owned(),
    }
}

/// Whether `path` is a direct child of a folder named `Users` (any drive,
/// case-insensitive).
fn is_direct_child_of_users(path: &Path) -> bool {
    path.parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("Users"))
}

/// Whether `path` is a drive root (`C:\`) or a UNC share root
/// (`\\server\share`) with no folder below it.
fn is_filesystem_root(path: &Path) -> bool {
    let mut components = path.components();
    matches!(components.next(), Some(std::path::Component::Prefix(_)))
        && matches!(components.next(), Some(std::path::Component::RootDir))
        && components.next().is_none()
}

/// Compare text without the Windows verbatim prefix, a trailing separator, or
/// case (Windows only).
fn normalized_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let stripped = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text.into_owned()
    };
    let trimmed = stripped.trim_end_matches(['\\', '/']);
    #[cfg(windows)]
    {
        trimmed.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        trimmed.to_owned()
    }
}

/// Combining marks (Mn/Mc) in the composing blocks the viewer's UI text can
/// carry. A full Unicode table is not a direct dependency, so this covers the
/// common Latin, Hebrew, Arabic, Indic, Thai/Lao, Tibetan, Myanmar and Hangul
/// ranges; ZWJ, variation selectors and emoji modifiers are handled separately.
fn is_combining_mark(c: char) -> bool {
    matches!(
        c as u32,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x0711
            | 0x0730..=0x074A
            | 0x07A6..=0x07B0
            | 0x07EB..=0x07F3
            | 0x0816..=0x0819
            | 0x081B..=0x0823
            | 0x0825..=0x0827
            | 0x0829..=0x082D
            | 0x0859..=0x085B
            | 0x0898..=0x089F
            | 0x08CA..=0x08E1
            | 0x08E3..=0x0903
            | 0x093A..=0x094F
            | 0x0951..=0x0957
            | 0x0962..=0x0963
            | 0x0981..=0x0983
            | 0x09BC
            | 0x09BE..=0x09C4
            | 0x09C7..=0x09C8
            | 0x09CB..=0x09CD
            | 0x09D7
            | 0x09E2..=0x09E3
            | 0x0A01..=0x0A03
            | 0x0A3C
            | 0x0A3E..=0x0A42
            | 0x0A47..=0x0A48
            | 0x0A4B..=0x0A4D
            | 0x0A51
            | 0x0A70..=0x0A71
            | 0x0A75
            | 0x0A81..=0x0A83
            | 0x0ABC
            | 0x0ABE..=0x0AC5
            | 0x0AC7..=0x0AC9
            | 0x0ACB..=0x0ACD
            | 0x0AE2..=0x0AE3
            | 0x0B01..=0x0B03
            | 0x0B3C
            | 0x0B3E..=0x0B44
            | 0x0B47..=0x0B48
            | 0x0B4B..=0x0B4D
            | 0x0B56..=0x0B57
            | 0x0B62..=0x0B63
            | 0x0B82
            | 0x0BBE..=0x0BC2
            | 0x0BC6..=0x0BC8
            | 0x0BCA..=0x0BCD
            | 0x0BD7
            | 0x0C00..=0x0C04
            | 0x0C3E..=0x0C44
            | 0x0C46..=0x0C48
            | 0x0C4A..=0x0C4D
            | 0x0C55..=0x0C56
            | 0x0C62..=0x0C63
            | 0x0C81..=0x0C83
            | 0x0CBC
            | 0x0CBE..=0x0CC4
            | 0x0CC6..=0x0CC8
            | 0x0CCA..=0x0CCD
            | 0x0CD5..=0x0CD6
            | 0x0CE2..=0x0CE3
            | 0x0D00..=0x0D03
            | 0x0D3B..=0x0D3C
            | 0x0D3E..=0x0D44
            | 0x0D46..=0x0D48
            | 0x0D4A..=0x0D4D
            | 0x0D57
            | 0x0D62..=0x0D63
            | 0x0D81..=0x0D83
            | 0x0DCA
            | 0x0DCF..=0x0DD4
            | 0x0DD6
            | 0x0DD8..=0x0DDF
            | 0x0DF2..=0x0DF3
            | 0x0E31
            | 0x0E34..=0x0E3A
            | 0x0E47..=0x0E4E
            | 0x0EB1
            | 0x0EB4..=0x0EB9
            | 0x0EBB..=0x0EBC
            | 0x0EC8..=0x0ECD
            | 0x0F18..=0x0F19
            | 0x0F35
            | 0x0F37
            | 0x0F39
            | 0x0F3E..=0x0F3F
            | 0x0F71..=0x0F84
            | 0x0F86..=0x0F87
            | 0x0F8D..=0x0F97
            | 0x0F99..=0x0FBC
            | 0x0FC6
            | 0x102B..=0x103E
            | 0x1056..=0x1059
            | 0x105E..=0x1060
            | 0x1062..=0x1064
            | 0x1067..=0x106D
            | 0x1071..=0x1074
            | 0x1082..=0x108D
            | 0x108F
            | 0x109A..=0x109D
            | 0x1160..=0x11FF
            | 0x135D..=0x135F
            | 0x1712..=0x1714
            | 0x1732..=0x1734
            | 0x1752..=0x1753
            | 0x1772..=0x1773
            | 0x17B4..=0x17D3
            | 0x17DD
            | 0x180B..=0x180D
            | 0x180F
            | 0x1885..=0x1886
            | 0x18A9
            | 0x1920..=0x192B
            | 0x1930..=0x193B
            | 0x1A17..=0x1A1B
            | 0x1A55..=0x1A5E
            | 0x1A60..=0x1A7C
            | 0x1A7F
            | 0x1AB0..=0x1ACE
            | 0x1B00..=0x1B04
            | 0x1B34..=0x1B44
            | 0x1B6B..=0x1B73
            | 0x1B80..=0x1B82
            | 0x1BA1..=0x1BAD
            | 0x1BE6..=0x1BF3
            | 0x1C24..=0x1C37
            | 0x1CD0..=0x1CD2
            | 0x1CD4..=0x1CE8
            | 0x1CED
            | 0x1CF4
            | 0x1CF7..=0x1CF9
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20F0
            | 0x2CEF..=0x2CF1
            | 0x2D7F
            | 0x2DE0..=0x2DFF
            | 0x302A..=0x302F
            | 0x3099..=0x309A
            | 0xA66F..=0xA672
            | 0xA674..=0xA67D
            | 0xA69E..=0xA69F
            | 0xA6F0..=0xA6F1
            | 0xA802
            | 0xA806
            | 0xA80B
            | 0xA823..=0xA827
            | 0xA880..=0xA881
            | 0xA8B4..=0xA8C5
            | 0xA8E0..=0xA8F1
            | 0xA8FF
            | 0xA926..=0xA92D
            | 0xA947..=0xA953
            | 0xA980..=0xA983
            | 0xA9B3..=0xA9C0
            | 0xA9E5
            | 0xAA29..=0xAA36
            | 0xAA43
            | 0xAA4C..=0xAA4D
            | 0xAA7B..=0xAA7D
            | 0xAAB0
            | 0xAAB2..=0xAAB4
            | 0xAAB7..=0xAAB8
            | 0xAABE..=0xAABF
            | 0xAAC1
            | 0xAAEB..=0xAAEF
            | 0xAAF5..=0xAAF6
            | 0xABE3..=0xABEA
            | 0xABEC..=0xABED
            | 0xFB1E
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
    )
}

/// Whether `c` continues the preceding cluster.
fn is_cluster_extend(c: char) -> bool {
    c == '\u{200D}'
        || matches!(c, '\u{FE0E}' | '\u{FE0F}')
        || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
        || is_combining_mark(c)
}

/// Whether `c` is a virama (it joins the next consonant into the same cluster).
fn is_virama(c: char) -> bool {
    matches!(
        c,
        '\u{094D}'
            | '\u{09CD}'
            | '\u{0A4D}'
            | '\u{0ACD}'
            | '\u{0B4D}'
            | '\u{0BCD}'
            | '\u{0C4D}'
            | '\u{0CCD}'
            | '\u{0D4D}'
            | '\u{0DCA}'
            | '\u{0E3A}'
            | '\u{0F84}'
            | '\u{1039}'
            | '\u{103A}'
            | '\u{1714}'
            | '\u{1734}'
            | '\u{17D2}'
            | '\u{1A60}'
            | '\u{1B44}'
            | '\u{1BAA}'
            | '\u{1BAB}'
            | '\u{A8C4}'
            | '\u{A953}'
            | '\u{A9C0}'
            | '\u{AAF6}'
            | '\u{ABED}'
    )
}

/// Whether `c` is a regional indicator (a flag is a pair of these).
fn is_regional_indicator(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// Whether cutting before `chars[index]` is safe for a grapheme cluster.
fn is_cluster_boundary(chars: &[char], index: usize) -> bool {
    if index == 0 || index >= chars.len() {
        return true;
    }
    let previous = chars[index - 1];
    let next = chars[index];
    if is_cluster_extend(next) || previous == '\u{200D}' || is_virama(previous) {
        return false;
    }
    if is_regional_indicator(previous) && is_regional_indicator(next) {
        // A flag is an even-numbered pair; an odd run before the cut means the
        // cut falls between the two halves of one flag.
        let mut run = 0;
        let mut at = index;
        while at > 0 && is_regional_indicator(chars[at - 1]) {
            run += 1;
            at -= 1;
        }
        if run % 2 == 1 {
            return false;
        }
    }
    true
}

/// Measured width of one text run with the row's font.
fn text_width(ui: &egui::Ui, text: &str, font: &egui::FontId, color: egui::Color32) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color)
        .size()
        .x
}

/// Height to keep below the recent list for the Open button and its 16 pt gap,
/// derived from the actual button style instead of a fixed pixel band.
fn open_button_band(ui: &egui::Ui) -> f32 {
    let text = ui.text_style_height(&egui::TextStyle::Button);
    let padding = ui.spacing().button_padding.y * 2.0;
    let button = (text + padding).max(ui.spacing().interact_size.y);
    button + 16.0 + ui.spacing().item_spacing.y
}

/// Shorten `title` to `max_width`, appending a real ellipsis when it does not
/// fit. Widths are measured with the same font the row paints, and the cut is
/// never placed inside a grapheme cluster.
fn elide_recent_title(
    ui: &egui::Ui,
    title: &str,
    font: &egui::FontId,
    color: egui::Color32,
    max_width: f32,
) -> String {
    let measure = |text: &str| text_width(ui, text, font, color);
    if measure(title) <= max_width {
        return title.to_owned();
    }
    // Prefix width grows monotonically, so binary-search the longest prefix
    // that leaves room for the ellipsis.
    let chars: Vec<char> = title.chars().collect();
    let (mut low, mut high) = (0usize, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate = chars[..mid].iter().collect::<String>() + "\u{2026}";
        if measure(&candidate) <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    while low > 0 && !is_cluster_boundary(&chars, low) {
        low -= 1;
    }
    chars[..low].iter().collect::<String>() + "\u{2026}"
}

impl PdfxiApp {
    /// Empty-document Home state: compact recent list when available, else CTA.
    ///
    /// Returns the scroll-area output when recents were rendered so widget tests
    /// can compare the content extent with the visible viewport. The
    /// "Open another PDF" action stays outside the scroll area.
    pub(crate) fn empty_home_ui(
        &mut self,
        ui: &mut egui::Ui,
        palette: Palette,
    ) -> Option<RecentScrollOutput> {
        // Resolve the profile root before any row paints. The OnceLock makes
        // this one filesystem resolution for the process; every later Home
        // frame is a cache hit and recent_row_ui never resolves it.
        let profile_root = profile_root();
        let recents: Vec<_> = if self.active_rail == crate::ui::RailItem::Home {
            self.library.recent().to_vec()
        } else {
            Vec::new()
        };
        if !recents.is_empty() {
            let missing = cached_missing(&recents, ui.input(|input| input.time));
            let output = ui
                .vertical_centered_justified(|ui| {
                    ui.add_space(24.0);
                    ui.label(
                        egui::RichText::new("Recent")
                            .size(18.0)
                            .strong()
                            .color(palette.text),
                    );
                    ui.add_space(8.0);
                    self.recent_list_ui(ui, palette, &recents, &missing, profile_root)
                })
                .inner;
            // BUG-075: "Open another PDF" used to inherit the justified layout
            // and paint as a full-width strip. A nested centred layout keeps the
            // shared primary button at its normal intrinsic size.
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                if ui
                    .add(primary_button(palette, "Open another PDF"))
                    .clicked()
                {
                    self.dispatch(AppCommand::OpenDialog, Some(ui.ctx()));
                }
            });
            return Some(output);
        }

        ui.vertical_centered(|ui| {
            ui.add_space(96.0);
            let (mark, _) = ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::hover());
            ui.painter().rect_filled(mark, 14.0, palette.accent);
            icon(
                ui.painter(),
                mark.shrink(15.0),
                Icon::File,
                egui::Color32::WHITE,
            );
            ui.add_space(16.0);
            ui.label(
                egui::RichText::new("Open a PDF to begin")
                    .size(20.0)
                    .strong()
                    .color(palette.text),
            );
            ui.add_space(14.0);
            if ui.add(primary_button(palette, "Open a PDF")).clicked() {
                self.dispatch(AppCommand::OpenDialog, Some(ui.ctx()));
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new("or drop a file here").color(palette.text_muted));
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Ctrl+O")
                    .monospace()
                    .color(palette.text_muted),
            );
        });
        None
    }

    /// Draw every persisted recent in a compact, scrollable responsive grid.
    fn recent_list_ui(
        &mut self,
        ui: &mut egui::Ui,
        palette: Palette,
        recents: &[RecentEntry],
        missing: &[bool],
        profile_root: Option<&Path>,
    ) -> RecentScrollOutput {
        debug_assert_eq!(missing.len(), recents.len());
        // Derive the grid from the width available before the scroll area so the
        // column count does not depend on the scroll area's own content width.
        let layout = RecentLayout::new(ui.available_width() - 24.0, recents.len());
        // BUG-075 reviewer follow-up: the list used to spend the whole remaining
        // height, which pushed the Open button below the window with twenty
        // recents. Keep a band free so the button is always visible; the list
        // scrolls inside the rest.
        let list_height = (ui.available_height() - open_button_band(ui)).max(ROW_HEIGHT);
        // Key the scroll state by the planned grid so a layout change starts
        // from the top instead of keeping an offset into a different shape.
        egui::ScrollArea::vertical()
            .max_height(list_height)
            .auto_shrink([false, true])
            .id_salt(("pdfxi-recent-grid", layout.rows, layout.columns))
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(12, 0))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(COLUMN_GAP, COLUMN_GAP);
                        for (row_index, row) in recents.chunks(layout.columns).enumerate() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(COLUMN_GAP, 0.0);
                                for (column, entry) in row.iter().enumerate() {
                                    let index = row_index * layout.columns + column;
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(layout.column_width, layout.row_height),
                                        egui::Layout::top_down(egui::Align::LEFT),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.y = 0.0;
                                            self.recent_row_ui(
                                                ui,
                                                palette,
                                                entry,
                                                missing[index],
                                                profile_root,
                                            );
                                        },
                                    );
                                }
                            });
                        }
                    });
            })
    }

    /// Draw one transparent, full-width recent row.
    ///
    /// The row is a frameless interactive rect: no fill, no border, no tile.
    /// Hover paints only a subtle surface wash; keyboard focus paints a 2px
    /// ring; a 0.5px rule closes the row. Missing entries keep the same shape
    /// with muted text and an AccessKit-disabled node, never a disabled box.
    fn recent_row_ui(
        &mut self,
        ui: &mut egui::Ui,
        palette: Palette,
        entry: &RecentEntry,
        missing: bool,
        profile_root: Option<&Path>,
    ) {
        let title = if missing {
            format!("{}{MISSING_SUFFIX}", entry.title)
        } else {
            entry.title.clone()
        };
        let folder = recent_folder_label_with_root(&entry.path, profile_root);
        let date = recent_day(&entry.last_opened);
        let location = recent_meta_line(&folder, entry.last_page);

        let row_width = ui.available_width();
        let sense = if missing {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        };
        let (rect, response) = ui.allocate_exact_size(egui::vec2(row_width, ROW_HEIGHT), sense);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, !missing, title.clone())
        });

        if !missing && response.hovered() {
            ui.painter()
                .rect_filled(rect, 6.0_f32, palette.surface_hover);
        }
        ui.painter().hline(
            rect.x_range(),
            rect.max.y - 0.5,
            egui::Stroke::new(0.5_f32, palette.border),
        );

        let mut title_font = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Button)
            .cloned()
            .unwrap_or_else(|| egui::FontId::new(13.0, egui::FontFamily::Proportional));
        title_font.size = 13.0;
        let mut meta_font = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Body)
            .cloned()
            .unwrap_or_else(|| egui::FontId::new(11.0, egui::FontFamily::Proportional));
        meta_font.size = 11.0;
        let meta_size = meta_font.size;

        let left = rect.min.x + 12.0;
        let right = rect.max.x - 12.0;
        let clip =
            egui::Rect::from_min_max(egui::pos2(left, rect.min.y), egui::pos2(right, rect.max.y));
        let painter = ui.painter().with_clip_rect(clip);
        let title_color = if missing {
            palette.text_muted
        } else {
            palette.text
        };
        // BUG-075 reviewer follow-up: reserve the day's measured width plus a
        // gap, and elide the title into what is left, so a long title can never
        // paint underneath the day.
        let day_width = ui
            .painter()
            .layout_no_wrap(date.clone(), meta_font.clone(), palette.text_muted)
            .size()
            .x;
        let title_max = (right - day_width - DAY_GAP - left).max(0.0);
        // A missing file keeps its "(missing)" cue: elide only the title part,
        // then append the suffix after it.
        let painted_title = if missing {
            let suffix_width = text_width(ui, MISSING_SUFFIX, &title_font, title_color);
            let mut elided = elide_recent_title(
                ui,
                &entry.title,
                &title_font,
                title_color,
                (title_max - suffix_width).max(0.0),
            );
            elided.push_str(MISSING_SUFFIX);
            elided
        } else {
            elide_recent_title(ui, &title, &title_font, title_color, title_max)
        };
        painter.text(
            egui::pos2(left, rect.min.y + 5.0),
            egui::Align2::LEFT_TOP,
            &painted_title,
            title_font,
            title_color,
        );
        painter.text(
            egui::pos2(right, rect.min.y + 6.0),
            egui::Align2::RIGHT_TOP,
            &date,
            meta_font.clone(),
            palette.text_muted,
        );
        painter.text(
            egui::pos2(left, rect.min.y + 24.0),
            egui::Align2::LEFT_TOP,
            &location,
            meta_font,
            palette.text_muted,
        );

        // Expose the painted metadata line (folder and last page) as its own
        // accessible label. `Ui::interact` registers a hover-sense widget for
        // this rect without touching the layout cursor, so row height, spacing
        // and the list extent are unchanged and the row's Button keeps its
        // title-only name.
        let metadata_rect = egui::Rect::from_min_max(
            egui::pos2(left, rect.min.y + 24.0),
            egui::pos2(right, rect.min.y + 24.0 + meta_size),
        );
        ui.interact(
            metadata_rect,
            response.id.with("recent-metadata"),
            egui::Sense::hover(),
        )
        .widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, !missing, location.clone())
        });

        // BUG-075: the day is painted once, at the right edge. Expose that one
        // painted day to screen readers instead of repeating it in the metadata
        // line, so a row shows and announces its day exactly once.
        let day_rect = egui::Rect::from_min_max(
            egui::pos2((right - day_width).max(left), rect.min.y + 6.0),
            egui::pos2(right, rect.min.y + 6.0 + meta_size),
        );
        ui.interact(
            day_rect,
            response.id.with("recent-day"),
            egui::Sense::hover(),
        )
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, !missing, date.clone()));

        if response.clicked() {
            self.dispatch(
                AppCommand::OpenPath(entry.path.to_string_lossy().into_owned()),
                Some(ui.ctx()),
            );
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                6.0_f32,
                egui::Stroke::new(2.0_f32, palette.accent),
                egui::StrokeKind::Outside,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    fn fixture(relative: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
    }

    /// A scratch folder owned by one test.
    ///
    /// Tests run in parallel, so a single `target/tmp/...` folder made several
    /// tests copy fixture files onto the same paths; on Windows that is a
    /// sharing violation (BUG-075 follow-up). The directory name includes the
    /// process id, a process-wide counter and a test tag, so two tests in two
    /// processes can never collide. `Drop` removes only the files this test
    /// copied, then the now-empty directory; it never removes a shared path
    /// recursively.
    struct ScratchDir {
        root: PathBuf,
        path: PathBuf,
        files: Vec<PathBuf>,
    }

    impl ScratchDir {
        fn new(tag: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let root = fixture("../../target/tmp/home-tests")
                .join(format!("{}-{unique}-{tag}", std::process::id()));
            // The leaf is stable ("fixtures"), so evidence pictures can be
            // compared across runs; the unique parent still isolates tests.
            let path = root.join("fixtures");
            std::fs::create_dir_all(&path).expect("create the scratch fixture folder");
            Self {
                root,
                path,
                files: Vec::new(),
            }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        /// Copy the shared minimal fixture into this test's own folder.
        fn copy_fixture(&mut self, name: &str) -> PathBuf {
            let target = self.path.join(name);
            std::fs::copy(fixture("../../fixtures/minimal.pdf"), &target)
                .expect("copy the fixture PDF");
            self.files.push(target.clone());
            target
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            for file in &self.files {
                let _ = std::fs::remove_file(file);
            }
            let _ = std::fs::remove_dir(&self.path);
            let _ = std::fs::remove_dir(&self.root);
        }
    }

    /// Seed `count` real files so entries are enabled and their titles match
    /// exactly (missing entries append " (missing)" to the button label).
    fn seed_recents(dir: &mut ScratchDir, app: &mut PdfxiApp, count: usize) -> Vec<String> {
        let mut titles = Vec::new();
        for index in (0..count).rev() {
            let title = format!("Document {index:02}");
            let path = dir.copy_fixture(&format!("doc-{index:02}.pdf"));
            app.library.record_open(&path, &title, 1);
            titles.push(title);
        }
        titles.reverse();
        app.active_rail = crate::ui::RailItem::Home;
        titles
    }

    /// Render the real Home surface in a harness of the requested size.
    fn harness_at(app: PdfxiApp, size: egui::Vec2) -> Harness<'static, PdfxiApp> {
        Harness::builder().with_size(size).build_state(
            |ctx, app| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let palette = Palette::for_mode(app.theme);
                    let _ = app.empty_home_ui(ui, palette);
                });
            },
            app,
        )
    }

    /// Render the whole shell frame at one size, scale and theme.
    ///
    /// Unlike [`harness_at`] this draws the rail and side panel too, so a test
    /// can prove that Home does not draw an empty side panel and that the
    /// content is centred in the freed width.
    fn frame_harness(
        app: PdfxiApp,
        size: egui::Vec2,
        scale: f32,
        theme: crate::settings::ThemePreference,
    ) -> Harness<'static, PdfxiApp> {
        let mut app = app;
        app.set_theme_for_picture(theme);
        Harness::builder()
            .with_size(size)
            .with_pixels_per_point(scale)
            .build_state(|ctx, app| app.frame_ui(ctx), app)
    }

    #[test]
    fn recent_layout_is_compact_at_three_widths() {
        let wide = RecentLayout::new(1200.0, 20);
        assert_eq!(wide.columns, 3);
        assert_eq!(wide.rows, 7);
        assert!(wide.row_height <= 48.0);

        let medium = RecentLayout::new(700.0, 20);
        assert_eq!(medium.columns, 2);
        assert_eq!(medium.rows, 10);

        let narrow = RecentLayout::new(360.0, 20);
        assert_eq!(narrow.columns, 1);
        assert_eq!(narrow.rows, 20);

        assert_eq!(RecentLayout::new(1200.0, 0).rows, 0);
    }

    #[test]
    fn all_twenty_recent_entries_render_and_the_last_is_reachable() {
        let mut app = PdfxiApp::new();
        let mut dir = ScratchDir::new("twenty");
        let titles = seed_recents(&mut dir, &mut app, 20);
        assert_eq!(app.library.recent().len(), 20);

        // Capture the scroll-area viewport and scroll offset from the real
        // ScrollAreaOutput on every frame. These are UI-point coordinates, the
        // same space as Node::rect() from the AccessKit tree.
        #[derive(Debug, Clone, Copy)]
        struct Viewport {
            content_size: egui::Vec2,
            inner_rect: egui::Rect,
            offset_y: f32,
        }
        let viewport = Rc::new(RefCell::new(None));
        let viewport_for_ui = Rc::clone(&viewport);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 300.0))
            .build_state(
                move |ctx, app| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let palette = Palette::for_mode(app.theme);
                        let output = app.empty_home_ui(ui, palette);
                        *viewport_for_ui.borrow_mut() = output.map(|out| Viewport {
                            content_size: out.content_size,
                            inner_rect: out.inner_rect,
                            offset_y: out.state.offset.y,
                        });
                    });
                },
                app,
            );
        harness.run();

        let before = (*viewport.borrow()).expect("the recent list rendered");
        assert!(
            before.content_size.y > before.inner_rect.height(),
            "content {:?} must exceed the viewport {:?}",
            before.content_size,
            before.inner_rect
        );

        let last = &titles[19];
        // The last row is a real AccessKit node even while off-screen, so its
        // bounding box can be measured before and after the scroll.
        let rect_before = harness.get_by_label(last).rect();
        assert!(
            rect_before.center().y > before.inner_rect.max.y,
            "the 20th row {rect_before:?} must start below the viewport bottom \
             {:?} before scrolling",
            before.inner_rect
        );

        harness.get_by_label(last).scroll_to_me();
        harness.run();

        let after = (*viewport.borrow()).expect("the recent list rendered again");
        let rect_after = harness.get_by_label(last).rect();
        assert!(
            rect_after.center().y <= after.inner_rect.max.y
                && rect_after.center().y >= after.inner_rect.min.y,
            "the 20th row {rect_after:?} must be inside the viewport {:?} after scrolling",
            after.inner_rect
        );
        // Two independent proofs that scrolling actually happened: the row
        // moved up in screen coordinates, and the ScrollArea's own offset
        // advanced. `scroll_to_me` sends a ScrollIntoView action rather than
        // returning an offset, so both are read back after the frame runs.
        assert!(
            rect_after.center().y < rect_before.center().y,
            "the 20th row must move up: before {:?}, after {:?}",
            rect_before.center(),
            rect_after.center()
        );
        assert!(
            after.offset_y > before.offset_y,
            "the ScrollArea offset must advance: before {}, after {}",
            before.offset_y,
            after.offset_y
        );
    }

    #[test]
    fn missing_recent_row_is_disabled_and_labelled() {
        let mut app = PdfxiApp::new();
        let dir = ScratchDir::new("missing-row");
        app.active_rail = crate::ui::RailItem::Home;
        app.library
            .record_open(&dir.path().join("not-on-disk.pdf"), "Gone", 3);

        let mut harness = harness_at(app, egui::vec2(1000.0, 300.0));
        harness.run();

        let row = harness.get_by_label("Gone (missing)");
        assert!(row.accesskit_node().is_disabled());
    }

    #[test]
    fn recent_row_click_opens_the_fixture_and_reports_a_status() {
        let mut app = PdfxiApp::new();
        app.active_rail = crate::ui::RailItem::Home;
        let path = fixture("../../fixtures/minimal.pdf");
        app.library.record_open(&path, "minimal", 1);

        let mut harness = harness_at(app, egui::vec2(1000.0, 300.0));
        harness.run();
        harness.get_by_label("minimal").click();
        harness.run();

        assert_eq!(harness.state().state().tab_count(), 1);
        assert!(
            harness.state().status().contains("Opened"),
            "status after the click: {}",
            harness.state().status()
        );
    }

    #[test]
    fn recent_rows_expose_their_metadata_to_accessibility() {
        let mut app = PdfxiApp::new();
        app.active_rail = crate::ui::RailItem::Home;

        // Two real files under this test's own neutral folder, so both rows are
        // enabled and the painted folder name comes from the path, not an
        // absolute user path. A shared fixed folder would race other tests.
        let mut dir = ScratchDir::new("a11y");
        for (file, title, page) in [("alpha.pdf", "Alpha", 1), ("beta.pdf", "Beta", 3)] {
            let path = dir.copy_fixture(file);
            app.library.record_open(&path, title, page);
        }
        let folder = dir
            .path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .expect("the scratch folder has a name");

        // Build the exact strings the production code paints for each row.
        // BUG-075: the metadata line carries the folder and last page, never the
        // day; the day has its own label at the right edge.
        let metadata: Vec<String> = app
            .library
            .recent()
            .iter()
            .map(|entry| {
                if entry.last_page > 1 {
                    format!("{folder}  p{}", entry.last_page)
                } else {
                    folder.clone()
                }
            })
            .collect();
        assert_eq!(metadata.len(), 2);

        // Render the real Home surface and inspect its AccessKit tree.
        let mut harness = harness_at(app, egui::vec2(1000.0, 300.0));
        harness.run();

        for text in &metadata {
            let node = harness.get_by_role_and_label(egui::accesskit::Role::Label, text.as_str());
            assert_eq!(node.accesskit_node().role(), egui::accesskit::Role::Label);
        }

        // The row Buttons remain named by their titles only.
        for title in ["Alpha", "Beta"] {
            let button = harness.get_by_role_and_label(egui::accesskit::Role::Button, title);
            assert_eq!(button.accesskit_node().label().as_deref(), Some(title));
        }
        for text in &metadata {
            assert!(
                harness
                    .query_by_role_and_label(egui::accesskit::Role::Button, text.as_str())
                    .is_none(),
                "the row Button label must stay title-only, found metadata: {text}"
            );
        }
    }

    // -----------------------------------------------------------------------
    // BUG-075 / T-0505: one day, a normal Open button, no empty Home panel.
    // -----------------------------------------------------------------------

    /// The ten-character day shown for a recent entry.
    fn day(entry: &crate::ui::library::RecentEntry) -> String {
        entry.last_opened.chars().take(10).collect()
    }

    /// The folder label the production row prints for this entry.
    fn folder(entry: &crate::ui::library::RecentEntry) -> String {
        recent_folder_label_with_root(&entry.path, profile_root())
    }

    /// BUG-075: a recent row painted the day twice, at the right edge and again
    /// in the metadata line. The day must appear once as its own accessible
    /// label, and the metadata line must carry only the folder (and last page).
    #[test]
    fn a_recent_row_shows_its_day_once() {
        let mut app = PdfxiApp::new();
        let mut dir = ScratchDir::new("day-once");
        let titles = seed_recents(&mut dir, &mut app, 3);
        let entry = app.library.recent()[0].clone();
        let date = day(&entry);
        let folder = folder(&entry);
        assert!(!date.is_empty(), "the fixture recent has a recorded day");

        let mut harness = frame_harness(
            app,
            egui::vec2(1280.0, 800.0),
            1.0,
            crate::settings::ThemePreference::Light,
        );
        harness.run_steps(3);

        // One exact day label per row (the right-aligned day, exposed to
        // screen readers). Before the fix no label carried the bare day.
        let dates: Vec<_> = harness
            .query_all_by(|node| {
                node.role() == egui::accesskit::Role::Label
                    && node.value().as_deref() == Some(date.as_str())
            })
            .collect();
        assert_eq!(
            dates.len(),
            titles.len(),
            "every recent row must expose its day exactly once, found {} for {date}",
            dates.len()
        );

        // No other label (in particular the metadata line) repeats the day.
        let containing: Vec<_> = harness
            .query_all_by(|node| {
                node.role() == egui::accesskit::Role::Label
                    && node
                        .value()
                        .as_deref()
                        .is_some_and(|value| value.contains(date.as_str()))
            })
            .collect();
        assert_eq!(
            containing.len(),
            titles.len(),
            "the day {date} must appear in exactly one label per row, found {}",
            containing.len()
        );

        let metadata: Vec<String> = harness
            .query_all_by(|node| {
                node.role() == egui::accesskit::Role::Label
                    && node
                        .value()
                        .as_deref()
                        .is_some_and(|value| value.contains(folder.as_str()))
            })
            .filter_map(|node| node.accesskit_node().value())
            .collect();
        assert!(
            !metadata.is_empty(),
            "the folder {folder} must be exposed in the row metadata"
        );
        for line in metadata {
            assert!(
                !line.contains(&date),
                "the metadata line must not repeat the day: {line}"
            );
        }
    }

    /// Every text run painted in the last frame, with its galley rectangle in
    /// UI points. Tests use this instead of AccessKit rects when they need the
    /// painted extent of a string (BUG-075 long-title overflow).
    fn painted_texts(harness: &Harness<'_, PdfxiApp>) -> Vec<(String, egui::Rect)> {
        harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.job.text.clone(),
                    egui::Rect::from_min_size(text.pos, text.galley.size()),
                )),
                _ => None,
            })
            .collect()
    }

    /// BUG-075: "Open another PDF" was a full-width justified strip. It must be
    /// a normal-width button on the canvas axis, painted in the primary style.
    #[test]
    fn the_open_control_is_a_normal_centered_button_in_the_primary_style() {
        use crate::design::{ButtonKind, Palette};

        let mut app = PdfxiApp::new();
        let mut dir = ScratchDir::new("open-button");
        seed_recents(&mut dir, &mut app, 3);

        // Draw the same state once through the software rasterizer, so the
        // button's painted fill can be compared with the palette's main token.
        let mut pixel_app = PdfxiApp::new();
        seed_recents(&mut dir, &mut pixel_app, 3);
        pixel_app.set_theme_for_picture(crate::settings::ThemePreference::Light);
        let frame = super::super::shots::draw_with(
            &mut pixel_app,
            egui::vec2(1280.0, 800.0),
            None,
            &mut |app, ctx| app.frame_ui(ctx),
        );

        let mut harness = frame_harness(
            app,
            egui::vec2(1280.0, 800.0),
            1.5,
            crate::settings::ThemePreference::Light,
        );
        harness.run_steps(3);

        let px = harness.ctx.pixels_per_point();
        let button =
            harness.get_by_role_and_label(egui::accesskit::Role::Button, "Open another PDF");
        let rect = button.rect();
        let width = rect.width() / px;
        let height = rect.height() / px;
        let center = rect.center().x / px;
        let canvas_center = harness.ctx.available_rect().center().x;
        assert!(
            width <= 320.0,
            "Open another PDF must be a normal button, not a full-width strip: {width} pt wide"
        );
        assert!(
            height >= 24.0,
            "Open another PDF must keep a normal button height: {height} pt"
        );
        assert!(
            (center - canvas_center).abs() <= 4.0,
            "Open another PDF must sit on the canvas axis {canvas_center} pt, its centre is \
             {center} pt"
        );

        // Sample an interior pixel clear of the centred text and compare it with
        // the palette's Main fill token.
        let palette = Palette::for_mode(crate::design::ThemeMode::Light);
        let main = palette.button_style(ButtonKind::Main).idle.fill;
        let normal = palette.button_style(ButtonKind::Normal).idle.fill;
        let sample = super::super::shots::pixel(
            &frame,
            (rect.left() + 6.0 * px) as usize,
            rect.center().y as usize,
        );
        assert_eq!(
            sample, main,
            "the Open control must paint the shared primary fill {main:?}, got {sample:?}"
        );
        assert_ne!(
            sample, normal,
            "the Open control must not paint the normal button fill"
        );
    }

    /// BUG-075 reviewer follow-up: a long title must stop before the day, while
    /// the row keeps the full title as its accessible name and stays clickable.
    #[test]
    fn a_long_recent_title_ends_before_the_day() {
        use crate::settings::ThemePreference;

        for theme in [ThemePreference::Light, ThemePreference::Dark] {
            for (width, height) in [(800.0, 600.0), (1280.0, 800.0)] {
                let mut app = PdfxiApp::new();
                let mut dir = ScratchDir::new("long-title");
                let path = dir.copy_fixture("long-title.pdf");
                app.library.record_open(&path, LONG_TITLE, 1);
                app.active_rail = crate::ui::RailItem::Home;
                let date = recent_day(&app.library.recent()[0].last_opened);

                let mut harness = frame_harness(app, egui::vec2(width, height), 1.0, theme);
                harness.run_steps(3);

                let texts = painted_texts(&harness);
                let (painted, title_rect) = texts
                    .iter()
                    .find(|(text, _)| text.starts_with("Quarterly report"))
                    .map(|(text, rect)| (text.clone(), *rect))
                    .unwrap_or_else(|| panic!("{width}x{height} {theme:?}: no painted title"));
                let day_rect = texts
                    .iter()
                    .find(|(text, _)| text == &date)
                    .map(|(_, rect)| *rect)
                    .unwrap_or_else(|| panic!("{width}x{height} {theme:?}: no painted day"));
                assert!(
                    painted.ends_with('\u{2026}'),
                    "{width}x{height} {theme:?}: the long title must be elided with an ellipsis, \
                     got {painted:?}"
                );
                assert!(
                    painted.chars().count() < LONG_TITLE.chars().count(),
                    "{width}x{height} {theme:?}: the elided title must be shorter than the full one"
                );
                assert!(
                    title_rect.right() < day_rect.left(),
                    "{width}x{height} {theme:?}: the title {title_rect:?} must end before the day \
                     {day_rect:?}"
                );

                // The full title stays the accessible name and the whole row is
                // still a clickable Button.
                let button =
                    harness.get_by_role_and_label(egui::accesskit::Role::Button, LONG_TITLE);
                assert_eq!(
                    button.accesskit_node().label().as_deref(),
                    Some(LONG_TITLE),
                    "the accessible name must be the full title"
                );
                button.click();
                harness.run_steps(2);
                assert_eq!(
                    harness.state().state().tab_count(),
                    1,
                    "{width}x{height} {theme:?}: clicking the elided row must open the document"
                );
            }
        }
    }

    /// BUG-075 reviewer follow-up: with twenty recents at 800x600 the list takes
    /// the height, so the Open button must still be visible (reserved band).
    #[test]
    fn twenty_recents_keep_the_open_button_visible_at_800x600() {
        use crate::settings::ThemePreference;

        for theme in [ThemePreference::Light, ThemePreference::Dark] {
            let mut app = PdfxiApp::new();
            let mut dir = ScratchDir::new("twenty-open");
            let titles = seed_recents(&mut dir, &mut app, 20);
            let mut harness = frame_harness(app, egui::vec2(800.0, 600.0), 1.0, theme);
            harness.run_steps(3);

            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
            let button =
                harness.get_by_role_and_label(egui::accesskit::Role::Button, "Open another PDF");
            assert!(
                screen.contains_rect(button.rect()),
                "{theme:?}: Open another PDF {:?} must stay visible in {screen:?}",
                button.rect()
            );
            let first = harness.get_by_role_and_label(egui::accesskit::Role::Button, &titles[0]);
            assert!(
                screen.contains_rect(first.rect()),
                "{theme:?}: the first recent {:?} must stay visible",
                first.rect()
            );
        }
    }

    /// BUG-075 reviewer follow-up: one recent still paints its row, its day and
    /// the Open button inside an 800x600 window.
    #[test]
    fn a_single_recent_keeps_its_row_and_open_button_visible() {
        let mut app = PdfxiApp::new();
        let mut dir = ScratchDir::new("single-recent");
        let titles = seed_recents(&mut dir, &mut app, 1);
        let mut harness = frame_harness(
            app,
            egui::vec2(800.0, 600.0),
            1.0,
            crate::settings::ThemePreference::Light,
        );
        harness.run_steps(3);

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let row = harness.get_by_role_and_label(egui::accesskit::Role::Button, &titles[0]);
        let button =
            harness.get_by_role_and_label(egui::accesskit::Role::Button, "Open another PDF");
        assert!(
            screen.contains_rect(row.rect()),
            "the single row must be visible"
        );
        assert!(
            screen.contains_rect(button.rect()),
            "the Open button must be visible with one recent"
        );
    }

    /// BUG-075 reviewer follow-up: a Unicode and right-to-left title paints
    /// without running into the day and keeps its full accessible name.
    #[test]
    fn a_unicode_and_rtl_recent_title_is_not_clipped() {
        use crate::settings::ThemePreference;

        let title = "\u{05d3}\u{05d5}\u{05d7} \u{05db}\u{05e1}\u{05e4}\u{05d9} \
                     \u{05e9}\u{05e0}\u{05ea}\u{05d9} 2026 \u{2014} \u{6771}\u{4eac}\u{652f}\u{5e97} \
                     \u{2014} \u{062a}\u{0642}\u{0631}\u{064a}\u{0631}";
        for theme in [ThemePreference::Light, ThemePreference::Dark] {
            let mut app = PdfxiApp::new();
            let mut dir = ScratchDir::new("unicode-title");
            let path = dir.copy_fixture("unicode.pdf");
            app.library.record_open(&path, title, 1);
            app.active_rail = crate::ui::RailItem::Home;
            let date = recent_day(&app.library.recent()[0].last_opened);

            let mut harness = frame_harness(app, egui::vec2(800.0, 600.0), 1.0, theme);
            harness.run_steps(3);

            let texts = painted_texts(&harness);
            let (_, title_rect) = texts
                .iter()
                .find(|(text, _)| text.starts_with("\u{05d3}\u{05d5}\u{05d7}"))
                .map(|(text, rect)| (text.clone(), *rect))
                .unwrap_or_else(|| panic!("{theme:?}: no painted Unicode title"));
            let day_rect = texts
                .iter()
                .find(|(text, _)| text == &date)
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("{theme:?}: no painted day"));
            assert!(
                title_rect.right() < day_rect.left(),
                "{theme:?}: the Unicode title {title_rect:?} must end before the day {day_rect:?}"
            );
            let button = harness.get_by_role_and_label(egui::accesskit::Role::Button, title);
            assert_eq!(
                button.accesskit_node().label().as_deref(),
                Some(title),
                "the Unicode title must keep its full accessible name"
            );
        }
    }

    /// BUG-075 reviewer follow-up: no Home label may leak a full path, a drive
    /// letter or the user's home directory.
    #[test]
    fn no_home_label_contains_a_full_path_or_drive_letter() {
        let mut app = PdfxiApp::new();
        let mut dir = ScratchDir::new("no-paths");
        seed_recents(&mut dir, &mut app, 3);
        let mut harness = frame_harness(
            app,
            egui::vec2(1280.0, 800.0),
            1.0,
            crate::settings::ThemePreference::Light,
        );
        harness.run_steps(3);

        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(|value| value.to_string_lossy().into_owned());
        for node in harness.query_all_by(|_| true) {
            let text = if node.accesskit_node().role() == egui::accesskit::Role::Label {
                node.accesskit_node().value()
            } else {
                node.accesskit_node().label()
            };
            let Some(text) = text else {
                continue;
            };
            for leak in ["C:\\", "D:\\", "\\\\?\\", "Users\\", "/Users/", "/home/"] {
                assert!(
                    !text.contains(leak),
                    "a Home label leaks {leak:?}: {text:?}"
                );
            }
            if let Some(home) = &home {
                assert!(
                    !text.contains(home),
                    "a Home label leaks the home directory: {text:?}"
                );
            }
        }
    }

    /// BUG-075 reviewer follow-up: a file opened directly in the profile root
    /// shows the neutral "Documents" folder instead of the account name.
    #[test]
    fn a_file_opened_in_the_profile_root_shows_the_neutral_documents_label() {
        let Some(home) = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
        else {
            return;
        };
        let user = home
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut app = PdfxiApp::new();
        let path = home.join("t0505-profile-root-never-created.pdf");
        app.library.record_open(&path, "Profile root file", 1);
        app.active_rail = crate::ui::RailItem::Home;

        let mut harness = frame_harness(
            app,
            egui::vec2(1280.0, 800.0),
            1.0,
            crate::settings::ThemePreference::Light,
        );
        harness.run_steps(2);

        harness.get_by_role_and_label(egui::accesskit::Role::Label, "Documents");
        if !user.is_empty() {
            let leaked = harness
                .query_all_by(|node| {
                    let text = if node.role() == egui::accesskit::Role::Label {
                        node.value()
                    } else {
                        node.label()
                    };
                    text.as_deref()
                        .is_some_and(|text| text.contains(user.as_str()))
                })
                .count();
            assert_eq!(
                leaked, 0,
                "the account name {user:?} must not appear on Home"
            );
        }
    }

    /// BUG-075 round 3: the row repaint must not touch the filesystem. The old
    /// code canonicalized the parent and HOME twice per row per frame; the cache
    /// must resolve it at most once for the whole process.
    #[test]
    fn the_home_frame_path_does_no_filesystem_work() {
        reset_home_cache();
        let mut app = PdfxiApp::new();
        let mut dir = ScratchDir::new("no-fs-frame");
        seed_recents(&mut dir, &mut app, 20);
        let mut harness = frame_harness(
            app,
            egui::vec2(1280.0, 800.0),
            1.0,
            crate::settings::ThemePreference::Light,
        );
        harness.input_mut().time = Some(50.0);
        harness.run_steps(3);

        let stats = missing_stat_count();
        let roots = profile_resolution_count();
        harness.input_mut().time = Some(50.5);
        harness.run_steps(200);
        assert_eq!(
            missing_stat_count(),
            stats,
            "repainting 20 rows must not stat the recent files"
        );
        assert_eq!(
            profile_resolution_count(),
            roots,
            "repainting 20 rows must not resolve the profile root again"
        );
    }

    /// BUG-075 round 4: the cached missing state is refreshed at most once per
    /// two seconds of frame time, so a file that disappears is picked up.
    #[test]
    fn the_missing_state_refreshes_on_a_slow_ttl() {
        reset_home_cache();
        let mut app = PdfxiApp::new();
        let mut dir = ScratchDir::new("missing-ttl");
        let path = dir.copy_fixture("ttl.pdf");
        app.library.record_open(&path, "TTL file", 1);
        app.active_rail = crate::ui::RailItem::Home;

        let mut harness = frame_harness(
            app,
            egui::vec2(800.0, 600.0),
            1.0,
            crate::settings::ThemePreference::Light,
        );
        harness.input_mut().time = Some(10.0);
        harness.run_steps(2);
        harness.get_by_role_and_label(egui::accesskit::Role::Button, "TTL file");

        std::fs::remove_file(&path).expect("remove the fixture");
        harness.input_mut().time = Some(11.0);
        harness.run_steps(2);
        assert!(
            harness.query_by_label("TTL file").is_some(),
            "within the 2 s TTL the cached available state stays"
        );

        harness.input_mut().time = Some(12.1);
        harness.run_steps(2);
        let row = harness.get_by_label("TTL file (missing)");
        assert!(
            row.accesskit_node().is_disabled(),
            "after the TTL the refresh marks the row missing"
        );
    }

    /// BUG-075 round 3: a generous debug-build bound for 20 rows x 200 frames.
    /// The old per-row canonicalize path measured about 4.3 ms per frame.
    #[test]
    fn twenty_rows_two_hundred_frames_stay_fast() {
        let mut app = PdfxiApp::new();
        let mut dir = ScratchDir::new("frame-timing");
        seed_recents(&mut dir, &mut app, 20);
        let mut harness = frame_harness(
            app,
            egui::vec2(1280.0, 800.0),
            1.0,
            crate::settings::ThemePreference::Light,
        );
        harness.run_steps(5);

        let start = std::time::Instant::now();
        harness.run_steps(200);
        let elapsed = start.elapsed();
        eprintln!("T-0505 timing: 20 rows x 200 frames = {elapsed:?}");
        assert!(
            elapsed < std::time::Duration::from_secs(8),
            "20 rows x 200 frames took {elapsed:?}, above the 8 s debug bound"
        );
    }

    /// BUG-075 round 3: elision must not split a grapheme cluster. These are the
    /// boundary decisions the binary search now respects.
    #[test]
    fn elision_never_cuts_a_grapheme_cluster() {
        let flag = ['A', 'A', '\u{1F1E9}', '\u{1F1EA}', 'B'];
        assert!(
            !is_cluster_boundary(&flag, 3),
            "a regional-indicator pair must not be cut between its two halves"
        );
        assert!(is_cluster_boundary(&flag, 2));
        assert!(is_cluster_boundary(&flag, 4));

        let family = [
            'A',
            '\u{1F468}',
            '\u{200D}',
            '\u{1F469}',
            '\u{200D}',
            '\u{1F467}',
            '\u{200D}',
            '\u{1F466}',
            'B',
        ];
        assert!(!is_cluster_boundary(&family, 2), "no cut before ZWJ");
        assert!(!is_cluster_boundary(&family, 3), "no cut after ZWJ");
        assert!(!is_cluster_boundary(&family, 4), "no cut inside the family");

        let deva = ['A', '\u{0915}', '\u{094D}', '\u{0937}', 'B'];
        assert!(!is_cluster_boundary(&deva, 2), "no cut before the virama");
        assert!(!is_cluster_boundary(&deva, 3), "no cut after the virama");
        assert!(is_cluster_boundary(&deva, 4));
    }

    /// BUG-075 round 3: the painted title itself keeps each cluster whole when
    /// the width falls inside it.
    #[test]
    fn elision_keeps_a_flag_family_and_devanagari_conjunct_whole() {
        let base = "M".repeat(30);
        let flag = "\u{1F1E9}\u{1F1EA}";
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
        let deva = "\u{0915}\u{094D}\u{0937}";
        let font = egui::FontId::proportional(13.0);
        let color = egui::Color32::WHITE;
        let mut painted: Vec<String> = Vec::new();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(500.0, 200.0))
            .build_ui(|ui| {
                let measure = |text: &str| {
                    ui.painter()
                        .layout_no_wrap(text.to_owned(), font.clone(), color)
                        .size()
                        .x
                };
                for (inside, cluster) in [
                    ("\u{1F1E9}", flag),
                    ("\u{1F468}", family),
                    ("\u{0915}\u{094D}", deva),
                ] {
                    let title = format!("{base}{cluster}{}", "Z".repeat(30));
                    let max = measure(&format!("{base}{inside}")) + 0.5;
                    painted.push(elide_recent_title(ui, &title, &font, color, max));
                }
            });
        harness.run();
        drop(harness);

        assert!(
            !painted[0].contains('\u{1F1E9}') || painted[0].contains(flag),
            "the flag must stay whole: {:?}",
            painted[0]
        );
        assert!(
            !painted[1].contains('\u{1F468}') || painted[1].contains(family),
            "the family emoji must stay whole: {:?}",
            painted[1]
        );
        assert!(
            !painted[2].contains('\u{0915}') || painted[2].contains(deva),
            "the Devanagari conjunct must stay whole: {:?}",
            painted[2]
        );
        for text in &painted {
            assert!(
                text.ends_with('\u{2026}'),
                "an elided title ends with an ellipsis: {text:?}"
            );
            assert!(
                !text.trim_end_matches('\u{2026}').ends_with('\u{200D}'),
                "no title may end with a joining ZWJ: {text:?}"
            );
        }
    }

    /// BUG-075 round 3: a long missing title keeps the "(missing)" cue after the
    /// elided title part.
    #[test]
    fn a_long_missing_title_keeps_its_missing_cue() {
        let long = format!("{} missing document", "M".repeat(120));
        let mut app = PdfxiApp::new();
        let dir = ScratchDir::new("missing-long");
        app.library
            .record_open(&dir.path().join("gone.pdf"), &long, 1);
        app.active_rail = crate::ui::RailItem::Home;
        let date = recent_day(&app.library.recent()[0].last_opened);

        let mut harness = frame_harness(
            app,
            egui::vec2(800.0, 600.0),
            1.0,
            crate::settings::ThemePreference::Light,
        );
        harness.run_steps(3);

        let texts = painted_texts(&harness);
        let (painted, title_rect) = texts
            .iter()
            .find(|(text, _)| text.starts_with("MMMM"))
            .map(|(text, rect)| (text.clone(), *rect))
            .unwrap_or_else(|| panic!("no painted missing title"));
        let day_rect = texts
            .iter()
            .find(|(text, _)| text == &date)
            .map(|(_, rect)| *rect)
            .unwrap_or_else(|| panic!("no painted day"));
        assert!(
            painted.ends_with("(missing)"),
            "the missing cue must survive elision: {painted:?}"
        );
        assert!(
            title_rect.right() < day_rect.left(),
            "the elided missing title {title_rect:?} must end before the day {day_rect:?}"
        );
        let full = format!("{long} (missing)");
        harness.get_by_role_and_label(egui::accesskit::Role::Button, &full);
    }

    /// BUG-075 round 3: roots use a drive-agnostic neutral label, and an
    /// unknown profile root never shows an account/folder name.
    #[test]
    fn roots_get_the_neutral_files_label_and_unknown_roots_never_leak() {
        assert_eq!(
            recent_folder_label_with_root(Path::new("relative\\a.pdf"), None),
            "Files",
            "a relative parent is unsure and must be neutral"
        );
        #[cfg(windows)]
        {
            let home = Path::new("C:\\Users\\alice");
            assert_eq!(
                recent_folder_label_with_root(Path::new("C:\\Users\\alice\\a.pdf"), Some(home)),
                "Documents"
            );
            assert_eq!(
                recent_folder_label_with_root(
                    Path::new("C:\\Users\\alice\\notes\\a.pdf"),
                    Some(home)
                ),
                "notes"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("C:\\Users\\alice\\a.pdf"), None),
                "Files",
                "without a known profile root, never guess the folder name"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("C:\\a.pdf"), Some(home)),
                "Files",
                "a drive root has no folder name"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new(r"\\server\share\a.pdf"), Some(home)),
                "Files",
                "a UNC root has no folder name"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new(r"\\?\C:\Users\alice\a.pdf"), Some(home)),
                "Documents",
                "a verbatim form of the profile root still matches"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("C:\\Users\\bob\\a.pdf"), Some(home)),
                "Files",
                "another account's home is neutral"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("C:\\users\\bob\\a.pdf"), Some(home)),
                "Files",
                "the Users folder name is matched case-insensitively"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("D:\\Users\\bob\\x\\a.pdf"), Some(home)),
                "x",
                "a folder below another account keeps its own name"
            );
        }
        #[cfg(unix)]
        {
            let home = Path::new("/Users/alice");
            assert_eq!(
                recent_folder_label_with_root(Path::new("/Users/alice/a.pdf"), Some(home)),
                "Documents"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("/Users/alice/notes/a.pdf"), Some(home)),
                "notes"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("/Users/alice/a.pdf"), None),
                "Files",
                "without a known profile root, never guess the folder name"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("/Users/bob/a.pdf"), Some(home)),
                "Files",
                "another account's home is neutral"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("/Users/bob/x/a.pdf"), Some(home)),
                "x",
                "a folder below another account keeps its own name"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("/home/bob/a.pdf"), Some(home)),
                "bob",
                "only a Users folder is special"
            );
            assert_eq!(
                recent_folder_label_with_root(Path::new("/a.pdf"), Some(home)),
                "Files",
                "a filesystem root has no folder name"
            );
        }
    }

    /// BUG-075 round 3: the picture fixtures use a stable leaf name, not the
    /// pid/counter tag, so evidence frames can be compared across runs.
    #[test]
    fn the_picture_scratch_leaf_is_stable() {
        let dir = ScratchDir::new("pictures");
        assert_eq!(
            dir.path().file_name().and_then(|name| name.to_str()),
            Some("fixtures")
        );
        let another = ScratchDir::new("other");
        assert_eq!(
            another.path().file_name().and_then(|name| name.to_str()),
            Some("fixtures")
        );
    }

    /// BUG-075 round 3: the reserved band is derived from the real button
    /// height and the 16-point gap.
    #[test]
    fn the_open_button_band_covers_the_real_button_and_gap() {
        let palette = Palette::for_mode(crate::design::ThemeMode::Light);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(400.0, 200.0))
            .build_ui(|ui| {
                let band = open_button_band(ui);
                let button = ui.add(primary_button(palette, "Open another PDF"));
                assert!(
                    band >= button.rect.height() + 16.0,
                    "band {band} must cover the {} pt button plus its 16 pt gap",
                    button.rect.height()
                );
            });
        harness.run();
    }

    /// BUG-075: with nothing open the Home rail panel held only a heading and a
    /// count. The panel must be hidden so the Home content uses the width.
    #[test]
    fn home_hides_the_empty_side_panel_and_uses_the_width() {
        let mut app = PdfxiApp::new();
        app.active_rail = crate::ui::RailItem::Home;
        let mut harness = frame_harness(
            app,
            egui::vec2(1280.0, 800.0),
            1.0,
            crate::settings::ThemePreference::Light,
        );
        harness.run_steps(3);

        // Only the rail entry may be called Home; the empty panel heading is
        // gone.
        let homes: Vec<_> = harness.query_all_by_label("Home").collect();
        assert_eq!(
            homes.len(),
            1,
            "Home must appear once (the rail entry), found {} nodes",
            homes.len()
        );
        assert!(
            harness
                .query_by_label("Recent files appear after you open documents")
                .is_none(),
            "the empty Home side panel must not be drawn"
        );

        // The centred call to action uses the freed width.
        let px = harness.ctx.pixels_per_point();
        let button = harness.get_by_role_and_label(egui::accesskit::Role::Button, "Open a PDF");
        let center = button.rect().center().x / px;
        let canvas_center = harness.ctx.available_rect().center().x;
        assert!(
            (center - canvas_center).abs() <= 4.0,
            "the Home call to action must sit on the canvas axis {canvas_center} pt without the \
             empty panel, its centre is {center} pt"
        );
    }

    /// BUG-075: at both reviewed sizes, all scales and both themes, every Home
    /// label and the Open control stay inside the window (no clipped text).
    #[test]
    fn home_text_is_not_clipped_at_documented_sizes_scales_and_themes() {
        use crate::settings::ThemePreference;

        for theme in [ThemePreference::Light, ThemePreference::Dark] {
            for scale in [1.0, 1.5, 2.0] {
                for (width, height) in [(800.0, 600.0), (1280.0, 800.0)] {
                    let mut app = PdfxiApp::new();
                    let mut dir = ScratchDir::new("clip-sweep");
                    let titles = seed_recents(&mut dir, &mut app, 3);
                    let entry = app.library.recent()[0].clone();
                    let date = day(&entry);
                    let folder = folder(&entry);
                    let mut harness = frame_harness(app, egui::vec2(width, height), scale, theme);
                    harness.run_steps(3);

                    let px = harness.ctx.pixels_per_point();
                    let screen = egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width * px, height * px),
                    );
                    let mut labels =
                        vec!["Recent", "Open another PDF", date.as_str(), folder.as_str()];
                    labels.extend(titles.iter().map(String::as_str));

                    for label in labels {
                        let nodes: Vec<_> = harness
                            .query_all_by(|node| {
                                let text = if node.role() == egui::accesskit::Role::Label {
                                    node.value()
                                } else {
                                    node.label()
                                };
                                text.as_deref() == Some(label)
                            })
                            .collect();
                        assert!(
                            !nodes.is_empty(),
                            "{}x{height} at {scale}x {theme:?}: no node for {label:?}",
                            width
                        );
                        for node in nodes {
                            let rect = node.rect();
                            assert!(
                                rect.width() > 0.0 && rect.height() > 0.0,
                                "{}x{height} at {scale}x {theme:?}: {label:?} has no size {rect:?}",
                                width
                            );
                            assert!(
                                screen.expand(1.0).contains_rect(rect),
                                "{}x{height} at {scale}x {theme:?}: {label:?} {rect:?} is outside \
                                 the window {screen:?}",
                                width
                            );
                        }
                    }
                }
            }
        }
    }

    /// A long recent title used by the overflow and picture tests.
    const LONG_TITLE: &str = "Quarterly report for the northern region with a very long descriptive \
                              name and budget appendix for the 2026 planning cycle";

    /// Write the mouse-free before/after review pictures when
    /// `PDFXI_HOME_SHOTS` names a folder. BMPs are converted to PNG afterwards.
    #[test]
    fn home_review_pictures() {
        let Some(out) = std::env::var_os("PDFXI_HOME_SHOTS")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&out).expect("picture folder");
        let mut fixtures = ScratchDir::new("pictures");
        for (theme, name) in [
            (crate::settings::ThemePreference::Light, "light"),
            (crate::settings::ThemePreference::Dark, "dark"),
        ] {
            for (width, height) in [(800.0, 600.0), (1280.0, 800.0)] {
                let mut app = PdfxiApp::new();
                seed_recents(&mut fixtures, &mut app, 4);
                app.set_theme_for_picture(theme);
                let frame = super::super::shots::draw_with(
                    &mut app,
                    egui::vec2(width, height),
                    None,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                super::super::shots::write_bmp(
                    &out.join(format!("{name}-{width}x{height}-recents.bmp")),
                    &frame,
                );

                let mut empty = PdfxiApp::new();
                empty.active_rail = crate::ui::RailItem::Home;
                empty.set_theme_for_picture(theme);
                let frame = super::super::shots::draw_with(
                    &mut empty,
                    egui::vec2(width, height),
                    None,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                super::super::shots::write_bmp(
                    &out.join(format!("{name}-{width}x{height}-empty.bmp")),
                    &frame,
                );

                let mut long = PdfxiApp::new();
                seed_recents(&mut fixtures, &mut long, 2);
                let path = fixtures.copy_fixture("long-title.pdf");
                long.library.record_open(&path, LONG_TITLE, 1);
                long.active_rail = crate::ui::RailItem::Home;
                long.set_theme_for_picture(theme);
                let frame = super::super::shots::draw_with(
                    &mut long,
                    egui::vec2(width, height),
                    None,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                super::super::shots::write_bmp(
                    &out.join(format!("{name}-{width}x{height}-long.bmp")),
                    &frame,
                );
            }
        }
    }
}
