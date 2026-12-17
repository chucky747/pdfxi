---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"packaging-and-code-signing","title":"Packaging: pinned PDFium beside the exe, per-user Inno installer, locally self-signed since 0.1.5; public trust still open","tags":["migrated-memory","packaging","installer","pdfium","signing"],"kind":"decision","updated":"2026-12-17","verified":"2026-12-17","sources":["scripts/fetch-pdfium.ps1","scripts/test-installer.ps1","orchestration/blockers/T-0202-code-signing.md","RULES.md","deny.toml","docs/evidence/release/T-0547.md","scripts/package.ps1","installer/pdfxi.iss"],"origin":"unknown","review":{"basis":"unknown","reference":"Packaging scripts and blockers in the repository; migrated from veyra-core memories/projects/opencode-work DECISIONS.md and PROJECT.md","reviewedAt":"2026-12-17"},"claims":[{"id":"pdfium-pinned-by-hash","type":"observation","status":"active","evidence":["scripts/fetch-pdfium.ps1"]},{"id":"self-signed-locally-public-trust-open","type":"decision","status":"active","evidence":["orchestration/blockers/T-0202-code-signing.md","docs/evidence/release/T-0547.md"]},{"id":"desktop-shortcut-required","type":"decision","status":"active","evidence":["RULES.md"]},{"id":"deny-toml-licences","type":"decision","status":"active","evidence":["deny.toml"]},{"id":"installer-only-setup-package","type":"observation","status":"active","evidence":["scripts/package.ps1"]},{"id":"uninstall-never-deletes-documents","type":"decision","status":"active","evidence":["installer/pdfxi.iss"]}]}
---

- PDFium is pinned to `chromium/8165` with an archive SHA-256 in
  `scripts/fetch-pdfium.ps1` and ships beside the exe with its licence.
- The release exe is a GUI-subsystem binary with an icon, a version resource and
  a per-monitor-v2 DPI manifest. Distribution is a portable zip plus a per-user
  Inno installer with a desktop shortcut. `scripts/test-installer.ps1` /
  `cargo xtask installer-test` checks a silent install and uninstall.
- Code signing is local and self-signed, not publicly trusted. Since 0.1.5 the
  release is signed with a machine-local self-signed certificate
  (`scripts/new-signing-cert.ps1`, trusted on this machine by
  `scripts/trust-signing-cert.ps1`; `orchestration/blockers/T-0202-code-signing.md`).
  `scripts/package.ps1` signs `pdfxi.exe`, `pdfxi-ui.exe` and the setup exe when
  `PDFXI_SIGN_THUMBPRINT` is set, and prints `SIGNING skipped ... (unsigned build)`
  when it is not. The recorded 0.1.16 release build is self-signed (thumbprint
  `95A135FA...`, status `Valid` on this machine;
  `docs/evidence/release/T-0547.md`), while a fresh package built on a machine
  without that certificate is unsigned. Public trust is still open: no OV/EV
  public-CA certificate exists, so other machines see an untrusted publisher and
  SmartScreen may warn. That is a known limit, not a bug.
- `scripts/package.ps1 -InstallerOnly` produces only the per-user setup exe: it
  refuses a non-fresh output directory, runs the locked release build
  (`cargo build --locked`), requires the Inno Setup 6 compiler, signs only the
  staged copies of `pdfxi.exe` / `pdfxi-ui.exe` (the Cargo release outputs stay
  unsigned so later builds are not contaminated) and writes no portable
  archive. These are source-level facts; no install or uninstall run is claimed.
- `installer/pdfxi.iss` ends `[UninstallDelete]` with `Type: dirifempty` on
  `{app}`: the uninstaller removes the install directory only when it is empty,
  so documents the user saved inside it are never deleted.
- Every completed viewer build must leave a working desktop shortcut to the new
  binary, recorded in the task evidence (`RULES.md` section 5).
- Dependencies must pass `deny.toml`. Avoid licences outside the allowlist (for
  example CDLA-tainted TLS roots) and keep new crates warning-free.

Migrated on 2026-12-13 from the old memory store (`memories/projects/opencode-work/`
DECISIONS.md "Packaging", PROJECT.md). Signing state re-checked on 2026-12-17
against the T-0202 blocker, `scripts/package.ps1` and the 0.1.16 release record;
renamed from `packaging-and-signing` so the ID names the signing topic too.
Revalidated on 2026-12-17 against the current `scripts/package.ps1` and
`installer/pdfxi.iss`; the T-0262 installer blocker left the source list because
the installer script itself now carries those facts.
