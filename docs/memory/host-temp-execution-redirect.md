---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"host-temp-execution-redirect","title":"Error 5 from %TEMP%: redirect TEMP/TMP under target","tags":["migrated-memory","host","windows","temp","installer","doctest"],"kind":"tested-lesson","updated":"2026-12-25","verified":"2026-12-25","sources":["docs/ASSUMPTIONS.md","orchestration/blockers/T-0262-inno-installer.md","scripts/test-installer.ps1"],"origin":"tested-lesson","review":{"basis":"tested-lesson","reference":"Installer and doctest runs recorded in the repository; migrated from veyra-core memories/projects/opencode-work PROJECT.md, DECISIONS.md, STATE.md","reviewedAt":"2026-12-13"},"claims":[{"id":"redirect-temp-under-target","type":"tested-lesson","status":"active","evidence":["docs/ASSUMPTIONS.md","scripts/test-installer.ps1"]},{"id":"error-5-is-host-policy","type":"observation","status":"active","evidence":["orchestration/blockers/T-0262-inno-installer.md","docs/ASSUMPTIONS.md"]},{"id":"temp-acl-cause-unconfirmed","type":"hypothesis","status":"unresolved","evidence":["docs/ASSUMPTIONS.md"]}]}
---

On this build host, restricted agent sessions could not execute generated
binaries from the default `%TEMP%`. Doctest binaries, rustdoc merged doctests,
Inno Setup helpers and `cargo install` all failed with `os error 5` / Error 5,
and a silent installer run exited 1. That was a host execution policy, not a
packaging defect (`docs/ASSUMPTIONS.md` item 11).

Tested workaround: set `TEMP` and `TMP` to a folder under `target\tmp` for those
steps. A silent `/CURRENTUSER` Inno install then exits 0. Rustdoc examples that
would execute are written as non-executed ```text blocks.

Unresolved: ASSUMPTIONS item 11 says to revisit once the host policy is
understood. A 2026-12-13 host note in the owner's global instructions blames
"block executables in %TEMP%" ACL hardening and says to restore the inherited
ACL. Whether the default `%TEMP%` now works for PDFXI builds has not been
re-tested. Until it is, redirecting stays the safe default.

Migrated on 2026-12-13 from the old memory store (PROJECT.md "Campaign gates
and build rules", DECISIONS.md "Installer verification", STATE.md "Build
host").

Revalidated on 2026-12-19 against `docs/ASSUMPTIONS.md` and `scripts/test-installer.ps1`; TEMP/TMP redirection stays the safe default and item 11 is unchanged.

Revalidated on 2026-12-25 against `scripts/test-installer.ps1` (its later change only gives the test a private settings profile) and the Windows 0.1.18 release: the installer was tested with `TEMP`/`TMP` redirected and the release notes disclose that uninstall through Windows Settings was not tested; `%TEMP%` permissions were not changed.
