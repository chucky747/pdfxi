# T-0567 — Repository memory corrections

The migration in `f4d5242` carried forward the unsigned-build assumption
and a four-status summary. Fourteen source fingerprints across nine notes
also predated changes to the files they described. The memory checker
reports changed sources even when it exits zero, so inspect the findings.

Acceptance checks:

- Compare the signing link and note with `orchestration/blockers/T-0202-code-signing.md`,
  `docs/evidence/release/T-0547.md` and `docs/evidence/T-0557/package.log`.
  Local self-signing does not confer public trust or sign a build made
  without a certificate.
- Compare `feature-status-honesty` with `ALLOWED_STATUS` and `meets_parity`
  in `xtask/src/main.rs`. Seven tracking statuses are valid; only verified
  and replaced count toward parity. No product feature status changes.
- Run `repo_memory.py check` and inspect the findings, note hashes, source
  hashes and index links. Run `cargo xtask verify`. Results and independent
  review belong on card `mxr64xnb-9-146n8l`.

## Results — 2026-12-17

At `f4d5242`, `repo_memory.py check` returned `source_changed: 14`
across nine notes. After reviewed updates and the signing-note rename:

```text
repo_memory.py check: exit 0
count: 17
findings: []
source_changed: 0
review_required: 0
unresolved_claims: 0
incomplete: 0
retired: 1
links and hashes OK: 17 active 61 sources
cargo xtask verify: VERIFY OK (exit 0)
```

For each active entry in `provenance.json`, I checked that `MEMORY.md`
links its file and compared the SHA-256 of the note and every cited source
with the recorded hashes. The retired signing ID is not an active link:
`lifecycle.json` redirects it to `packaging-and-code-signing`.

The recorded 0.1.16 release was locally self-signed; the fresh audit
package skipped signing. Neither establishes public trust. The seven
tracking states match `ALLOWED_STATUS`. The first review requested an
explicit distinction between tracking and acceptance: deferred P3 rows
fail AC-04 just like any other deferred row.
