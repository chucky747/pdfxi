# FEATURES

`docs/features.toml` is the canonical parity matrix. It contains 146 feature
rows across 14 domains. This page is the human summary; the TOML is what
`cargo xtask features verify` and `goal-verify --all` enforce.

Current status: 142 verified (40 `gui`, 102 `cli`), 0 library, 0 model, 1
deferred, 3 replaced (146 rows; see ADR 0009). A `verified` row runs on real
document bytes and a user can reach it through the GUI or the CLI, and it names
that host in `docs/features.toml`. `library` rows are real byte-level
implementations with tests but no GUI or CLI caller; `model` rows are in-memory
models, plans or host-boundary stubs; `deferred` is a P3 row with a recorded
blocker. The three `replaced` rows are `CREATE-011`, `CREATE-012` and
`AUTO-008` (ADRs 0008, 0009 and 0014).

`cargo xtask features verify` enforces the honest matrix: every verified row
needs an existing repository evidence path, a `gui`/`cli` host, and test
citations that resolve and are not `#[ignore]`. At least one of them must run at
that host: a viewer test (`ui.rs`, `ui/`, `shell/` or `tests/` in `pdfxi-app`) for
`gui`, a `pdfxi-cli` test for `cli`. A calculation that merely lives in the
viewer's crate does not count, so 18 command-line rows moved from `gui` to `cli`
on 2026-12-23 (BUG-163). CI is not used; the local
Windows gate is the verified one.

The full check rejects `library`, `model` and `deferred` rows unless a
`deferred` P3 row's notes cite an existing ADR in `docs/decisions/` recording
an owner waiver. `PLAT-002` remains `deferred` after the Linux host and macOS
VM source-check probes (see `docs/evidence/T-0555/macos-vm.md`); by owner
decision 2026-12-19 ([ADR 0020](decisions/0020-windows-x64-release-scope-and-plat-002-waiver.md)),
Windows x64 is the only supported release target with the Windows x64 host and
MOM PC VM as the available test resources, and AC-04 is satisfied under that
waiver. The 2026-11-23 review corrected rows that overstated reachability, including
REVIEW-001, EXPORT-006, VIEW-002, VIEW-006, VIEW-012, CREATE-007, CREATE-008,
STD-007, ACCESS-006, REVIEW-007, AUTO-008, SEC-003 and PLAT-002. `ACCESS-007`
is new: canvas text and choice widgets now accept AccessKit `SetValue`.

### Library parts without a caller

These are tested code that no window and no command uses. They are named in the
notes of the row beside them and are not part of what that row claims:

- removing single XMP properties or namespaces (`pdfxi-security::xmp_scrub`, SEC-009);
- exporting and importing the review registry (`pdfxi-edit::review`, REVIEW-006).

## Detailed feature pages

Narrative documentation for the M1 viewer and CLI slice:

- [Viewer slice](features/view.md) - open, page display, zoom, rotate,
  thumbnails, bookmarks, search, text selection.
- [Command-line interface](features/cli.md) - `pdfxi info`, `text`, `render`,
  `search`, `action`, and `droplet` commands with examples.

Task-oriented M2 chapters live in the [mdBook](book/src/README.md):
[authoring](book/src/authoring.md), [forms](book/src/forms.md),
[security](book/src/security.md), [accessibility](book/src/accessibility.md),
[automation](book/src/automation.md), and
[standards/preflight](book/src/standards.md).

## Status legend

| Status | Meaning |
|---|---|
| `planned` | Scoped, not started |
| `in-progress` | Claimed and being implemented |
| `verified` | End-user reachable on real documents through the GUI or CLI; tested, documented, evidence recorded |
| `library` | Real byte-level implementation with tests, but no GUI or CLI caller |
| `model` | In-memory model, plan, contract or host-boundary stub, or reachable only with demo data |
| `replaced` | Adobe cloud/proprietary behavior replaced by a local equivalent |
| `deferred` | P3 only, with a note citing an existing ADR waiver |

## Domains

| Domain | Rows | Primary milestones |
|---|---:|---|
| View & Navigate | 19 | M1, M2 |
| Create | 14 | M2, M5 |
| Edit | 15 | M2, M3 |
| Export | 9 | M2, M4, M5 |
| Forms | 10 | M3 |
| Security | 13 | M3, M4 |
| Review | 9 | M2, M6 |
| Print Production | 8 | M4, M6 |
| Accessibility | 7 | M2, M6 |
| Automation | 10 | M6 |
| Document Management | 6 | M2, M5 |
| Multimedia and 3D | 5 | M6 |
| Platform | 9 | M0, M5, M7 |
| Standards | 12 | M1, M4 |

## Parity rules

1. A feature is not complete until its TOML row has:
   - `status = "verified"`
   - at least one test identifier in `tests`
   - a documentation path in `docs`
   - an evidence path or command in `evidence`
2. P0, P1, and P2 rows cannot be `deferred`. If a dependency is unavailable,
   implement a local equivalent and mark it `replaced`. A P3 row may stay
   `deferred` only when its notes cite an existing owner-waiver ADR in
   `docs/decisions/` (`PLAT-002` cites ADR 0020).
3. Retired Adobe services map to local equivalents:
   - FormsCentral: local form distribution and response store.
   - EchoSign: local PKI signature workflow with audit trail.
   - Acrobat.com / SendNow: local share links and LAN transfer.
   - LiveCycle Rights Management: local policy service.
4. PDFXI validates local plugin manifests and output. It does not execute
   Adobe binary plug-ins or WebAssembly modules (AUTO-008).
5. Every feature row links to an automated test and a documentation page before
   the final gate.

## Verification

```text
cargo xtask features verify
cargo xtask goal-verify --all
```

`features verify` validates schema, unique IDs, priority/status values, and
evidence requirements. The full check accepts verified and replaced rows, plus
deferred P3 rows whose notes cite an existing owner-waiver ADR.
