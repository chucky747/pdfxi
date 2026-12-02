# TASK-038 - hands-on check of installed 0.1.11

- Date: 2026-12-02. Build: installed viewer SHA-256 `A7078F29...041A9C`, HEAD `a1bb177`.
- Who: the Opus 5.5 agent, with real mouse and keyboard input (SendInput) in the
  viewer window the owner already had open. The owner asked for this run to count
  as the human check. No person ran these steps.
- Files: throwaway copies only. The committed `annotated.pdf` fixture is unchanged
  (SHA-256 starts `8544F96F`). Signing used the public test certificate.
- Screen: 3840x2160 at 150%, dark theme, window maximised.

Real input reached the canvas (`foreground=True`). The "pointer input is impossible
on this host" premise of ADR 0015 and `orchestration/blockers/T-0401.md` did not hold
for this session.

## Results

| Item | Result | What was seen |
|---|---|---|
| Comment cue | PASS | crosshair and ghost over the page, arrow over the toolbar; note landed at the click |
| Short / long comment | PASS | `OK` readable; 144 characters shortened with an ellipsis; full text on hover |
| Move | PASS | 376 x 276 px drag moved the note 179.05 x 131.43 pt (2.1 px per pt); kept after close and reopen |
| Tiny wiggle | PASS | 2 x 1 px: no move, no unsaved mark |
| Select + Delete | PASS | only the selected note went |
| Reply row | PASS | Resolved on/off and Delete changed only the reply |
| Reply moves with parent | PASS | both rects matched after the drag |
| Signature preview + click | PASS | typed and drawn landed under the pointer; preview stayed on the page |
| Signature drag / reopen / Delete | PASS | typed stamp and drawn ink |
| Image signature | PARTIAL | opaque PNG placed, not draggable as documented; transparent PNG refused (BUG-041) |
| Toolbar clicks while placing | PASS | thumbnail, Next, Previous, Comments placed nothing; Esc disarmed |
| `/Rotate 90`, CropBox, both | PASS for position | notes and signatures landed and dragged correctly; signature reads sideways (BUG-042) |
| F1, also from a text field | PASS | Help opened both times |
| Help from Place signature | PASS | right topic, card stayed open, click inside Help placed nothing |
| Request signature, opened and again | PASS | Recipient email in view and focused both times |
| Find | PASS | `orchestra`, `1 of 1` with the box focused (see BUG-043) |
| Edit text on a drawn highlight | PASS | refused, highlight intact, file bytes unchanged |
| Edit PDF drag released on the toolbar | PASS for not sticking | drag ended; move refused with a message, so a committed move was not seen |
| Signed file: drag, Delete key, panel Delete | PASS | refused; `sign verify` reports valid, `appended: false` |
| Signed file: panel Resolved | FAIL | accepted, file changed, E-signed badge gone (BUG-040); undone, not saved |

Not covered: rotations 180/270, missing or repeated annotation names (BUG-020,
BUG-033), a note over a form field (half of BUG-023), signature notes from older builds
(part of BUG-022), and code review of T-0453/T-0454.

New findings: BUG-039 to BUG-047 in `docs/bugs/TRACKER.md`.
