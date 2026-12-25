# TASK-143 epic closing record: Windows 0.1.18 follow-up

Epic `mxzl0y6e-0-g70w69` (TASK-143, app-wide and frontend review findings) is complete. All
106 subtasks are Done with an independent Reviewer ACCEPT on the card.

- The first 83 subtasks (TASK-143a, TASK-143b, BUG-143 to BUG-223) are recorded in
  [summary.md](summary.md).
- Follow-ups: TASK-144 (README and push), TASK-145 (tests on Linux and without sound),
  TASK-146 and TASK-147 (0.1.17 releases for macOS and Linux), TASK-148 (remaining GitHub test
  failures), BUG-224 to BUG-229 (Find, Redact clean report, shortcut timing, Apply text,
  unnamed Tools panel control, installed-app test writing the real settings), then TASK-149
  and BUG-230 to BUG-240.
- The Windows release TASK-149 publishes 0.1.18:
  <https://github.com/chucky747/pdfxi/releases/tag/v0.1.18> (release 496741495,
  2026-12-25T00:07:53Z) for Windows x64. Tag `v0.1.18` is annotated object
  `dee5bb873bd4e36c2fd5a707e12901fd180c6682`, peeling to approved commit
  `9196a004863de8cd88190c1d38e70fba789c2a54`. Assets: `pdfxi-setup-0.1.18-windows-x86_64.exe`
  (SHA-256 `ac09421bc347b9b36e087d111769b406433b33f85e19cb9373b13058eee41630`),
  its `.sha256` (`65e2839bbcf56ebc86e7d73c0045a881f125d0b4e6ef257a5aa4897b05b0f389`) and
  `manifest.json` (`c948dbb0a4cb38a279f6fcdc3460c1d5b142e10a73a2c5a0fb0660818b2f67bc`),
  `NotSigned`, published after the owner's explicit approval. Fixes after 0.1.17: the
  `pdfxi text`/`pdfxi search` password message, BUG-228, BUG-229, BUG-230 to BUG-240 (Edit
  text exact lines and visible Apply, small-window lists/tabs/tab strip/cards, App log,
  password Cancel, exact Redact letters with letter-by-letter verification and plain refusal,
  Redact message shown in view, shared content kept).
- Full evidence, visual checklists, fresh and installed-app screenshots, stated limits and
  the qualification record are in
  [docs/evidence/T-0619/review.md](../T-0619/review.md) and
  [qualification.json](../T-0619/qualification.json).

## Verification on the final tree

- `cargo xtask verify` exit 0: [verify-final.log](verify-final.log) (run with
  `RUST_TEST_THREADS=6`; another project's CPU benchmark on this machine made tight timing
  tests flake at full parallelism, noted in T-0619 review.md; no program file changed since
  9196a00).
- `cargo xtask goal-verify --all` exit 0 on the clean tree at the closing commit:
  [goal-verify-final.log](goal-verify-final.log).
- `delivery_check` ok: [delivery-closing.json](delivery-closing.json).

## Limits and findings

- Release limits stay as disclosed: `NotSigned` (SmartScreen may warn), setup tested with
  `TEMP`/`TMP` redirected, uninstall through Windows Settings not tested, one Windows 11 x64
  computer. The smoke journey `bug-003-auto-ocr` now accepts a finished OCR as well as the
  transient progress label; unit tests cover the label and Cancel control. 0.1.18 stays
  installed on this computer as the owner chose.
- Cleanup: `scripts/clean-target.ps1 -DryRun`, then without `-DryRun`, removed about 22 GB
  (target/debug, old lanes, target/e2e, target/doc, target/tmp); withdrawn candidate builds
  (T0619-1ef8ec0, T0619-f641a45) and `artifacts/temp` were removed. Finding to report:
  `target/integration` remains about 209 GB because clean-target keeps the newest verified
  build; `target/lanes` holds about 4.9 GB from other lanes and a few locked temp files under
  `target/tmp/installer-test` could not be removed without an owner action.
