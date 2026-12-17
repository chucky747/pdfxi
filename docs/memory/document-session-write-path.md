---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"document-session-write-path","title":"pdfxi-document owns the open file; pdfxi-core is the only write path (ADR 0010)","tags":["migrated-memory","adr","architecture","document","save"],"kind":"decision","updated":"2026-12-13","verified":"2026-12-13","sources":["docs/decisions/0010-document-session-and-write-path.md","docs/evidence/hardening/T-0214.md"],"origin":"unknown","review":{"basis":"unknown","reference":"Accepted ADR 0010 and T-0214 evidence; migrated from veyra-core memories/projects/opencode-work DECISIONS.md and PROJECT.md","reviewedAt":"2026-12-13"},"claims":[{"id":"single-write-path","type":"decision","status":"active","evidence":["docs/decisions/0010-document-session-and-write-path.md"]},{"id":"incremental-vs-full-rewrite","type":"decision","status":"active","evidence":["docs/decisions/0010-document-session-and-write-path.md"]},{"id":"atomic-save-external-change","type":"observation","status":"active","evidence":["docs/evidence/hardening/T-0214.md"]}]}
---

ADR 0010 (accepted) sets the document architecture:

- `crates/pdfxi-document` owns the open file bytes, the `pdfxi-core`
  `Document`, the password, the dirty state and undo/redo. `pdfxi-core` is the
  only write path.
- Ordinary edits are incremental appends followed by a PDFium reload from
  memory. Redaction, sanitize, optimize and removing encryption are full
  rewrites, and they clear undo history.
- Saves are atomic (temporary file, then rename) and detect external changes
  to the file on disk.

What T-0214 implemented (`docs/evidence/hardening/T-0214.md`): open and
decrypt through `pdfxi_security::open_encrypted`; hash-verified undo/redo with
a 50-revision cap; an `edit_full` rewrite boundary; external identity from
length, mtime and a SHA-256 of the first and last 4 KiB; typed `SessionError`.
At that time saving an encrypted document was refused with
`EncryptedSaveUnsupported`. Re-check the code before relying on that limit,
because later work may have changed it.

Migrated on 2026-12-13 from the old memory store (`memories/projects/opencode-work/`
DECISIONS.md, PROJECT.md).
