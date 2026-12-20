# T-0575 — Install selected interfence-engine skills in project

Status: installed, verified and independently ACCEPTed on 2026-12-20; a
Reviewer portability finding in this evidence file was fixed before final
ACCEPT (verdict recorded on card `mxwgz1w5-0-aovzd9`).

## Source and scope

Source repository: `https://github.com/jtmb/interfence-engine`, path
`.agents/skills`, commit
`f2d04f5e33746432064fc5daf5a31abe667d1ffa`.
Installed into this project's `.opencode/skills/` (OpenCode project source,
auto-discovered per OpenCode docs).

Only the nine requested skills were downloaded and installed; all other remote
skills (`artifact-delivery`, `github-operations`, `imagegen-frontend-mobile`,
`imagegen-frontend-web`, `minimalist-skill`, `opencode-playwright-setup`,
`strata-benchmark`, `strata-repository`, `strata-runtime`, `testing-skill`,
`websearch`) and `SKILL-INDEX.md` were not downloaded or installed. No global
skill directory was touched and no `opencode.json` change was needed.

Downloaded 10 blobs for the nine skills (all files present in each remote
skill directory; `stitch-skill` has `SKILL.md` plus `DESIGN.md`). Each download
matched its GitHub tree blob SHA-1 and was re-verified by SHA-256 after
installation:

```text
brandkit/SKILL.md            15992 bytes sha256=b0c4837e1bd140ca816ae54948754ddd2ac1e2a4d3619363777a80caf00b2ede MATCH
brutalist-skill/SKILL.md      8456 bytes sha256=fffbaac8597f07679e9d87145533567658aedba3b5eca6f16a7075a333048caa MATCH
gpt-tasteskill/SKILL.md       7857 bytes sha256=2e64c269953f2656c21bf5a0fa6b4568e82fe0c72b36e8f84758e090349966a5 MATCH
image-to-code-skill/SKILL.md 36442 bytes sha256=4c060a8064a8b13380bc2ef3d6e6a1d0b1e316aa093cd9807d0ce9e4eeb037fa MATCH
output-skill/SKILL.md         2592 bytes sha256=e5bf48b1ae561511439cf71672209a10a88cee0968cc925909ff861dfa0a96a7 MATCH
redesign-skill/SKILL.md      15060 bytes sha256=98ad3e5b051bfb71b2795f7e8a6aa0d32b51ee095606c098a4b2822ac07926c9 MATCH
soft-skill/SKILL.md          10561 bytes sha256=e1e32f5e2d420872c6c7332b53d5ff7721946766b78c4822b424c2d512c8fdbc MATCH
stitch-skill/DESIGN.md       12053 bytes sha256=0ab6740c4ebb1966dbceddb823a66d4bf027e960efbd73faca56cbf8370ae2ad MATCH
stitch-skill/SKILL.md        11859 bytes sha256=1cd55cf8643f3828bc9a3aaadb5da97ee28f98f745b7071d7e217ffeab92fd2a MATCH
taste-skill/SKILL.md         21140 bytes sha256=a23a9e4e74a87e3f458d53cbff60adbc666e7a1e8633d43f9e213111e48f69b0 MATCH
```

## Portability and safety audit

- Installed directories: exactly `brandkit`, `brutalist-skill`,
  `gpt-tasteskill`, `image-to-code-skill`, `output-skill`, `redesign-skill`,
  `soft-skill`, `stitch-skill`, `taste-skill`; exactly 10 files; no hidden
  files, scripts, binaries, symlinks or other remote skills.
- Each `SKILL.md` has valid UTF-8 and frontmatter with non-empty `name:` and
  `description:`; OpenCode IDs come from the directory names.
- Scan for Windows drive/UNC paths, absolute user-home paths, WSL paths,
  permission-changing commands, hard-coded interpreter/package-manager
  invocations, shell-specific commands, clone/checkout commands, and
  credential/secret terms found 0 hits.
- No helper scripts or runtime dependencies are shipped. Text-only mentions
  such as `npm install` in frontend guidance and simulated Python
  randomization in `gpt-tasteskill` are instructional prose, not executed
  scripts or assumed local runtimes.
- No machine-specific absolute paths, usernames, credentials or secrets were
  found. Files are installed byte-for-byte as downloaded; no local patch was
  needed.

## Verification

```text
CHECK_OK skills=9 files=10 frontmatter_ok=9 hash_matches=10 forbidden_hits=0
```

OpenCode auto-discovered all nine project skills live immediately after
installation and advertised the exact IDs and descriptions in its available
skills list: `brandkit`, `brutalist-skill`, `gpt-tasteskill`,
`image-to-code-skill`, `output-skill`, `redesign-skill`, `soft-skill`,
`stitch-skill`, `taste-skill`. No restart or reload was required.

The scratch download directory under the session temp root subdirectory
`opencode/T0575-skills-download` was removed after verification.

## Documentation and feature matrix

This installs agent design skills only; it changes no PDFXI runtime feature, so
no `docs/features.toml` row applies. The durable project choice is recorded in
reviewed repository memory (`docs/memory/interfence-agent-skills-installed.md`)
rather than hand-edited memory files.
