---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"fail-closed-security-boundary","title":"Redaction, sanitize, signing and encryption fail closed before any mutation","tags":["migrated-memory","security","redaction","sanitize","fail-closed"],"kind":"decision","updated":"2026-12-19","verified":"2026-12-19","sources":["RULES.md","crates/pdfxi-edit/src/redact_document.rs","crates/pdfxi-security/src/sanitize_verified.rs","docs/decisions/0010-document-session-and-write-path.md"],"origin":"unknown","review":{"basis":"unknown","reference":"RULES.md section 8 and the redaction/sanitize implementation; migrated from veyra-core memories/projects/opencode-work DECISIONS.md and PROJECT.md","reviewedAt":"2026-12-17"},"claims":[{"id":"typed-error-before-mutation","type":"decision","status":"active","evidence":["RULES.md","crates/pdfxi-edit/src/redact_document.rs"]},{"id":"redaction-is-full-rewrite","type":"decision","status":"active","evidence":["docs/decisions/0010-document-session-and-write-path.md","crates/pdfxi-edit/src/redact_document.rs"]},{"id":"independent-reparse-verification","type":"observation","status":"active","evidence":["crates/pdfxi-edit/src/redact_document.rs","crates/pdfxi-security/src/sanitize_verified.rs"]},{"id":"reviewer-and-negative-tests","type":"decision","status":"active","evidence":["RULES.md"]}]}
---

Security-sensitive paths fail closed. Unreadable, unsupported or ambiguous
input in redaction, sanitize, signing or encryption returns a typed error
before anything is changed. Sources are never mutated; edits use copy-on-write
and fail before mutation on any error. Security-sensitive changes always get a
reviewer and negative tests (`RULES.md` sections 5 and 8).

Redaction specifics as recorded in the curated memory (re-check the code before
relying on a detail):

- Redaction is a full rewrite through `Document::save`, never an incremental
  append (ADR 0010).
- It refuses rather than skipping on unsupported filters, unresolvable
  references, malformed or indirect geometry, cycles, depth/visit/budget
  limits, hidden optional content, unsafe attachment names and unknown colour
  spaces. Ambiguous geometry is recursed into, never skipped.
- Form XObjects recurse with the composed transformation matrix. Inline images
  are decoded, refilled and re-emitted unfiltered, so embedded `EI`-like bytes
  cannot hide samples. XMP is detected from a `/Metadata` key on every
  reachable dictionary, not only the catalog.
- `verify_redaction` (`crates/pdfxi-edit/src/redact_document.rs`) and
  `verify_sanitized` (`crates/pdfxi-security/src/sanitize_verified.rs`) reparse
  the saved bytes independently: page text, whole-file UTF-8, stored and
  decompressed stream bytes (UTF-8 and UTF-16LE) and a category inventory. Any
  opt-out survivor makes the result `clean=false`. Vector graphics are a
  documented limit.

Migrated on 2026-12-13 from the old memory store (`memories/projects/opencode-work/`
DECISIONS.md and PROJECT.md, "Redaction and sanitize rules").

Revalidated on 2026-12-19 against `RULES.md` sections 5 and 8, the redaction/sanitize code paths and ADR 0010; no security rule changed.
