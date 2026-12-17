# T-0564 — remove repository-local subagent definitions

Date: 2026-12-16. Owner request: "delete all other subagents in this repo. use
global subagents only. add this as a task." Card `mxqv6lm1-6-6su1zc`.

## Change

Deleted the 13 repository-local subagent files from `.opencode/agents/`:

`docs-writer.md`, `integrator.md`, `lane-app.md`, `lane-author.md`,
`lane-automation.md`, `lane-convert.md`, `lane-core.md`, `lane-forms.md`,
`lane-qa.md`, `lane-render.md`, `lane-security.md`, `memory-librarian.md`,
`reviewer.md`.

Kept `.opencode/agents/orchestrator.md` — it is `mode: primary`, not a
subagent, and is still required by `opencode.json` `default_agent:
"orchestrator"` and `xtask`'s `REQUIRED_M0_PATHS` (`.opencode/agents/orchestrator.md`).

Updated repository guidance to point at global subagents only:
- `AGENTS.md` read order item 7
- `RULES.md` source-of-truth item 7, Reviewer workflow wording, the subagent
  model restriction replaced with global-subagents-only guidance, and the
  memory protocol pointer to the global `Memories` subagent
- `KANBAN-WORKFLOW.md` Reviewer wording
- `.opencode/agents/orchestrator.md` Loop and Rules now dispatch to the global
  `general`, `Explore`, `Docs`, `Reviewer` and `Memories` subagents instead of
  the deleted local lane leads, `reviewer`, `integrator` and `memory-librarian`
- `docs/PLAN.md` role table and worker note, `docs/ORCHESTRATION.md` model
  section, and `docs/MEMORY.md` memory-owner wording updated to the global
  subagents only

## Verification

`opencode-cli debug agents` after deletion lists only global/built-in
subagents plus primary agents (no `lane-*`, local `reviewer`, `docs-writer`,
`integrator` or `memory-librarian`):

```text
id           name         mode
assistant    assistant    primary
build        Build        primary
compaction   Compaction   primary
Docs         Docs         subagent
explore      Explore      subagent
general      General      subagent
human-tester human-tester subagent
inbox-sorter inbox-sorter subagent
Memories     Memories     subagent
orchestrator orchestrator primary
plan         Plan         primary
Reviewer     Reviewer     subagent
summary      Summary      primary
title        Title        primary
```

`.opencode/agents/` now contains only `orchestrator.md`.

`cargo xtask verify` on the final tree (exit 0, `VERIFY OK`) is recorded in
`verify.log`.

## Review history

The first independent Reviewer pass requested changes: the retained primary
`orchestrator.md` still told the orchestrator to dispatch to the deleted local
subagents, `docs/PLAN.md` still listed them, the `T-0557/package.log` mojibake
line was still present, and this evidence file assumed the verdict up front.
All were fixed above and in `docs/evidence/T-0557/package.log`; the re-review
verdict is recorded on the card.
