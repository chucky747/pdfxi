---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"packaging-and-signing","title":"Packaging: pinned PDFium beside the exe, per-user Inno installer, unsigned until a certificate exists","tags":["migrated-memory","packaging","installer","pdfium","signing"],"kind":"decision","updated":"2026-12-13","verified":"2026-12-13","sources":["scripts/fetch-pdfium.ps1","scripts/test-installer.ps1","orchestration/blockers/T-0202-code-signing.md","orchestration/blockers/T-0262-inno-installer.md","RULES.md","deny.toml"],"origin":"unknown","review":{"basis":"unknown","reference":"Packaging scripts and blockers in the repository; migrated from veyra-core memories/projects/opencode-work DECISIONS.md and PROJECT.md","reviewedAt":"2026-12-13"},"claims":[{"id":"pdfium-pinned-by-hash","type":"observation","status":"active","evidence":["scripts/fetch-pdfium.ps1"]},{"id":"unsigned-until-certificate","type":"decision","status":"active","evidence":["orchestration/blockers/T-0202-code-signing.md"]},{"id":"desktop-shortcut-required","type":"decision","status":"active","evidence":["RULES.md"]},{"id":"deny-toml-licences","type":"decision","status":"active","evidence":["deny.toml"]}]}
---

- PDFium is pinned to `chromium/8165` with an archive SHA-256 in
  `scripts/fetch-pdfium.ps1` and ships beside the exe with its licence.
- The release exe is a GUI-subsystem binary with an icon, a version resource and
  a per-monitor-v2 DPI manifest. Distribution is a portable zip plus a per-user
  Inno installer with a desktop shortcut. `scripts/test-installer.ps1` /
  `cargo xtask installer-test` checks a silent install and uninstall.
- Nothing is code-signed. That is an open blocker
  (`orchestration/blockers/T-0202-code-signing.md`) waiting for an owner-provided
  certificate, not a claim to make.
- Every completed viewer build must leave a working desktop shortcut to the new
  binary, recorded in the task evidence (`RULES.md` section 5).
- Dependencies must pass `deny.toml`. Avoid licences outside the allowlist (for
  example CDLA-tainted TLS roots) and keep new crates warning-free.

Migrated on 2026-12-13 from the old memory store (`memories/projects/opencode-work/`
DECISIONS.md "Packaging", PROJECT.md).
