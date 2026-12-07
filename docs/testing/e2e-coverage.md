# Capability coverage gate (TASK-005, Round B)

The e2e suite is checked against the real capability registry, not against a
hand-maintained list. `Get-CapabilityVariants` reads the variants out of
`crates/pdfxi-app/src/shell/capabilities.rs` (doc comments are stripped before
the match, so prose cannot create a phantom requirement) and
`Invoke-CapabilityCoverage` compares them with the `capabilities` array of every
JSON journey in `scripts/e2e/journeys/`.

```powershell
cargo xtask e2e --coverage
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e.ps1 -Coverage
```

`--coverage` / `-Coverage` is a **static gate**: it needs neither `--suite` nor
a viewer and does not resolve an exe. It runs before viewer/CLI resolution, so
it works on a machine with no installed build. `-List` and normal journey runs
are unaffected. The gate prints the mapping table and exits 0 or 1; the
selftest exercises both paths with `-CoverageExpectExtra SelftestUnmapped`.

## The rule

1. Every `Capability` variant must be mapped by **at least one** journey.
2. Every capability named by a journey must exist in the enum.
3. A variant with no journey is reported as `unmapped capabilities`; an unknown
   journey name is reported as `unknown capabilities`. Either one prints
   `E2E COVERAGE FAILED` and exits 1.
4. Only journeys with a non-empty `capabilities` array count. Selftest journeys
   deliberately carry an empty array and are not required to map a variant.
5. A capability may be mapped by a journey that is skipped at runtime for a
   missing host capability (for example `Shared` maps to `shared-panel`, which
   skips as `shared_folder_unavailable` on this host). Coverage is about the
   existence of a reachable journey, not its per-host result.

## Current matrix (15 variants, 16 mapping journeys)

| Capability | Mapping journey(s) |
|---|---|
| `Documents` | `smoke-open-save`, `top-zoom-buttons` |
| `Comments` | `comments-uia` |
| `Edit` | `bug-003-auto-ocr`, `bug-004-line-selection` |
| `Forms` | `forms-fill-sign` |
| `Signing` | `signing-card` |
| `Export` | `export-card` |
| `Print` | `print-card` |
| `Protect` | `protect-card` |
| `AiAssistant` | `assistant-connect` |
| `AssistantConnect` | `assistant-connect` |
| `Recent` | `home-recent-compact` |
| `Files` | `files-panel` |
| `Starred` | `starred-panel` |
| `Shared` | `shared-panel` |
| `Bookmarks` | `bookmarks-panel` |

Exact gate output (installed 0.1.10, Round B part 1):

```text
CAPABILITY                 JOURNEYS
-------------------------  --------------------------------------------------
AiAssistant                assistant-connect
AssistantConnect           assistant-connect
Bookmarks                  bookmarks-panel
Comments                   comments-uia
Documents                  smoke-open-save, top-zoom-buttons
Edit                       bug-003-auto-ocr, bug-004-line-selection
Export                     export-card
Files                      files-panel
Forms                      forms-fill-sign
Print                      print-card
Protect                    protect-card
Recent                     home-recent-compact
Shared                     shared-panel
Signing                    signing-card
Starred                    starred-panel
E2E COVERAGE OK: 15 capabilities mapped by 16 journey(s)
```

When the registry gains a variant, add a journey that exercises it and declares
it in `capabilities` before the gate will pass. A capability with no reachable
control in the shipped build must be discussed in an ADR rather than mapped to
a journey that cannot run.

## Runtime skips and coverage

Coverage and runtime skips are separate concerns. A mapped journey can still
skip at runtime when the host lacks the capability:

| Requirement | Declaration | Detection | Runtime result |
|---|---|---|---|
| Windows OCR | `requires: "windows_ocr"` | declaration | `SKIP (windows_ocr unavailable)` when OCR data is absent |
| Pointer input | `requires: "pointer_input"` | declaration or a pointer step | `SKIP (pointer_input_unavailable)` without `-PointerInput`; `SKIP (pointer_focus_unavailable)` when real input is refused |
| Shared folder | `requires: "shared_folder"` | a `Button` named `Shared` in the journey's viewer window, polled for ~3 s | `SKIP (shared_folder_unavailable)` when absent |

The shared-folder probe uses UI Automation only: no input is injected. The
pointer skip with `-PointerInput` is a refusal guard: the pinned viewer must be
foreground and own the target point, or the journey stops without sending
input (ADR 0016). A capability skip carries `status`, `reason` and no screenshots
into `report.json`, a Reason column in `report.md` and a skipped-journeys
section in `triage.md`; the refusal skip records the one step that refused.
Only journeys that declare `requires: "shared_folder"` are probed; all other
journeys are unaffected.

Evidence for the gate and the full smoke run is in
`docs/evidence/qa/T-0401.md` (Round B part 1).
