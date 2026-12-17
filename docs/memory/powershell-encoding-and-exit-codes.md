---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"powershell-encoding-and-exit-codes","title":"Windows PowerShell 5.1 pitfalls: OEM console encoding, BOMs and false failure from stderr","tags":["migrated-memory","powershell","encoding","windows","ocr","tooling"],"kind":"tested-lesson","updated":"2026-12-13","verified":"2026-12-13","sources":["docs/evidence/bugs/T-0551.md","docs/evidence/qa/T-0492.md","docs/decisions/0015-bug-004-pointer-waiver.md"],"origin":"tested-lesson","review":{"basis":"tested-lesson","reference":"BUG-113 fix (T-0551, commit 4477d46), T-0492 cleanup and the 0.1.10 CI close-out; migrated from veyra-core memories/inbox","reviewedAt":"2026-12-13"},"claims":[{"id":"convertto-json-cp437","type":"tested-lesson","status":"active","evidence":["docs/evidence/bugs/T-0551.md"]},{"id":"get-set-content-bom","type":"tested-lesson","status":"active","evidence":["docs/evidence/qa/T-0492.md"]},{"id":"tee-object-stderr-exit","type":"tested-lesson","status":"active","evidence":["docs/decisions/0015-bug-004-pointer-waiver.md"]},{"id":"bom-breaks-claim-json","type":"observation","status":"active"}]}
---

- **Console output uses the OEM code page.** The OCR sidecar's PowerShell 5.1
  `ConvertTo-Json` output went through OEM cp437, which encodes U+2022 (bullet)
  as byte 0x07. A raw 0x07 is invalid in JSON, so OCR failed on a real form
  (BUG-113). Fix: write explicit UTF-8 (no BOM) bytes to standard output,
  sanitize control characters, and sanitize again in the Rust parser
  (`docs/evidence/bugs/T-0551.md`, commit `4477d46`).
- **File encoding.** PS 5.1 `Get-Content` reads UTF-8 as ANSI, and
  `Set-Content -Encoding utf8` adds a BOM. Repository files with non-ASCII text
  need UTF-8 without BOM. A BOM in a PowerShell-written
  `orchestration/claims/*.json` made `cargo xtask claim` fail.
- **False failure from stderr.** `2>&1 | Tee-Object` turns native stderr lines
  into error records, so `$?` is False while `$LASTEXITCODE` is 0. Record
  `EXIT=$LASTEXITCODE` explicitly. Keep exit codes out of quoted log blocks.
- `R` is a built-in alias (`Invoke-History`); do not name a helper function `R`.
- An empty clipboard is `""`, not `$null`, and `Clipboard.SetText("")` throws
  (BUG-062).
- Automation runners strip inner double quotes and the outer shell expands
  `$` variables. Keep scheduled commands quote-free and put the logic in a
  `.ps1` file.

Migrated on 2026-12-13 from the old memory store (inbox notes `2026-12-13-bug110-111-rdsp.md`,
`20261211-pdfxi-target-cleanup-d9ca0404.md`, `2026-11-30-pdfxi-campaign-closeout.md`,
`T-0462-app-lane.md`, `2026-12-01-t0420-sign-help-bounds.md`,
`2026-12-04-pdfxi-final-checks-dd6a26da.md`, `2026-12-03-pdfxi-kanban-dd6a26da.md`,
`2026-12-04-mx8c873t-schedule-test.md`).
