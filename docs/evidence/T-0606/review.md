# File panels scroll, never wait for the disk, and share safely

Cards: BUG-143, BUG-145, BUG-146, BUG-149, BUG-159, BUG-203, BUG-221.

## What changed

- BUG-143: Files, Recent and Starred each scroll in the space the panel has. A title
  is cut where its button starts and is read out in full. Long titles ran under the
  button before.
- BUG-145: the shared folder is read on a worker (`shared_files.rs`). A frame draws the
  last finished list. A new list is read when the folder or document changes, after
  sharing, or when the list is five seconds old and the panel is drawn. Changing the
  folder drops the running read and never shows the old folder's files. One read
  looks at no more than 20,000 entries and lists 200; the panel says when some are
  left out. Whether a review file exists comes from the same worker.
- BUG-146: Recent uses the worker that Home already had. A missing file is marked
  "Missing:" in front, is disabled, and keeps Remove.
- BUG-149: the storage line starts with "Library" instead of "Library storage". The
  full name stays in the accessible name and the hint.
- BUG-159: Files lists regular files only. A folder called `Archive.pdf` and links are
  left out, by the same rule as the storage total.
- BUG-203: the review buttons come before the files, and the whole panel scrolls.
- BUG-221: "Use shared versions" replaces only comments changed on both sides. Share
  refuses more than 8 MB or 20,000 comments before writing. A folder that denies
  writing is no longer reported as another viewer sharing.

## Tests

`list_tests.rs` drives the real window at 800x512 and 1280x800 with wheel and pointer
events: 40 files, 20 recents, 40 stars and a full shared folder; the last row and its
button must work. The worker tests hold a lock that the file check or folder read
needs, so a frame that waited would never return. `focused.log` shows the tests
failing with the old behaviour put back and passing with the fixes.

In test builds the shared list waits for its worker, except in the tests about waiting.

## Stated limits

- Pressing Share or Import still resolves the document's path on the click, so a dead
  network path can delay that one click.
- Refreshing the Files list still reads the library folder on the click or first
  opening, not on every frame.
- Checked with generated files and simulated delays, not with a real network drive.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): light above
dark; Files, Recent, Starred, Shared, Shared while reading. Standard:
`docs/design/DESIGN.md` sections 3 to 6.

- Reach PASS: scroll bar visible on every long list, clear of the buttons.
- Text PASS: a long title ends with an ellipsis before its button; "Missing:" is whole.
- Order PASS: Share and Import are visible with 14 files and a five-line folder path.
- States PASS: missing row muted, Import disabled without a review file, and "Reading
  the folder..." while waiting.
- Footer PASS: "12.5 GB (over 10.0 GB)" fits the docked footer.
- Themes PASS: readable in light and dark at both widths.
