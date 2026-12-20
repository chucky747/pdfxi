---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"build-cleanup-rules","title":"Clean up after yourself and keep one build per lane; use clean-target.ps1","tags":["migrated-memory","disk","build","cleanup","owner-decision"],"kind":"decision","updated":"2026-12-19","verified":"2026-12-19","sources":["RULES.md","scripts/clean-target.ps1","docs/evidence/qa/T-0492.md"],"origin":"user-instruction","review":{"basis":"user-instruction","reference":"Owner request 2026-12-10, card mx89q2wv-1w-hp9bsl (T-0492), rules in RULES.md section 5; migrated from veyra-core memories/inbox/20261211-pdfxi-target-cleanup-d9ca0404.md","reviewedAt":"2026-12-17"},"claims":[{"id":"clean-up-before-reporting","type":"decision","status":"active","evidence":["RULES.md"],"review":{"basis":"user-instruction","reference":"Card mx89q2wv-1w-hp9bsl","reviewedAt":"2026-12-17"}},{"id":"one-build-per-lane","type":"decision","status":"active","evidence":["RULES.md","scripts/clean-target.ps1"],"review":{"basis":"user-instruction","reference":"Card mx89q2wv-1w-hp9bsl","reviewedAt":"2026-12-17"}},{"id":"never-delete-another-lanes-target","type":"tested-lesson","status":"active","evidence":["RULES.md","docs/evidence/qa/T-0492.md"]}]}
---

On 2026-12-10 the owner approved deleting old PDFXI build output except the
newest working build, and asked for two standing rules (card
`mx89q2wv-1w-hp9bsl`, task T-0492). Both now live in `RULES.md` section 5:

- **Clean up after yourself.** A task is not done while its own build caches,
  scratch logs, temporary extracts, one-off scripts, screenshots or downloads
  are still on disk. Keep evidence (`docs/evidence/`, cited `*-out` folders,
  logs) and the newest verified build.
- **Do not leave lingering builds.** One build per lane in
  `target\lanes\<lane>`, removed when that lane's work is verified. No second
  target directory per task, no leftover `target\debug` or `target\release-*`,
  and no lane junction pointing at a build on another drive.

Before finishing a campaign run `scripts\clean-target.ps1 -DryRun`, then run it
without `-DryRun`. The script keeps `target\integration` (the newest verified
build), `target\tools`, `target\package`, every `*-out` folder and every log;
it refuses while cargo runs or when `target` is a junction, and never follows a
junction. A `target\` above about 170 GB, or one lane above about 20 GB, is a
finding to report.

Why: the 2026-12-10 cleanup took `target\` from 422.55 GB to 160.68 GB after D:
had run out of space (recorded in `docs/evidence/qa/T-0492.md`). Earlier sessions
had hit 0 bytes free mid-build. Tested lesson from those incidents: when space
runs out, remove only your own lane's regenerable output; never delete
another lane's target or `target\integration`.

Migrated on 2026-12-13 from the old memory store (inbox notes
`20261211-pdfxi-target-cleanup-d9ca0404.md`, `2026-12-06-epic-0-1-16-closeout.md`,
`2026-12-06-T-0534-docs-gate.md`).

Revalidated on 2026-12-19 against `RULES.md` section 5 and `scripts/clean-target.ps1`; only the bounded-fuzz wording in `RULES.md` changed since the prior review, with no change to these cleanup rules.
