---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"assistant-through-local-opencode","title":"The AI Assistant uses the user's own OpenCode service, locked down, grounded by a bounded excerpt (ADR 0011, 0013)","tags":["migrated-memory","adr","assistant","opencode","privacy","security"],"kind":"decision","updated":"2026-12-13","verified":"2026-12-13","sources":["docs/decisions/0011-ai-assistant-through-opencode.md","docs/decisions/0013-assistant-document-grounding-fallback.md"],"origin":"unknown","review":{"basis":"unknown","reference":"Accepted ADRs 0011 (after T-0250/T-0251) and 0013 (after T-0253/T-0254); migrated from veyra-core memories/projects/opencode-work DECISIONS.md and inbox 2026-11-20-adr-0013-grounding.md","reviewedAt":"2026-12-13"},"claims":[{"id":"backend-is-local-opencode","type":"decision","status":"active","evidence":["docs/decisions/0011-ai-assistant-through-opencode.md"]},{"id":"deny-all-session","type":"decision","status":"active","evidence":["docs/decisions/0011-ai-assistant-through-opencode.md"]},{"id":"bounded-excerpt-grounding","type":"decision","status":"active","evidence":["docs/decisions/0013-assistant-document-grounding-fallback.md"]}]}
---

ADR 0011 (accepted after T-0250/T-0251): the Assistant's backend is the user's
own local OpenCode service (pinned to 2.3.x when accepted), with switchable
providers and a client-MCP connection. Security rules:

- The session permission ruleset denies everything except five read-only
  document tools. The read-back must match exactly, or the session is deleted.
- A service whose `/api/info` is not the supported version is refused before
  any session is created.
- The service secret stays in memory and never reaches a log.

ADR 0013 (accepted after T-0253/T-0254): grounding is a bounded, fenced prompt
excerpt (24,000-character cap, page list, truncation marker, fence terminator
neutralized). It is sent only when the user presses Ask, and never before the
first Ask. The deny-all session stays locked. In service 2.3.2, client-MCP
tools were listed but not exposed to the model, so the `pdfxi_*` tools are not
active in the UI turn. Privacy (SEC-013) evidence is therefore read against
the locked session plus the excerpt, not against tool calls. `BudgetedTools`
remains a library capability only.

Re-read both ADRs before changing the service version pin or tool exposure:
the 2.3.2 behaviour was an observation about that version.

Migrated on 2026-12-13 from the old memory store (DECISIONS.md, PROJECT.md,
inbox `2026-11-20-adr-0013-grounding.md`).
