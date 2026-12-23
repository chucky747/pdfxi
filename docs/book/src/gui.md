# Desktop viewer

`pdfxi-ui` is the native viewer. It is an `egui`/`eframe` window over the
`pdfxi-app` state model. Every control in the current shell either acts on a
real document or changes a real setting; controls that had no implementation
were removed rather than left painted. This page is the map of the shell. Each
tool has its own page.

To install or build it, see [Installing PDFXI](install.md).

## What is on screen

The title bar carries the gear menu, the document tabs, and the caption buttons.
Below it, the left rail switches between the panel surfaces:

| Surface | State in this build |
|---|---|
| Documents | Open tabs and the current document |
| Files | Folder browser rooted at the library folder |
| Recent | Recent documents, newest first |
| Starred | Starred documents |
| Comments | Notes and highlights for the current document |
| Forms | Form fields for the current document |
| Signing | The certificate Sign card |
| AssistantConnect | The AI Assistant panel |
| Shared | Only when a shared folder is configured: shares and imports comments through a file in that folder |

Edit, Organize, Export, Convert to PDF, Combine, Protect, Redact, Sanitize, Print
and the signing tools all work. A tool that needs an open document says so when
there is none.

The viewer opens on an empty **Home** screen: the PDFXI mark, an **Open a PDF**
button, a drop hint, and a keyboard hint. No document is loaded until you open
one. There is no bundled sample document.

## Typography

The shell sets its text in **Geist** (the interface sans) and its numbers,
paths and log lines in **JetBrains Mono** (the data face). The scale and roles
are the target design contract in `docs/design/DESIGN.md` section 4.2: Display,
Heading, Title, Body, Body strong, Label, Caption, Micro, Mono data and Mono
code, with an 11 pt floor for body copy. Every size is in egui points, so the
text scales with Windows display scaling instead of being tuned to one DPI.

Both families are embedded in the viewer binary from
`crates/pdfxi-app/assets/fonts/` under the SIL Open Font License 1.1; no font
has to be installed, and the licence texts ship beside the fonts and in
`NOTICE`. When an embedded face is unreadable the shell falls back to egui's
default faces without showing an error.

## Colour and material

The shell uses one warm neutral family per theme (a trace of red and amber in
the grey, never a cool blue-grey) and a single crimson accent for primary
actions, selection outlines and active rules. The values are the target
contract in `docs/design/DESIGN.md` section 3: a light paper palette and a warm
charcoal dark palette, with the title bar sharing the body tokens instead of
carrying its own colours. The accent keeps hover and pressed shades of the same
crimson; it is the only UI accent.

The document page is separate from the shell: page paper, ink, highlights and
the printed-card shadow come from the paper palette, so a page stays readable
in either theme and never inherits chrome colours. Shadows are warm-tinted
(never pure black), floating cards and menus use the elevation scale, and
corners follow the concentric radius tokens in `DESIGN.md` section 5.3. Every
text and control pairing is checked against the contrast floors in section 3.7
by unit tests.

## Components and icons

Every control is painted from one component language in `design.rs`
(`design::components`), matching `DESIGN.md` section 6, so the same button, tab,
row, pill, input, card, dialog or menu looks the same on every surface:

- **Buttons** come in primary (accent fill), secondary (neutral surface), ghost
  and danger variants, each with idle, hover, pressed, focused and disabled
  states. Standard buttons are 32 pt high and compact ones 28 pt; an icon-only
  button is square with a 16 pt glyph, a tooltip and an accessible name.
- **Document tabs** are 30 pt with a top-corner radius. The active tab carries
  a 2 pt accent rule, an unsaved document shows a dot after its name (never an
  asterisk), and its close x is a 16 pt glyph inside a 24 pt target. An
  overflowing tab strip fades at the edge that hides more tabs.
- **Rail items** are 56x56 in the 72 pt rail, with a 16 pt glyph over a micro
  label. A count badge (for example Comments) is a small full-radius pill in
  the accent with mono numerals. The rail scrolls when items overflow.
- **Tool rows and list rows** are 28 pt with an 8 pt inset, a 16 pt glyph and a
  12 pt label; groups use dividers, not a border around every row.
- **Pills and badges** use a full radius and only carry status, counts or short
  metadata in neutral, accent or danger.
- **Inputs** are 32 pt with a field fill, a 1 pt edge and `r-2`; hints stay muted
  instead of inheriting the typed colour, and invalid fields use the danger
  border and message. Checkbox and radio rows are clickable across the whole
  label row, not only the glyph.
- **Cards and dialogs** use the panel fill, a 1 pt border, the dialog radius and
  the warm elevation shadow; dialog bodies scroll and their actions stay
  visible. **Menus and popovers** use `r-3`, a 4 pt vertical inset and 28 pt
  items with a shared hover/keyboard highlight. **Tooltips** appear after
  500 ms at the 10.5 pt caption size on the panel surface.
- **Icons** are the custom vector set (no icon font, emoji or external
  package), drawn in one 16 pt box on a 0.5 pt grid: 1.7 pt primary strokes,
  1.4 pt detail, 2.0-2.2 pt check marks, round joins, a 1 pt safe margin and
  optical centring. They use the muted ink when passive, the body ink when
  active, the accent only for the brand/selection rule, and the disabled ink
  when disabled.

## Layout and window sizes

Every size is in egui points, so the layout follows Windows display scaling
(150% shows the same arrangement at 1.5x pixels). The chrome metrics are the
target contract in `docs/design/DESIGN.md` section 5.2: a 46 pt title bar, a
56 pt command toolbar (one row, never two), a 72 pt icon rail whose items are
56x56, 224 pt pages and tools panels, a 44 pt bottom bar, a 24 pt status line,
32 pt controls (28 pt compact controls and tool rows), 30 pt document tabs, one
16 pt icon box, a 320 pt minimum canvas and an 800x400 pt minimum window.
Spacing uses the 4/8 scale of section 5.1 - panel padding 12, section gap 16,
card padding 16, dialog padding 20, control padding 8x4, row inset 8.

The status line shows the last result in a neutral colour. Only an action that
failed or was refused uses the error colour, whatever a file is called.

The side panels respond to the window width (section 8.1):

- **800-991 pt (Minimum):** the rail and canvas only. Pages and Tools open as
  overlay drawers from the rail and the Tools button; the command bar is
  icon-only with tooltips (every icon keeps its accessible name); the rail
  scrolls to every item; the bottom bar overflows into **More**.
- **992-1279 pt (Narrow):** one panel docks (pages first when it is open,
  otherwise tools) and the second open panel is an overlay drawer. The command
  bar keeps labels only when they measure to fit.
- **1280 pt and above (Standard and Wide):** full chrome - rail, pages, canvas
  and tools - with the labelled command bar when it fits.

A drawer floats over the canvas and takes no layout width, so the document is
never clipped by a panel; it stops above the bottom bar, and the rail entry or
Tools button that opened it closes it again (a second click on an already-active
rail entry toggles its drawer). When the window grows enough to dock a panel, its
drawer goes away at once. While a question is open or a drawer is sliding away,
its controls do nothing, including for screen readers. The storage meter is part of the docked panel
only. Below the product minimum the shell still draws (Compact degradation):
panels collapse, drawers keep their nominal width and clip their content to
their own edge instead of painting over the bars, and below about 520 points the
two nominal-width drawers can overlap each other. In a very short window a
drawer stays between the bars and scrolls. At those Compact widths the
command bar overflows as well: the page and feature controls move into a **More
toolbar actions** menu, with every moved control keeping its name, tooltip and
action, rather than wrapping to a second row.

## Opening and saving

The native picker, drag and drop, multi-select, duplicate handling, the password
modal, the 2 GiB input cap, atomic save, the encrypted-save refusal, and the
external-change dialog are described in
[Open, save, and print](open-save-print.md).

**Shortcut note.** The shell binds <kbd>Ctrl</kbd>+<kbd>N</kbd> to Open, and
the Home screen and the Help text say <kbd>Ctrl</kbd>+<kbd>N</kbd> too (the old
<kbd>Ctrl</kbd>+<kbd>O</kbd> hint was stale and is gone; <kbd>Ctrl</kbd>+<kbd>O</kbd>
is still accepted as a legacy alias). Use <kbd>Ctrl</kbd>+<kbd>N</kbd>, the
**Open a PDF** button, or the **+** button in the tab bar.

## Navigating

- The thumbnail panel shows real page thumbnails; selecting one navigates to
  that page. See [Pages panel](pages-panel.md).
- The canvas layout follows the **Page layout** picker in the bottom bar:
  Single Page, Continuous, Two Page, or Two Page Continuous. The choice is per
  tab view state and does not modify the document.
- The **Split view** picker next to it opens a second pane of the same document:
  Side by side or Stacked, each pane with its own scroll position. Single pane
  closes the split.
- When the bottom bar is too narrow for every control, the ones that do not fit
  move into its **More** menu: first **Page layout** and **Split view**, then zoom,
  **Full screen** and **Present**. In the narrowest bar, More also shows the page
  count and the zoom. The smallest window is 800 by 400 points.
- Page rasters are produced by PDFium at the current zoom and display scale, so
  text stays crisp at non-default Windows scaling.
- The command bar and the page pill cover zoom in, zoom out, fit page, fit
  width, actual size, and rotate clockwise. Rotation changes the view only; it
  does not rewrite the file.
- The top command bar also keeps **Zoom out** and **Zoom in** immediately to
  the left of **Find** (visual order: minus, plus, Find, then Tools). They are
  the same 24 pt icon buttons as the bottom-bar controls and step the same zoom
  by one quarter per click. Their tooltips and accessible names are "Zoom out"
  and "Zoom in". Both are disabled with no open document and at the 10% / 800%
  clamps, and they stay disabled in the accessibility tree as well as visually.
- The command bar is responsive. Before painting it measures the width the
  full labelled layout would need from the actual label galleys *and* every
  horizontal gap egui paints: `item_spacing.x` after each control in both the
  left-to-right and right-to-left runs, plus the explicit group gap. It
  compares that total with the available panel width. When the labels fit (for example
  1920x1200 at 1.5x DPI, or 1280 UI points), it keeps the labelled buttons
  exactly as before. When they do not (for example 1600x1000 at 1.5x DPI, or
  1066 UI points), every tool button becomes an icon-only 32 pt button with
  the same height, 8 pt corner radius, muted glyph, hover wash and active or
  disabled state. The full label stays the accessible name and becomes the
  hover tooltip, with shortcut hints kept where they existed. The order
  **Zoom out, Zoom in, Find, Tools** does not change and the zoom pair stays
  24 pt in both modes. No action moves into a popup or a scroll area: every
  control remains one click away.
- Hold <kbd>Ctrl</kbd> and turn the wheel (or pinch on a trackpad) to zoom the
  document around the pointer. A plain wheel still scrolls; the zoom level is
  clamped to the supported range and shown in the status line.

## Search

Find searches the extracted text of the open document and highlights matches
with per-span boxes. Options, match navigation, and the result cap are in
[Search](search.md).

## Comments, forms, and signing

- [Comments](comments.md) — text notes, highlights, replies, and resolve.
- [Fill & Sign](fill-and-sign.md) — fill fields, reset, flatten, and exchange
  form data.
- [Signing and verification](signing.md) — the certificate Sign card, its
  visible overlay block, the green `✓ E-signed` chip, and what its readout
  proves.

## Help and task topics

The title-bar **Help** control and <kbd>F1</kbd> open the same **PDFXI help**
window, and <kbd>F1</kbd> is listed with the other shortcuts in it.
<kbd>Ctrl</kbd>+<kbd>F1</kbd> and <kbd>Shift</kbd>+<kbd>F1</kbd> are not the
help path.

The window carries task topics for editing text, commenting on a page, placing a
signature, requesting a signature, filling a form, and redaction. Each topic is a
short workflow that names the controls it uses, and **Open user guide** opens the
[user guide](../../user-guide.html).

The **Add comment** card, the comment thread, the **Place signature** card, both
**Request signature** sections (certificate identity and the request itself),
and the **Edit PDF** card each have a named Help control. It opens the matching
topic with its heading expanded and highlighted, and leaves the dialog open so
the pending comment, signature or edit is not lost.

## Cards and questions

Every floating card (**Protect PDF**, **Sign**, **Redact and sanitize**,
**Organize Pages**, **Combine Files**, **Convert to PDF**, **Fill & Sign**,
**Print**, **PDFXI help**, **Notifications**, **App log**, **Document
properties**, **Place signature**, **Edit PDF**, **Your name**, **Open
errors**, **File changed on disk**, the page menu and the small popovers) opens
inside the page area: the space left after the title bar, the left rail and side
panel, the right tools panel, the status line and the bottom bar. A card never
covers that chrome. Fixed-width cards shrink to the page, wrap their text and
scroll their body when the page is narrow; one a person drags is kept inside the
page. The same holds at the smallest supported window (800x400 points), at 2x
display scaling, and with the assistant, rail and tools panels all open.

While a question is open (password, unsaved changes, file changed, print,
printing, App log Clear, Fill & Sign flatten, or the Diagnose preview) a
translucent scrim dims everything behind it in both themes. The scrim takes every
pointer press over the rail, toolbar, page and any other card, so they do
nothing. The shell widgets behind it are also disabled in the accessibility tree,
including the error banner and its Diagnose with AI, Details, Copy and Dismiss
controls, and other floating cards are not drawn while a question is open, so a
screen reader cannot invoke them either. Opening a question also closes every
shell menu and combo box that was already showing (the title-bar gear, the
bottom-bar **More** menu, and the zoom, page-layout and split lists), so a menu
item cannot sit above the scrim and run behind the question; a list the question
itself opens stays open while the same question remains. The comment thread
window is hidden the same way and returns when the question is answered. The
question's own controls, its window close button and its resize border stay live. Two platform behaviours remain: Alt+F4
is owned by Windows (a second press closes the window after the question is
answered), and closing the application's window is always possible. The one
deliberate content exception is the armed Fill & Sign flatten step, which keeps
the page form editor typable; its pointer clicks are still blocked. Keyboard
ownership is described next.

**By decision, a card does not add its own Diagnose button; the App log row
remains the bridge.** A card that fails shows its typed sentence and writes the
same fixed event to the App log, where every error row has the per-row
**Diagnose** action, so the diagnosis is one step away from the **PDFXI help**
window (the title-bar **Help** control or F1, then its **App log** button) for
Protect, Export, Redact, Organize, Convert, Forms, Comments, Print, OCR, the
assistant chat and the signing cards. The error banner and the crash banner keep
their own **Diagnose** action. This keeps one question per failure, keeps the
App log row as the record context, reuses the shared error component that
already carries the banner entry point, and adds no duplicate error surface; a
per-card button is a separate follow-up, not a gap.

## Keys while a question is open

A password prompt, an unsaved-changes prompt, the file-changed dialog, the print
panel, the printing progress window, the App log Clear confirmation, the armed
Fill & Sign **Confirm flatten** step, and the **Diagnose with AI** preview each
own the keyboard until they are answered. Escape cancels or dismisses the
question; on the Diagnose preview it sends nothing.

The password prompt, the unsaved-changes prompt, the file-changed dialog, the
print progress window, and the Diagnose preview take focus for their first
control when they open. Tab and Shift+Tab cycle through the controls of the
password prompt, unsaved-changes prompt, file-changed dialog, print progress and
print panel, and wrap at the ends. Space and Enter press the focused button. The
letter shortcuts that duplicate a button (S for Save, D for Discard, O for
Overwrite) also work while one of those questions has focus. When focus is
behind one of these questions, the shell consumes Space, Enter, Tab and
Shift+Tab, the arrows, Home/End, Page Up/Page Down, Delete and Backspace, and
strips text, paste, copy, cut and IME input, so the control behind does not act.

The print panel is text-bearing. It focuses the All radio when it opens; the
Pages radio reveals the range field, which takes focus only after Pages is
chosen. The password field takes focus when the password prompt opens. The App
log Clear confirmation and the inline flatten step do not take a first control
on open. The App log keeps its search box and Clear/Keep buttons in the App log
window; if focus is elsewhere, the shell strips text. The inline flatten step
keeps the Fill & Sign form editor live on the page. This is the one deliberate
exception to the rule that a question blocks the surface behind it: the page
control that holds focus, normally that editor, receives the text, and the forms
panel handles Tab as its own commit and field traversal. Until the forms panel
publishes the editor id, the shell cannot tell the editor from another page
control. The print progress Cancel is reachable with Tab, Space and Enter.

Pressing Alt+F4 a second time keeps the question already showing and closes the
window after it is answered.

When two questions are somehow open, only one owns Escape. The ownership order
is the Diagnose preview, then the App log Clear confirmation, then the
file-changed dialog, then the unsaved-changes prompt, then the password prompt,
then the Fill & Sign flatten step, then the print panel and print progress. This
is the order the keyboard router tests them in, so two accidentally-open
questions cannot both act.

## Assistant

The AI Assistant is live and connects only to the OpenCode service on this
machine, and only when you ask a question. What is sent, and the session
lockdown around it, are in [Assistant](assistant.md) and
[Privacy and local data](privacy.md).

## Theme and window controls

The gear menu in the title bar has three settings:

- **Theme**: Light, Dark, or Follow system. Follow system uses the light/dark
  preference reported by the operating system and falls back to Light when
  nothing is reported.
- **Window controls**: Windows or macOS. The Windows style draws minimize,
  maximize/restore, and close at the right edge; the macOS style keeps the
  traffic lights at the left.
- **Reduce motion**: turns every short transition off. Drawers appear
  instantly, hover and press changes are immediate, and a busy indicator shows
  a static "Working…" label instead of its 1.2-second pulse. Nothing is lost
  functionally. The operating system's own animation preference is not
  exposed by egui/eframe on this stack, so this is an in-app preference; it is
  saved in `shell.toml` beside `settings.toml`.

Each row in that menu is a full-width target: clicking anywhere on the row,
not only the small circle or box, selects it. Changes apply immediately.
Double-clicking the title-bar drag area toggles maximize.

The caption buttons are painted by `egui`, not by the operating system. Windows
11 Snap Layouts (the flyout on maximize hover) is therefore not available, and
touch or pen hit-testing follows `egui` rather than the native window frame.

## Settings file and launch flags

The viewer stores only explicit user choices in a TOML file:

- Windows: `%APPDATA%\PDFXI\settings.toml`
- Linux: `$XDG_CONFIG_HOME/PDFXI/settings.toml`
  (or `~/.config/PDFXI/settings.toml`)
- macOS: `~/Library/Application Support/PDFXI/settings.toml`

The file holds explicit user choices only:

```toml
theme = "system"             # "light", "dark", or "system"
window_controls = "windows"  # "windows" or "macos"
display_name = "Reader"      # local author name; never the OS account by default
# library_root = "~/Documents/PDFXI"
# shared_folder = "~/Shared/PDFs"
```

`display_name` is the local author shown on comments and signatures; a fresh
install starts as the neutral `Reader`, not your OS account name. Paths expand
`~`, `%VAR%`, `$VAR` and `${VAR}` on load and relative paths are rejected. The
recents and stars live in `%APPDATA%\PDFXI\library.toml`; see
[Privacy and local data](privacy.md) for the full list of local files.

A sibling `shell.toml` in the same directory holds shell preferences that are
not document settings: whether the tools panel is open, and the Reduce motion
choice. It is written atomically and an older file without the motion key loads
with motion on.

A missing, unreadable, or corrupt file falls back to the defaults (Follow
system, and the platform's control style). Unknown keys are ignored. Writes are
atomic: the new text goes to a temporary file in the same directory and is
renamed over the old one. If a file cannot be written, the change still works until
PDFXI closes, and the status line says that it was not saved.

These launch flags override the saved settings for one run and are **not**
written back:

```text
pdfxi-ui.exe --light
pdfxi-ui.exe --dark
pdfxi-ui.exe --controls=windows
pdfxi-ui.exe --controls=macos
pdfxi-ui.exe --print <path>
```

## When something fails

Runtime problems that can be shown in the window use the dismissible error
banner. If the viewer fails before its window exists, the GUI build writes the
message to `%LOCALAPPDATA%\PDFXI\logs\pdfxi-ui.log` and shows a native message
box. Panics take the same path.

Builds produced by this project are unsigned. Windows SmartScreen may warn on
first launch; see [Installing PDFXI](install.md).

## Known limitations

- Find coverage on very large documents is progressive; see [Search](search.md).
- Saving an encrypted document is refused: the session cannot re-encrypt, so the
  file is opened, and shown read-only when its permissions require it, but not
  written back.
- The native file picker has **not been verified interactively** in the
  development environment; the code path is unit-tested and the picker is the
  platform dialog.
- Snap Layouts and native non-client hit-testing are absent (custom caption).
- Rotation and zoom are view state only; they do not mark the document dirty or
  change the saved file.
- The viewer is Windows-first. The other configuration paths exist in the
  settings module, but no macOS or Linux viewer build is verified.
- Shared review exchanges comments through a file in a folder you choose. There is
  no server, no account and no automatic sync. See
  [Shared folder and notifications](tools/shared-and-notifications.md).

## Command line only

These work on real documents, but the viewer has no window for them. Use the
[command line](cli.md): reflow and read aloud, comparing two files, the loupe
model, preflight, colour, inks and trapping, alternative text, portfolios,
document versions, searching many files, comparing folders and printing a comment
list. The [feature matrix](../../FEATURES.md) names the host of every feature.
