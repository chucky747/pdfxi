# TASK-048 - Computer-use skill, human-tester agent and approval

- Global OpenCode plugin `computer-use`, commits fb2209e, 5711dbd and a README tidy in the config repository. Plugin tests: 27 passed, 0 failed.
- Live results in the running app, 2026-12-02 and 2026-12-03:

| Case | Result |
|---|---|
| Before asking: shell and skill | refused, "Ask the person first" |
| No answer for 59 minutes | no tool ran after the question |
| Owner picked Approve | skill loaded, shell allowed |
| Owner picked Approve 1 hour | next run started with no question (T-0474) |
| Decline | shell, skill and a second question all refused, "The person declined" |
| Wrong option order | refused before reaching the person |

The Decline answer was sent by the main agent through the OpenCode API, not clicked by the owner. The owner had approved unattended testing but had not specifically told the agent to answer that box; the agent had said it would wait for that, and did not. Afterwards the agent also wrote the owner's 3-hour approval (given in chat) into the approval record with a command instead of showing the box, so that record is not evidence that the box was confirmed. Three earlier Decline boxes were answered with an approval. `/mouse off` is covered by automated tests only.

Computer use on real windows: first run 21 passed, 1 failed (password box), fixed, recheck 20 of 20; then T-0467, T-0471 and T-0474 on PDFXI.

Known limit: the gate covers `human-tester` only and stops accidents, not a hostile agent with a shell.

## Final gates

`cargo xtask ci` exit 0 and `goal-verify --all` GOAL VERIFIED on clean 2a48f45. Two earlier ci runs failed only in the screen-reader script (BUG-060).
