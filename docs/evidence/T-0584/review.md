# T-0584 — Design audit D-01 follow-up: typography review nits

Card: `mxxiioii-y-5nnpxj` (subtask of epic `mxwjes9q-c-v559og`), task ID
T-0584. Lane: integrator. Date: 2026-12-21. Base commit:
`06c1380106617153275d7855acc37f969ac25edb` (clean HEAD).

Target contract: `docs/design/DESIGN.md` section 4 (Typography), the D-01
evidence in [`T-0579/review.md`](../T-0579/review.md), and the non-blocking
reviewer nits recorded on the card after the independent ACCEPT of T-0579 and
T-0580. The owner accepted the redesign mockup on 2026-12-21 (T-0578), and
D-01..D-05 are implemented; this pass only closes the typography nits. It
preserves the D-02 palette, D-03 layout/viewport, D-04 states/motion/focus and
D-05 component/icon contracts.

## What changed

### Shared typography helpers (`crates/pdfxi-app/src/design.rs`)

- `TypeRole::strong_in(ui, text)` — a rich-text run at the role's size, line
  height and tracking, but with the SemiBold face. egui's own
  `RichText::strong` only changes the text colour (verified in
  `egui-0.33.3/src/widget_text.rs`: `strong` is consumed by
  `get_text_color`, never by font selection), so it never provided the weight
  DESIGN.md 4.2 asks of emphasised inline copy. Mono roles use the Medium mono
  face (the heaviest mono face registered); before the fonts settle the helper
  falls back to the default family, the same contract as `rich_in`.
- `typography::mixed_line_in(ui, runs, color)` — one `LayoutJob` for a line
  that mixes roles (for example prose plus a mono count). It stays a single
  widget, so the accessible text is exactly the concatenation of the runs,
  while each run keeps its own face, size, line height and tracking.
- `typography::face_is_accepted` / `face_is_valid` (`#[cfg(test)]` only) —
  run a face through the same sfnt check and `insert_font` path the real font
  set uses (or the check alone for non-static slices), so the corrupt-font
  negative test exercises the install path rather than a copy of it.

### Numeric/data typography

| Surface | Before | After |
| --- | --- | --- |
| `shell/side_panel.rs` storage line | one `Caption` (Geist) run | mixed line: "Library storage · " is `Caption`, the `{used} of {scale}` / `{used} (over {scale})` value is `MonoData` |
| `shell/bookmarks_panel.rs` "N bookmarks" | default `Body` | `MonoData` |
| `shell/side_panel.rs` Home "N recent documents" | default `Body` | `MonoData` for counted states; the zero state stays `Body` prose |
| `shell/side_panel.rs` thumbnail-list "Page N" | `Body` + colour-only strong | `MonoData` + SemiBold (Medium mono) |
| `shell/app_log_window.rs` time column | default `Body` | `MonoData` |

Intentionally left, recorded rather than changed: the print progress sentence
("Sending page N of M", a transient progress line), the app-log summary lines
("N line(s), M selected", status prose), import/rotate/split result sentences
and notification details. They are running prose with a number in it, not
dense data columns or count labels, so the mono-numeral rule does not require a
change and a mixed run would add noise.

### Inline emphasis weight

All 17 `.strong()` calls in the owned shell files now go through
`TypeRole::strong_in` with the role that was already in effect
(`Body` for normal copy, `Caption` for the app-log headings/level badge):
`app_log_window.rs`, `widgets.rs`, `comments.rs`, `dialogs.rs`, `signing.rs`,
`bookmarks_panel.rs`, `diagnose.rs`, `side_panel.rs`, `help.rs`,
`notifications.rs`. The text, colours and accessible names are unchanged; only
the face changes from the proportional Regular to the SemiBold family (or
Medium mono). `grep -n '\.strong()' crates/pdfxi-app/src/shell` now returns
nothing.

### Documentation

- [`docs/evidence/T-0579/review.md`](../T-0579/review.md) gets a short
  "Follow-up (T-0584)" section that links the checklist below.
- This file carries the explicit PASS/FAIL checklist.

## Card items, one by one

| # | Item | Resolution |
| --- | --- | --- |
| 1 | Storage byte counts `Caption` → mono; "N bookmarks" default `Body` → mono; scan dense counts | **PASS** — storage value run is `MonoData` (helper test `storage_line_paints_byte_counts_in_mono_data`, painted-run test `storage_label_paints_mixed_caption_and_mono_runs`), bookmarks count is `MonoData` (painted-font test `bookmark_count_paints_in_the_mono_data_face`), Home recent count (`home_recent_count_paints_in_the_mono_data_face`), the thumbnail page label (`thumbnail_page_label_paints_in_mono_medium`) and the app-log time column (`app_log_time_column_paints_in_the_mono_data_face`) are `MonoData` too; remaining prose-with-a-number sites are listed above as intentionally left |
| 2 | Inline `.strong()` stays regular weight → SemiBold | **PASS** — shared `TypeRole::strong_in`; 17 sites in 10 shell files; no `.strong()` remains in owned shell code; accessible text unchanged (same `&str`/`String` content); the properties-grid truncation test, tab-width test and full suite stay green |
| 3 | Corrupt-font fallback negative test; real egui DPI pass at 1.5/2.0; strengthen vacuous assertions | **PASS** — `corrupt_font_bytes_are_rejected_and_fall_back` rejects ≥13-byte bad-magic faces (tag guard), valid-magic faces with an empty/truncated directory, a full directory with out-of-range table records, and a directory without `head`/`hhea`/`maxp`/`cmap`; the two bundled faces still pass the same check through `insert_font`, and the fallback families lay out text in a real pass. `dpi_pass_resolves_real_font_metrics_and_the_body_floor` runs real 1.5x/2.0x passes, resolves role sizes and families from the live style, checks the laid-out 11 pt floor in points and asserts tabular mono widths. The pre-existing arithmetic DPI test is retained as a fast invariant beside the real-metrics check. |
| 4 | Explicit PASS/FAIL checklist vs DESIGN.md §4; reference from T-0579 | **PASS** — checklist below; link added to `T-0579/review.md` |
| 5 | `edit_tool.rs` two `.size(10.0)` | **LIMIT** — T-0558 still holds an active claim on `edit_tool.rs` (claim file confirmed at edit time), so lines 998 and 1032 are untouched; follow-up when the claim is released |
| 6 | `edit_tool.rs:899` cool blue literal | **LIMIT** — same active T-0558 claim; `Color32::from_rgb(0, 122, 204)` and its white stroke remain; follow-up when the claim is released |

## DESIGN.md section 4 checklist

Legend: PASS = checked in this task against code, tests or captures; LIMIT =
honest boundary recorded below.

| Rule | Result | Evidence |
| --- | --- | --- |
| 4.1 UI sans is Geist, fallback egui proportional, never Inter | PASS | `fonts_register_geist_and_jetbrains_mono_with_fallbacks`; no Inter anywhere |
| 4.1 Data mono is JetBrains Mono, fallback egui monospace | PASS | same test; `MonoData` resolves to `Monospace` in the real DPI pass |
| 4.1 Both OFL, bundled, registered through `FontDefinitions` in `apply`, fallbacks appended | PASS | existing registration test; `NOTICE` and `assets/fonts/README.md` from T-0579 |
| 4.1 Missing/corrupt font degrades with no error text in the UI | PASS by code inspection: `font_definitions` has no error channel and a rejected face adds no UI text; `corrupt_font_bytes_are_rejected_and_fall_back` proves the fallback families stay defined and usable |
| 4.1 Sizes in egui points, scale with DPI | PASS | `dpi_pass_resolves_real_font_metrics_and_the_body_floor` |
| 4.2 Exactly the ten roles with DESIGN sizes, line heights and weights | PASS | `type_scale_matches_the_design_contract` |
| 4.2 Body copy never below 11 pt | PASS | real laid-out height at 1.5x and 2.0x, not arithmetic |
| 4.2 "The 150% DPI check must show every label legible" | PASS for offscreen 150%/200%; LIMIT for a live OS-scaling check | captures below at 150% |
| 4.2 Numbers in dense contexts use the mono face with tabular figures | PASS on the changed surfaces; LIMIT overall | storage/bookmarks/Home/thumbnail/app-log time; tabular width equality asserted; uncounted prose sites listed above |
| 4.2 No serif in chrome or panels | PASS | only Geist, JetBrains Mono and egui default faces are registered |
| 4.2 Tracking: -0.01 em Display/Heading, neutral body, positive only Micro overlines | PASS | `type_scale_matches_the_design_contract`; the shell has no uppercase overline yet, so the Micro overline variant is not exercised (stated limit from T-0579, unchanged) |
| 4.2 Truncation: ellipsise with a tooltip, never wrap a toolbar label | PASS | existing tab minimum-width test and properties-grid truncation test stay green |
| Emphasised inline text is Body strong / weight 600 (4.2 row) | PASS | `inline_emphasis_uses_the_semibold_face_at_the_role_size`; `roles_resolve_to_the_expected_families` |

## Captures and vision review

Real offscreen frames of the shipped shell (software rasterizer through
`shell::shots`, synthetic fixtures only: `powerpoint-slides.pdf` with a seeded
273,000-byte storage total for the pages frames; the popup frames open
`microsoft-excel-2019-sample.pdf`, whose open records one "Document opened"
notification that the popup then reloads from the headless test path - the
`with_unread` rows seeded in memory are not what the popup displays) at 150%
DPI, saved under `docs/evidence/T-0584/screenshots/`:

| Capture | Logical size | Shows |
| --- | --- | --- |
| `light-typography-pages-1280x800.png` / `dark-...` | 1280x800 | storage line (mixed Caption + mono bytes), "3 bookmarks" mono, mono page labels, full chrome |
| `light-typography-pages-800x512.png` / `dark-...` | 800x512 | Pages drawer: mono "3 bookmarks", mono page label; the storage strip is intentionally absent in drawer mode |
| `light-typography-notifications-1280x800.png` / `dark-...` | 1280x800 | notification popup: SemiBold title, mono timestamp |
| `light-typography-notifications-800x512.png` / `dark-...` | 800x512 | same popup over the narrow shell |

Each of the eight images was opened and inspected with vision:

- The storage line reads "Library storage · 0.3 MB of 10.0 GB": the words keep
  the Geist caption and the two byte values are visibly JetBrains Mono with
  tabular digits; the same line is legible in dark.
- "3 bookmarks" and "0 bookmarks" paint in the mono face in both themes; the
  thumbnail page label "Page 1"/"Page 2" is mono and reads cleanly.
- The notification title "Document opened" is visibly heavier than the detail
  line below it, and the timestamp "2026-12-22 04:40 UTC" is mono.
- No clipping, overlap or truncation appeared at either width; the 800x512
  pages drawer shows the bookmark controls without the storage strip, which is
  the existing drawer behaviour, not a typography regression.

Limits of these captures: the software rasterizer is not a GPU-backed live
window, so sub-pixel shaping can differ slightly; 100% DPI is a stated host
limit from DESIGN.md 8.2, and the captures exercise 150% (plus the design test
suite's 2.0 px/pt pass); no real-input journey was rerun for this
typography-only change.

## Tests and checks

New or strengthened tests (all in `design::tests` unless noted):

- `corrupt_font_bytes_are_rejected_and_fall_back` (strengthened: ≥13-byte
  bad-magic inputs, structurally corrupt or truncated directories, out-of-range
  table records, missing
  required tables, real bundled faces accepted)
- `dpi_pass_resolves_real_font_metrics_and_the_body_floor` (strengthened: the
  floor is now asserted in laid-out points, not as `height * ppp` against
  `11 * ppp`)
- `inline_emphasis_uses_the_semibold_face_at_the_role_size`
- `mixed_role_line_keeps_one_text_and_each_run_font`
- `storage_line_paints_byte_counts_in_mono_data` (`shell::side_panel` tests,
  the run helper)
- `storage_label_paints_mixed_caption_and_mono_runs` (`shell::side_panel`
  tests, the painted label's two section fonts)
- `home_recent_count_paints_in_the_mono_data_face` (`shell::side_panel` tests)
- `thumbnail_page_label_paints_in_mono_medium` (`shell::side_panel` tests)
- `bookmark_count_label_is_singular_at_one` (`shell::bookmarks_panel` tests,
  text only - the singular/plural behaviour predates the role change)
- `bookmark_count_paints_in_the_mono_data_face` (`shell::bookmarks_panel`
  tests, the painted font)
- `app_log_time_column_paints_in_the_mono_data_face` (`shell::app_log_window`
  tests)

The painted-font tests read the shapes of the last real frame
(`shell::shots::painted_text`) and assert the actual section font of the
widget, so reverting any of the role changes turns them red; the string-only
test cannot make that claim on its own.

Results on this working tree:

- `cargo test -p pdfxi-app --features ui,pdfium --lib` —
  **1520 passed, 0 failed, 6 ignored**, exit 0
  (`target/integration/T0584-lib-tests.log`).
- `cargo test -p pdfxi-app --features ui,pdfium --lib -- design::tests` —
  **56 passed, 0 failed**, exit 0.
- `cargo clippy -p pdfxi-app --all-targets --features ui,pdfium -- -D warnings` —
  exit 0.
- `cargo fmt --all --check` — clean after formatting.
- Capture run: `cargo test -p pdfxi-app --features ui,pdfium --lib --
  ui::shell::shots::typography_followup_pictures` with `PDFXI_SHOTS` set to a
  scratch folder — **1 passed**, exit 0, eight frames written and converted to
  PNG.

## Memory

`repo_memory.py check .` after the change reported one `source-changed`
warning: `egui-test-harness-lessons`, because `shell/widgets.rs` changed. The
note's claims (kittest single-frame click, Ctrl+C as `Event::Copy`, ScrollArea
sizing, posted-drag frames, AccessKit journey names) were re-read against the
current sources and are unchanged; only the hash drifted. The note was
refreshed through the reviewed helper (`propose --origin observed-result
--review-reference "T-0584 D-01 typography follow-up ..."`, then `apply
--reviewed`), `docs/memory/provenance.json` was regenerated by the helper, and
the T-0584 `owns` list was extended with both paths before re-claiming. A fresh
check now reports `source_changed: 0`, `findings: []`, `count: 25`.

## Review round 2 (2026-12-22)

The independent Reviewer returned **CHANGES REQUESTED** (card comment
`mxy8l633-4-8ba8ft`). Both blocking findings and the non-blocking items are
addressed:

1. **Corrupt-font validation (blocking).** `looks_like_font` now validates the
   sfnt offset table and table directory instead of only the magic tag: the
   table count must be sane, every table record must fit inside the file, the
   directory must carry `head`, `hhea`, `maxp` and `cmap`, and a TrueType
   collection is validated through its first font. The test now covers
   ≥13-byte bad-magic input (only the tag guard rejects it), valid-magic but
   empty/truncated directories, out-of-range table records, a directory with no
   required table, and the two real bundled faces through `insert_font`.
2. **Role-change tests (blocking).** New painted-font tests read the shapes of
   the last real frame and assert the actual section fonts for the bookmarks
   count, the Home recent count, the thumbnail page label, the app-log time
   column and the storage label's mixed runs, so each role change now has a
   test that fails without it. The singular/plural string test is kept but no
   longer cited as evidence for the mono role.
3. **Popup fixture wording.** The capture description now says what the frames
   actually show: the popup reloads the headless test store and displays the
   "Document opened" record written when the fixture was opened, not the
   `with_unread` rows seeded in memory.
4. **No-error-text claim.** The checklist row is now a code-inspection PASS
   with accurate wording; the font set has no error channel and adds no UI
   text.
5. **DPI wording.** The test comment and evidence say "laid-out points against
   the resolved 11 pt floor"; `height * pixels_per_point` was removed because
   it cancels the pixels-per-point on both sides.

No shell UI changed in this round, so the committed captures still match the
drawn surfaces and were not regenerated.

## Limits and follow-ups

- `shell/edit_tool.rs` items 5 and 6 (two `.size(10.0)` calls at lines 998 and
  1032, and the cool blue literal at line 899) are blocked by the active T-0558
  claim and are tracked on the card for a later pass.
- Live OS-level DPI switching and a real-input visual journey were not rerun;
  the offscreen suite covers 150% and 200%.
- The Micro overline positive-tracking variant remains unexercised because the
  shell has no uppercase overline yet.

## Status

**Independent Reviewer ACCEPT on 2026-12-22** (session
`ses_d63ea6c93ffeqGNMA7quvStLlo`), with non-blocking notes only. All round-1
and round-2 blocking and non-blocking findings are resolved across `00a72fd`
and `eedbd92`; the final suite is 1520 passed, 0 failed, 6 ignored. The
remaining non-blocking notes are recorded on the card for later passes; this
closure changes no code.
