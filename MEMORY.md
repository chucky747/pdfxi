# Shared repository memory

This short index points to durable, source-backed project decisions shared by Codex and OpenCode. Keep active assignments and current acceptance status in the project handoff. Existing ChatGPT memory remains intact.

## Notes

- [Clean up after yourself and keep one build per lane; use clean-target.ps1](docs/memory/build-cleanup-rules.md)
- [The Kanban board is the live work, bug and acceptance record; TRACKER.md is history](docs/memory/kanban-board-is-work-record.md)
- [Project agents carry no step limit](docs/memory/no-agent-step-limits.md)
- [Human checks use real input through the human-tester agent (ADR 0016)](docs/memory/real-input-human-checks.md)
- [The AI Assistant uses the user's own OpenCode service, locked down, grounded by a bounded excerpt (ADR 0011, 0013)](docs/memory/assistant-through-local-opencode.md)
- [pdfxi-document owns the open file; pdfxi-core is the only write path (ADR 0010)](docs/memory/document-session-write-path.md)
- [Redaction, sanitize, signing and encryption fail closed before any mutation](docs/memory/fail-closed-security-boundary.md)
- [Feature rows are verified only when a GUI or CLI caller works on real PDFs (ADR 0009)](docs/memory/feature-status-honesty.md)
- [Lanes: dot-source env.ps1, claim before editing, scoped gates, integrator-only git](docs/memory/lane-build-and-claims.md)
- [No dead controls: every enabled control dispatches a proven AppCommand](docs/memory/no-dead-controls-gate.md)
- [egui, kittest and winit testing pitfalls in pdfxi-app](docs/memory/egui-test-harness-lessons.md)
- [Fuzz needs MSVC; bench flag is --report; save budgets are I/O-bound](docs/memory/fuzz-bench-host-limits.md)
- [Generated binaries failing with Error 5 from %TEMP%: redirect TEMP/TMP under target/tmp](docs/memory/host-temp-execution-redirect.md)
- [PNG predictors 10-15 carry a per-row filter byte; decode it (BUG-110)](docs/memory/png-predictor-row-tags.md)
- [Windows PowerShell 5.1 pitfalls: OEM console encoding, BOMs and false failure from stderr](docs/memory/powershell-encoding-and-exit-codes.md)
- [Test reliability: observe owned handles, share global-name generators, no dual-use sentinels](docs/memory/test-reliability-lessons.md)
- [Packaging: pinned PDFium beside the exe, per-user Inno installer, locally self-signed since 0.1.5; public trust still open](docs/memory/packaging-and-code-signing.md)
- [Anonymous release listing never proves availability; promote only an approved verified draft](docs/memory/release-preflight.md)
- [Installer lab: pinned transfer and read-only guest checks; synthetic tests; no installed proof yet](docs/memory/installer-lab-isolation.md)
- [Short-window shell rail needs a vertical scroll area and viewport-based test](docs/memory/rail-short-window-scroll.md)
- [Publication guard: dry-run default, manifest-bound qualification, idempotent draft recovery, no retry after publish](docs/memory/publication-safeguards.md)
- [Windows x64 is the only release target; PLAT-002 waived under ADR 0020 with MOM PC VM test boundary, NotSigned and no-archive scope](docs/memory/windows-x64-release-scope-and-plat-002-waiver.md)
- [Nine interfence-engine design skills installed project-locally under .opencode/skills](docs/memory/interfence-agent-skills-installed.md)
- [Frontend design must use taste-skill, stitch-skill, soft-skill and redesign-skill; mockup acceptance before implementation](docs/memory/frontend-design-skills-mandatory.md)
- [docs/design/DESIGN.md is the current target design source of truth; the v16 UI review is historical](docs/memory/pdfxi-design-system.md)
- [Cancel pending Assistant startup questions when leaving the original tab](docs/memory/assistant-launch-origin.md)
- [Convert suggestions do not authorize overwrites](docs/memory/output-create-only.md)
- [Reserve every numbered image export before writing pages](docs/memory/numbered-export-reservations.md)
