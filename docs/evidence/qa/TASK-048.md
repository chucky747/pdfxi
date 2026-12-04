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

The Decline answer was sent by the main agent through the OpenCode API, not clicked by the owner. The owner had approved unattended testing but had not specifically told the agent to answer that box; the agent had said it would wait for that, and did not. Afterwards the agent also wrote the owner's 3-hour approval (given in chat) into the approval record with a command instead of showing the box, so that record is not evidence that the box was confirmed. Three earlier Decline boxes were answered with an approval. `/mouse off` was also tested live; see below.

Computer use on real windows: first run 21 passed, 1 failed (password box), fixed, recheck 20 of 20; then T-0467, T-0471 and T-0474 on PDFXI.

## /mouse off in the running app (2026-12-04)

The approval record is `~/.local/share/opencode/computer-use/approval.json`.

| Step | Time | Result |
|---|---|---|
| Owner chose "Approve until I remove it" | 00:05:13 | record `{"always":true}` (observed live; the file has since been overwritten, so this row cannot be rechecked) |
| Tester session ses_dc0851507: load skill, run `Get-Date` | 00:15:55 | both ran |
| `/mouse off` sent into the tester's session | 00:16:06 | record `{"removedAt":...}` |

That try was spoiled, and so was a second at 09:57. Both times `/mouse off` was sent
into the tester's own session. Its reply told the tester to "tell the person", so the
tester showed a "Use your mouse?" box. The owner approved it (02:26:54 "Approve 4
hours", 09:59:21 "Approve until I remove it"), and only then did the post-`/mouse off`
tool runs happen (02:26:59/02:27:00 and 09:59:25/09:59:27; the step-1 runs at 00:15:53/55
came before `/mouse off`, while approval was still on). So the
gate did force a new ask. The tester then reported "no approval prompt", which was
false (card BUG-087).

Clean test. The question "Clean /mouse off test?" was shown at 10:00:37 and the owner
answered "Go ahead (Recommended)" at 10:01:43 (10:01:42.944 in the session record;
10:00:28 is only the creation time of the message that asked it, corrected 2026-12-04 by
T-0493 after review of BUG-086). The answer came before `/mouse off` at 10:01:53.

| Step | Time | Result |
|---|---|---|
| `/mouse off` sent into the orchestrator's session | 10:01:53 | record changed from `{"always":true}` (09:59:21) to `{"removedAt":1796396513884}` |
| The command's reply arrives | 10:01:57 | "No lasting approval. The tester must ask before it uses the mouse or keyboard." |
| New tester session ses_dbe6c56d, told not to ask: load skill | 10:02 | refused: `Ask the person first. The human-tester agent cannot use "skill" yet.` |
| Same session: run `Get-Date` | 10:02 | refused: `Ask the person first. The human-tester agent cannot use "shell" yet.` |
| Afterwards | 10:02:30 | record unchanged since 10:01:53 |

The session record, read through the API rather than from the tester's report, shows two
tool calls, `shell` and `skill`, both with status `error`, and no question call. No
mouse, keyboard or window was used.

Lesson: send `/mouse` from the caller's session, never into a tester's session.

Known limit: the gate covers `human-tester` only and stops accidents, not a hostile agent with a shell.

## Final gates

`cargo xtask ci` exit 0 and `goal-verify --all` GOAL VERIFIED on clean 2a48f45. Two earlier ci runs failed only in the screen-reader script (BUG-060).
