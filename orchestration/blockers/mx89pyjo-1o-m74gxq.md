# Blocker: mx89pyjo-1o-m74gxq — 0.1.15 check removing a password by hand

- **Card:** mx89pyjo-1o-m74gxq (subtask of mx89oqtc-0-5d1fv1), Todo.
- **What is unmet:** the hands-on check that removing a PDF password by hand (Protect → remove/clear password → save → reopen without a prompt) still works on the installed 0.1.16 build.
- **What was tried:** the code path is covered by unit and integration tests (BUG-109 cleared-password cache, BUG-097 Protect save/verify flows, protect 53/1, security suites green). A hands-on check cannot be run by the orchestrator because it needs real mouse input on the installed build.
- **Why no alternative works:** RULES §5 requires human/installed-build checks to run through the `human-tester` agent with real mouse and keyboard input; the `human-tester` agent needs pointer input, which the owner has paused (epic description: "Mouse checks are stopped until the owner approves them again"). Synthetic input outside the opt-in `--pointer-input` journeys is forbidden (ADR 0016).
- **Exact external action needed:** the owner approves mouse checks (the pointer-input approval box) and asks for this check to run. Then: build/sign/install 0.1.16 (card mx89q0md-1s-4r30pg), and dispatch `human-tester` with the password-removal steps, which must record "agent ran it" plus PASS/FAIL and pictures.
- **What it blocks:** this card and the epic's Done state. It does not block code work.
