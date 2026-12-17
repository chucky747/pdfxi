# T-0561 — requirements vs release, setup, feature claims and evidence

Date: 2026-12-16. Card `mxqgwosx-a-lwa0eu`. Solo review (no subagents).

## Ranked findings

1. **BUG-135 (medium, fixed T-0553)** — README named 0.1.10, install guide
   0.1.9, and the feature summary counted statuses that drifted from the
   canonical matrix. Current tree: README/FEATURES state 146 rows, 142
   verified (58 gui, 84 cli), 3 replaced, 1 deferred, name 0.1.16 packages and
   the local self-signed certificate.
2. **BUG-136 (high, fixed T-0553)** — `xtask goal-verify --all` accepted a
   deferred row while milestone verification required verified/replaced. Both
   now use `meets_parity()`; full goal verification still exits 1 on deferred
   PLAT-002, which is the honest result under AC-04.
3. **BUG-139 (high, fixed T-0556)** — `rust-toolchain.toml` pinned the Windows
   GNU channel, breaking plain cargo on Linux/macOS. Channel is now `stable`;
   Windows GNU stays selected by `scripts/env.ps1` and the bootstrap default
   host; `SETUP.md`, `docs/PLATFORMS.md` updated.
4. **PLAT-002 / AC-04 remains unmet (open, card `mxql0304-5r-a8w7c6`)** — full
   goal verification cannot be green while PLAT-002 is deferred; this is
   documented in `docs/evidence/T-0553/full-goal.log` and `orchestration/blockers/T-0553.md`.
   Linux/macOS probe results are tracked under T-0555.

## Current verification

- `cargo xtask features verify` exit 0: `FEATURES OK: 146 rows, 142 verified
  (58 gui, 84 cli)` (`requirements.log`). The three `tests` entries that are
  commands rather than test citations are skipped with a warning (PLAT-001
  package/install, PLAT-002 workspace check).
- `cargo xtask docs` exit 0 (T-0556 `checks.log`).
- `scripts/package.ps1 -OutputDir target/package-t0555` exit 0 (T-0557
  `package.log`); fresh 0.1.16 portable zip sha256 `6a8fab6b…`, installer
  sha256 `f7e67d22…`, both match their sidecars; README/FEATURES names agree.
  The fresh audit package was unsigned (`SIGNING skipped` in `package.log`),
  unlike the recorded signed 0.1.16 release build which uses a local
  self-signed certificate.
- `docs/evidence/T-0557/review.md` records the fresh package, install and
  desktop shortcut.

## Limits

- AC-01 (fresh machine bootstrap) and AC-10 signing with a real certificate
  are not re-proven here; the recorded 0.1.16 build uses a local self-signed
  certificate while the fresh audit package is unsigned as noted above.
  AC-05 performance budgets and AC-09 orchestration evidence are part of the
  full gate, not re-run by this audit. Reviewer acceptance is recorded on the
  card.
