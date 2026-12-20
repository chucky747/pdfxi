---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"interfence-agent-skills-installed","title":"Nine interfence-engine design skills installed project-locally under .opencode/skills","tags":["opencode","skills","design","frontend","project-config","provenance"],"kind":"decision","updated":"2026-12-20","verified":"2026-12-20","sources":[".opencode/skills/brandkit/SKILL.md",".opencode/skills/brutalist-skill/SKILL.md",".opencode/skills/gpt-tasteskill/SKILL.md",".opencode/skills/image-to-code-skill/SKILL.md",".opencode/skills/output-skill/SKILL.md",".opencode/skills/redesign-skill/SKILL.md",".opencode/skills/soft-skill/SKILL.md",".opencode/skills/stitch-skill/SKILL.md"],"origin":"user-instruction","review":{"basis":"user-instruction","reference":"User request 2026-12-20: install only brandkit, brutalist-skill, gpt-tasteskill, image-to-code-skill, output-skill, redesign-skill, soft-skill, stitch-skill and taste-skill from https://github.com/jtmb/interfence-engine/tree/main/.agents/skills in this project","reviewedAt":"2026-12-20"},"claims":[{"id":"nine-interfence-skills-project-local","type":"decision","status":"active","evidence":["docs/evidence/T-0575/review.md"]},{"id":"only-named-interfence-skills-installed","type":"observation","status":"active","evidence":["docs/evidence/T-0575/review.md"]}]}
---

On 2026-12-20 the nine requested design/frontend skills were installed into
this project at `.opencode/skills/` from
`jtmb/interfence-engine` `.agents/skills` at commit
`f2d04f5e33746432064fc5daf5a31abe667d1ffa`: `brandkit`, `brutalist-skill`,
`gpt-tasteskill`, `image-to-code-skill`, `output-skill`, `redesign-skill`,
`soft-skill`, `stitch-skill` and `taste-skill`.

Only those nine skill directories (10 files, including `stitch-skill/DESIGN.md`)
were installed; no other remote skills, `SKILL-INDEX.md`, global skill
directories or `opencode.json` entries were added. Project `.opencode/skills`
is auto-discovered by OpenCode and took precedence without a restart; all nine
IDs appeared in the live available-skills list immediately after install.

The downloaded files are text-only markdown with valid `name`/`description`
frontmatter and no scripts, absolute paths, usernames, credentials or assumed
local runtimes. Exact source commit, file SHA-256 hashes, scope and audit
results are in `docs/evidence/T-0575/review.md`. Re-install or update only the
named directories from the pinned source and refresh the hashes and this note
through the reviewed memory path.
