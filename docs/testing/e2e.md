# End-to-end journey runner (TASK-005)

`scripts/e2e.ps1` drives the real installed or built viewer through JSON
journeys. It uses UI Automation and posted window messages only. It never
injects OS-level input: the runner, its selftest and `scripts/e2e/**` are
scanned by a static check that rejects forbidden input call sites. The shared
harness definitions may exist, but the runner does not call them.

```powershell
powershell -NoProfile -File scripts/e2e.ps1 -List
powershell -NoProfile -File scripts/e2e.ps1 -Coverage
cargo xtask e2e --list
cargo xtask e2e --coverage
cargo xtask e2e --suite smoke --exe <viewer.exe>
cargo xtask e2e --journey bug-003-auto-ocr --exe <viewer.exe>
powershell -NoProfile -File scripts/e2e-selftest.ps1
```

Each run writes `target/e2e/<run-id>/` with `report.json`, `report.md`,
`triage.md`, a copy of each journey, an isolated profile, screenshots and logs.
`--out` / `-OutDir` moves that directory. A failure stops its journey at the
exact step, captures a screenshot plus a UIA tree and stderr tail, and makes
the process exit 1. A skip is not a failure.

## Journey JSON schema

Each `scripts/e2e/journeys/<id>.json` file declares `id`, `title`, `suite`,
`bug`, optional `requires`, optional `fixtures_to_copy` (`from`/`to`), optional
`seed_recents`, `launch.args` and an ordered `steps` array. The `{ROOT}`,
`{RUN}` and `{JOURNEY}` tokens in paths expand to the repository root, run
directory and journey directory. Every step has a `kind`, `description` and
optional `timeout_ms`.

| `kind` | Required fields | Action |
|---|---|---|
| `wait_uia` | `pattern` | Wait for a UIA name regex; `timeout_ms` default 15000 |
| `invoke` | `name` | `type`, `regex`, `index`, `settle_ms` - UIA Invoke on a named control |
| `invoke_near` | `anchor`, `name` | Invoke a control beside an anchor (`max_distance_px`, `same_row_tolerance_px`) |
| `set_value` | `name`, `value` | `type`, `index` - set a UIA value |
| `click` | `x`, `y` | Pointer click at window-relative coordinates |
| `click_el` | `name` | Pointer click at the centre of a named UIA element |
| `harness_click` | `x`, `y` | Harness-provided pointer click (never called by default) |
| `click_page_fraction` | `fx`, `fy` | Detect the page rectangle in a screenshot, then click a fraction of it |
| `type` | `text` | Post text as window messages |
| `key` | `keys` or `vk` | Post a modifier chord as key messages |
| `wheel` | `x`, `y` | `notches`, `settle_ms` - pointer wheel |
| `drag` | `x1`, `y1`, `x2`, `y2` | Pointer drag with interpolated moves |
| `assert_uia` | `pattern` | `min_hits`, `absent`, `type` - assert the UIA tree |
| `assert_near_uia` | `anchor`, `names` | Assert controls beside an anchor |
| `save_as` | `path` | Fill the native Save As dialog and verify the file exists |
| `assert_clipboard` | optional `contains` | Read and restore the clipboard |
| `assert_file_text` | `file`, optional `contains` | Run the companion CLI text command |
| `assert_no_hang` | none | Assert the viewer is running and not hung |
| `shot` | optional `name` | Write a screenshot |
| `assert_pixels` | optional `name` | Write a screenshot and assert the file exists |
| `end` | none | Journey terminator |

## Deterministic setup and isolation

- Before the child starts, `APPDATA`, `LOCALAPPDATA`, `TEMP` and `TMP` point
  into a fresh `<journey>/profile` directory. They are restored in the parent
  immediately after launch and again in `finally` after the journey.
- `seed_recents` writes the pinned `fixtures/text-hello.pdf` into an isolated
  `library.toml` with a fixed timestamp and title sequence.
- `fixtures_to_copy` copies pinned fixtures into the journey directory before
  launch; `launch.args` can open the copied file.
- The viewer starts at a fixed 1600x1000 window with DPI awareness, and each
  step has a bounded wall-clock timeout.
- Pointer helpers, only when enabled, post mouse-down and mouse-up in separate
  frames and keep the window under the real cursor, restoring the original
  cursor position afterwards. This avoids spurious leave events between frames.

## Capabilities, skips and the pointer_input rule

| Requirement | Declaration | Detection | Default |
|---|---|---|---|
| UIA / posted messages | none | all journeys | runs |
| Windows OCR | `requires: "windows_ocr"` | declaration | skipped as `windows_ocr unavailable` when OCR language data is missing |
| Pointer input | `requires: "pointer_input"` | declaration **or** any `click`, `click_el`, `harness_click`, `click_page_fraction`, `wheel` or `drag` step | skipped as `pointer_input_unavailable` |
| Shared folder | `requires: "shared_folder"` | `Button` named `Shared` in the journey viewer window (~3 s UIA poll) | skipped as `shared_folder_unavailable` when absent |

Pointer input is **opt-in**. The runner switch `-PointerInput` is off by
default, and `cargo xtask e2e` exposes the same switch as `--pointer-input`,
also off by default; `--list` shows a `POINTER` column. Without the switch, a
journey that declares `requires: "pointer_input"` or contains a pointer step
reports `SKIP (pointer_input_unavailable)` before the viewer launches. The
skip appears in `report.json` (`status`, `reason`, `summary.skipped`),
`report.md` and `triage.md`. Runs whose only non-failures are passes and
skips exit 0; a genuine `FAIL` still exits 1. Pass `-PointerInput` or
`--pointer-input` only on an interactive desktop.

A journey declaring `requires: "shared_folder"` is probed against its launched
viewer window with UIA for a `Button` named `Shared` (about 3 s). When that
button is absent the journey reports `SKIP (shared_folder_unavailable)` with
no steps and no screenshots; the reason is carried into `report.json`,
`report.md` and `triage.md` exactly like the pointer skip. No other journey
is affected and no OS input is injected.

### Host limitation

This agent host has no interactive foreground desktop: posted and synchronous
mouse messages do not become egui interactions, a real `mouse_event` click is
inert, foreground activation is denied, while UIA `Invoke` and ordinary window
messages (for example `WM_CLOSE`) do work. OS input injection and in-app click
hooks are out of scope: no `Real-*` or input-injection call sites are allowed in
the runner, its selftest or `scripts/e2e/**`. See
`orchestration/blockers/T-0401.md` for the probe matrix. Therefore
`bug-004-line-selection` skips here but keeps its click steps valid for an
interactive host; its click half is covered by deterministic widget tests.
BUG-003 is UIA-driven and reproduces without pointer input.

## Reports and runs

`report.json` records the schema version, suite, `pointer_input` flag, exe and
CLI paths, run id, timestamps, summary (`passed`, `failed`, `skipped`) and every
journey with its steps, timings, screenshots, status, reason and failing step.
`report.md` is the human-readable table; `triage.md` lists each failure with
its exact step, expected/actual detail, screenshot and artifacts, plus skipped
journeys and their reasons.

Run against the installed build:

```powershell
cargo xtask e2e --suite smoke --exe "$env:LOCALAPPDATA\Programs\PDFXI\pdfxi-ui.exe"
```

Run against a lane build inside the lane environment:

```powershell
. .\scripts\env.ps1 -Lane integrator
cargo build -p pdfxi-app --bin pdfxi-ui --features ui,pdfium
cargo xtask e2e --suite smoke --exe target\integration\debug\pdfxi-ui.exe
```

`--journey <id>` or a comma-separated list selects journeys;
`--out <directory>` changes the artifact root; `--cli` supplies the companion
CLI for saved-file text assertions. `cargo xtask ci` builds a debug viewer and CLI
and calls the smoke suite without pointer input.

## Current journeys and coverage

The static capability gate is documented in [the coverage guide](e2e-coverage.md):
all 15 `Capability` variants must be mapped by a journey; unmapped or unknown
variants fail with exit 1.

| Journey | Suite | Requires | Covers |
|---|---|---|---|
| `home-recent-compact` | smoke | none | BUG-001: 20 seeded recents, metadata, no-hang, screenshot |
| `top-zoom-buttons` | smoke | none | BUG-006: top-bar zoom next to Find |
| `smoke-open-save` | smoke | none | open, page mutation, unsaved dialog, save, text verification |
| `bug-003-auto-ocr` | smoke | `windows_ocr` | BUG-003: Edit text starts OCR automatically |
| `bug-004-line-selection` | smoke | `pointer_input` | BUG-004: manual OCR then line selection (skipped here) |
| `assistant-connect` | smoke | none | AI Assistant connect card is reachable |
| `comments-uia` | smoke | none | Comment tool and Comments rail review panel |
| `forms-fill-sign` | smoke | none | Fill & Sign on an AcroForm fixture |
| `signing-card` | smoke | none | Top-bar Sign opens the certificate signing card |
| `export-card` | smoke | none | Top-bar Export opens the real export card |
| `print-card` | smoke | none | Top-bar Print opens the print card |
| `protect-card` | smoke | none | Protect PDF password and permissions card |
| `files-panel` | smoke | none | Files rail local library panel |
| `starred-panel` | smoke | none | Starred rail panel |
| `shared-panel` | smoke | `shared_folder` | Shared rail panel (skipped here) |
| `bookmarks-panel` | smoke | none | Pages rail bookmarks heading and Add bookmark |
| `selftest-pass` | selftest | none | passing journey, report and screenshot |
| `selftest-fail` | selftest | none | deliberate failure, triage and failure screenshot |
| `selftest-pointer-skip` | selftest | `pointer_input` | skip without `-PointerInput`, exit 0 |

The installed-build baseline and round state are recorded in
`docs/evidence/qa/T-0401.md`. Round B part 1 completed the coverage gate
(15/15 mapped) and one green smoke run: 14 PASS, 2 explicit SKIP, 0 FAIL.
Three consecutive green smoke runs and the tracker update remain for part 2.
