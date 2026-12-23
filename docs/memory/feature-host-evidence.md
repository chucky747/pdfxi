---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"feature-host-evidence","title":"A feature row's host needs a test that runs at that host","tags":["features","docs","honesty"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0603/review.md"],"claims":[{"id":"feature-host-evidence","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0603/review.md"]}]}
---

- `cargo xtask features verify` accepts `gui` only with a test from `ui.rs`, `ui/`,
  `shell/` or `tests/` of `pdfxi-app`, and `cli` only with a `pdfxi-cli` test.
  Models in the viewer's crate that no window uses made 18 command-line rows look
  like desktop features (BUG-163).
- `pdfxi-security::xmp_scrub` must not rewrite real documents: it keeps structured
  XMP values only as escaped text.
- Guide pages are scanned for outdated "unavailable" and "in-progress" wording.
