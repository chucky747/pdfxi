---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"test-reliability-lessons","title":"Test reliability: observe owned handles, share global-name generators, no dual-use sentinels","tags":["migrated-memory","testing","flaky-tests","ocr","app"],"kind":"tested-lesson","updated":"2026-12-13","verified":"2026-12-13","sources":["docs/evidence/app/T-0501.md","docs/evidence/app/T-0498.md","docs/evidence/app/T-0462.md"],"origin":"tested-lesson","review":{"basis":"tested-lesson","reference":"T-0501/BUG-093: 5/5 loaded runs red before, 20 consecutive loaded full-suite runs green after; migrated from veyra-core memories/inbox","reviewedAt":"2026-12-13"},"claims":[{"id":"observe-owned-handle","type":"tested-lesson","status":"active","evidence":["docs/evidence/app/T-0501.md"]},{"id":"shared-global-name-generator","type":"tested-lesson","status":"active","evidence":["docs/evidence/app/T-0501.md","docs/evidence/app/T-0498.md"]},{"id":"no-dual-use-sentinel","type":"tested-lesson","status":"active","evidence":["docs/evidence/app/T-0462.md"]},{"id":"copy-item-mtime","type":"observation","status":"active"}]}
---

- **Never bound a liveness assertion on a spawned external process under test
  load.** The OCR sidecar tests asked `tasklist.exe` with a 5-second deadline;
  under parallel suite load it timed out and failed. The fix was to keep the
  `Child` handle and use `Child::try_wait`, so no external process and no
  deadline is involved. Before: 5 of 5 loaded runs red. After: 20 consecutive
  loaded full-suite runs green (`docs/evidence/app/T-0501.md`).
- **Cross-module helpers that mint global names must share one generator.**
  `waitfor.exe` signal names are global per session; two modules each counting
  from 0 reused a name, and a second `waitfor` on a held name exits at once.
  Use one generator, alphanumeric only, because `waitfor` rejects hyphens
  (`docs/evidence/app/T-0498.md`).
- **Never use a sentinel for "invalid" that is also a legal key.** Use an
  explicit flag and put identity (such as the tab id) in the key. T-0462
  replaced a path/revision sentinel with `renderer_key` plus an explicit
  `renderer_stale` flag (`docs/evidence/app/T-0462.md`).
- **Red/green with copied snapshots:** `Copy-Item` keeps the snapshot's mtime,
  so cargo can keep using the red-patched rlib. Touch restored files before
  trusting the run. This is an observation from a T-0431 session note only; no
  repository evidence file records it.
- Do not put an edit, a test run and its undo in one parallel tool batch; they
  can race (T-0481).

Migrated on 2026-12-13 from the old memory store (inbox notes `2026-12-04-T-0501-ocr-flake.md`,
`2026-12-04-T-0498-ocr-liveness.md`, `T-0462-app-lane.md`, `T-0431-app-annotation-threads.md`,
`2026-12-03-pdfxi-t0481-design-dd6a26da.md`).
