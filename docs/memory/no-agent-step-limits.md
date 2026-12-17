---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"no-agent-step-limits","title":"Project agents carry no step limit","tags":["migrated-memory","agents","owner-decision","opencode"],"kind":"decision","updated":"2026-12-17","verified":"2026-12-17","sources":[".opencode/agents/orchestrator.md"],"origin":"user-instruction","review":{"basis":"user-instruction","reference":"Owner request 2026-12-04, card mx9g9bnn-0-6sl97p (epic mx89oqtc-0-5d1fv1); migrated from veyra-core memories/inbox/2026-12-04-pdfxi-agent-step-limits-dbdad6af.md","reviewedAt":"2026-12-17"},"claims":[{"id":"no-steps-frontmatter","type":"decision","status":"active","evidence":[".opencode/agents/orchestrator.md"],"review":{"basis":"user-instruction","reference":"Owner request 2026-12-04, card mx9g9bnn-0-6sl97p","reviewedAt":"2026-12-17"}}]}
---

On 2026-12-04 the owner asked that no agent have a step limit (card
`mx9g9bnn-0-6sl97p`, epic `mx89oqtc-0-5d1fv1`). The project agents in
`.opencode/agents/*.md` had `steps:` frontmatter between 40 and 200; all of it
was removed. Do not add `steps:` back to an agent file. No global agent, plugin
agent or `opencode.json` sets a limit either.

To check: reload with `opencode api post /api/location/reload`, then read the
resolved agents with `opencode debug agents`. On 2026-12-17 a search of
`.opencode/agents/*.md` found no line starting with `steps:`.

This replaces the older practice of dispatching workers in small rounds because
of a per-run step cap. Small, verifiable rounds are still good practice, but
the cap is gone.

Migrated on 2026-12-13 from the old memory store (inbox note
`2026-12-04-pdfxi-agent-step-limits-dbdad6af.md`).
