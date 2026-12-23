---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"panels-never-touch-the-disk","title":"A panel draws the last worker result; it never reads a folder or checks a file itself","tags":["ui","files","performance"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0606/review.md"],"claims":[{"id":"panels-never-touch-the-disk","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0606/review.md"]}]}
---

- Painting runs on every frame. A folder read or `is_file` there stalls the window on a
  slow share. Draw a cached result and let one worker refresh it (`shared_files.rs`
  for the shared folder, `empty_state::recent_missing` for recents) (BUG-145, 146).
- When the folder changes, drop the running job and start another. Waiting for it can
  take as long as a dead network path does. Never show the old folder's result.
- Test this with a lock the worker needs, held by the test: a frame that waits would
  never return. Take the lock before building the window, which already runs frames.
- Use `panel_scroll` and `list_row` for side-panel lists, so the last row can be
  reached and titles end before their button (BUG-143).
