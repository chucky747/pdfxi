# T-0574 — Refresh release publication memory notes

Refreshed both release-publication memory notes after T-0573 was independently
accepted, using only the reviewed `repo_memory.py` propose/apply path. No
manual edit was made to `MEMORY.md`, notes or `provenance.json`.

## What changed

- `docs/memory/release-preflight.md` (note hash
  `1d738f48c8237d8cd6a4d47d9d38f62a642ea41113cd2f6a8bcbc5bf0df1becc`):
  now states `scripts/release.ps1 -Publish` is legacy/superseded; documents
  `scripts/publish.ps1` as the single guarded publication path; records the
  `origin/main` prerequisite, `manifestSha256` qualification binding, current
  45-PASS synthetic safeguard suite, existing `0.1.16` notes, stale-candidate
  status after README edits and open final-release gates. Removed the outdated
  statements that only `-Publish` can write and that `docs/releases/0.1.16.md`
  is absent.
- `docs/memory/publication-safeguards.md` (note hash
  `9d249f382f94373cbe6b137e3ff3b9f16f1f4afc180b584afa3e6e4b4f753090`):
  records the single documented guard, `origin/main` prerequisite, T-0573
  negative tests, updated source hashes and current open gates.
- `docs/memory/provenance.json`: refreshed by the reviewed helper with new
  note hashes, review references and source hashes (`docs/evidence/T-0571`,
  `docs/evidence/T-0573`, `docs/releases/windows.md`,
  `docs/releases/publication.md`, `scripts/publish.ps1`,
  `scripts/tests/test-publish.ps1`, existing sources).
- `MEMORY.md`: unchanged by helper (index links valid). The
  `release-preflight` index line keeps its original short description; the
  note's own target title is now "publish only an approved verified draft".

## Checks

```text
python repo_memory.py check .
exit 0, count=21 findings=0 source_changed=0 unrecorded=0 pending_generation=null
evidence: target/integration/T0574-memory-check.log
```

```text
. ./scripts/env.ps1 -Lane integrator
cargo xtask verify
exit 0, VERIFY OK (target/integration/T0574-verify.log)
```

The repo memory check was 4 warnings before this refresh (`publication-safeguards`
3 sources changed, `release-preflight` windows.md changed); it is now clean.
No real GitHub write, tag, draft, release or archive occurred. T-0572 remains
Todo awaiting explicit owner approval and the final qualification gates.

## Independent review

Independent Reviewer checked commit `05532a635909a3bdce3c5a0f72bb1ea9610d7045`
and returned **ACCEPT** with no blocking defects. Verified note content versus
current docs/tests, provenance note/source hashes against
`target/integration/T0574-memory-check.log`, clean summary (count 21, findings
0, source_changed 0, unrecorded 0, pending_generation null), `VERIFY OK` in
`target/integration/T0574-verify.log`, intact blocker record, no `v0.1.16` tag
and no GitHub write. Reviewer noted the task status would flip to verified in
this post-ACCEPT commit and that read-only review relied on the helper's hash
check output. Card `mxtq0dtn-4o-4zzczz` moved to Done after acceptance.
