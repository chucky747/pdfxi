# Blocker: mx89q1sw-1u-zhjaua — 0.1.16 hands-on check by human-tester

- **Card:** mx89q1sw-1u-zhjaua (subtask of mx89oqtc-0-5d1fv1), Todo.
- **What is unmet:** the hands-on check of the installed 0.1.16 build: the new screens, the app log and Diagnose with AI.
- **What was tried:** every screen has been rendered and inspected through the picture harness (T-0515 baseline plus T-0517/T-0520/T-0526 pictures, all regenerated and compared), and the app log/Diagnose behaviour is covered by unit and integration tests. Real installed-build interaction has not been run.
- **Why no alternative works:** RULES §5 requires the `human-tester` agent with the `computer-use` skill and real input; the owner has paused mouse checks (epic description: "Mouse checks are stopped until the owner approves them again"), and synthetic pointer input outside the opt-in `--pointer-input` journeys is forbidden (ADR 0016).
- **Exact external action needed:** the owner approves mouse checks and asks for this card to run. Then: the build/sign/install card (mx89q0md-1s-4r30pg) must finish (working desktop shortcut), and `human-tester` runs the checklist (new screens, app log, Diagnose with AI, plus the 0.1.15 password removal) and records PASS/FAIL with pictures.
- **What it blocks:** this card, the password-removal card, and the epic's Done state.
