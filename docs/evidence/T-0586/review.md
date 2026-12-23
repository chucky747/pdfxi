# BUG-154 — Convert output collisions

Previously `report.html` implicitly targeted `report.pdf`, even when that
name belonged to another open document. Convert now suggests an unused sibling,
checks the open tab keys and uses exclusive creation at write time. There is
no overwrite path. The native picker returning `None` preserves the suggestion.

`conversion_preserves_the_open_sibling_and_late_collisions` opens a synthetic
PDF, loads the same-stem HTML, cancels the selection, attempts the open name,
then simulates a file arriving at the suggested path. It checks both original
byte sequences before creating a fresh PDF. The shared output test exercises a
hard link to an existing file. No system picker was opened.

## Review revision — 2026-12-23

Standard: [PDFXI design system](../../design/DESIGN.md), sections 3–6.
With `PDFXI_CONVERT_SHOTS` pointing at an empty scratch folder,
`cargo test --offline --locked -p pdfxi-app --features ui,pdfium --lib convert_collision_pictures`
exited 0. The real viewer frame ran offscreen, with synthetic HTML and PDF
files. Only the displayed directory was replaced with `Reports`. These are
unscaled dialog crops, light above dark, suggestion/open/existing left to right:
[640 × 760](convert-640.png) and [1200 × 760](convert-1200.png).

| Check | Result across both widths and themes |
| --- | --- |
| Typography | PASS. Strong heading, smaller format description, clear source and output text. |
| Spacing and alignment | PASS. Output, chooser and error align at the left inset. The error expands the window vertically without covering Convert. |
| Colour and contrast | PASS. Dark red on the light surface, pale red on dark. The error uses the theme's danger token, not colour alone. |
| States and recovery | PASS. `report.html` stays listed. `report (2).pdf` appears only as the free suggestion. Each error explains its own cause and directs the reader to choose a new name; Choose output remains available. |
| Wrapping and bounds | PASS. Help wraps within the scroll area; the full names, messages, Remove and Convert fit without clipping. |

Limits: no system picker or installed-window interaction. An open path is
identified by its normalized name and resolved parent, not by file identity
after deletion. An alternate spelling of a deleted path might be treated as
new; exclusive creation still protects existing files. The writer checks open
tabs before creating directories. It warns about possible partial new files
on I/O failure rather than deleting a path another process might now own.
