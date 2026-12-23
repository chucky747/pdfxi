# Tab fade on every switch, and drawers in a very short window

Cards: BUG-190, BUG-223.

## What changed

- BUG-190: the page fades in for 140 ms every time another tab is shown, not only the first
  time. The fade restarts when the shown tab changes, not in every frame. With reduced motion
  it stays instant.
- BUG-223: a drawer never leaves the space between the bars. Its content is no longer measured
  into the drawer's own size, egui no longer moves a tall drawer up, and content that needs
  more height scrolls. The bookmark section is also clipped to the drawer; egui clips a nested
  panel only to itself. The workaround in the Find bar test is gone.

## Tests

[focused.log](focused.log) has the commands and output: each test fails with the old behaviour
put back and passes with the fix.

- `every_tab_switch_fades_in_again`: A, B, A, B at 60 frames a second, with and without
  reduced motion.
- `a_short_drawer_stays_off_the_bars_and_scrolls`: a real 10-page document at 533x267, both
  drawers, Find open and closed. It checks the drawer's rectangle, which layer takes a click at
  each height, that no bookmark text is painted outside, and that the wheel reaches the last
  page and the last bookmark button.

## Visual review - 2026-12-23

[states-533.png](states-533.png) (Pages, Pages with Find, Tools, Tools with Find; light above
dark), [states-640.png](states-640.png) and [states-1200.png](states-1200.png) (Pages, Tools).
Standard: `docs/design/DESIGN.md` sections 3 to 6 and 8.2.

- The first pictures FAILED: "Bookmarks" was painted over the bottom bar at 533x267. The clip
  above fixes it, the test now checks it, and the pictures were made again.
- No overlap PASS: toolbar, Find bar and bottom bar are free in all eight small pictures.
- Scrolling PASS: a scrollbar shows that there is more.
- Usual sizes PASS: at 640 and 1200 the panels, rows, spacing and colours are as before.

## Stated limits

- 533x267 is below the supported size. The drawer is usable there, not comfortable: with Find
  open about 25 points of content show, and the scrollbar lies over the edge of the last button.
- With Find open in a short window the Pages drawer shows only bookmarks, as decided in T-0515.
- A still picture cannot show the fade; the test reads its value in every frame.
