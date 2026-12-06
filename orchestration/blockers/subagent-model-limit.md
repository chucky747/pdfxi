# Blocker: allowed subagent models unavailable (2026-12-05)

RULES.md section 2 allows subagents only on `opencode-go/hy4-flash-free` or
`opencode-go/deepseek-v4.1-flash`.

- `opencode-go/deepseek-v4.1-flash`: every dispatch now fails with
  "OpenCode Go weekly usage limit reached. Switch to a free model, or turn on
  Extra Usage on the Go page in OpenCode Console."
  Seen on reviewer session ses_dbb4598c (T-0508 round 2) and on lane session
  ses_dbbb38f9 (T-0507 round 3).
- `opencode-go/hy4-flash-free`: "Model is not available" (the `models` tool lists no
  such id; the free entries are `opencode-go/iceman-contributor-free` and
  `opencode-go/beam-contributor`, which RULES.md does not allow).

Effect: no lane or reviewer can run. The orchestrator does not edit feature code or
accept its own cards.

State kept true on the board:
- Review: BUG-100 (mx9t2pwc-93-ut0hk3) and BUG-101 (mx9t2rtp-95-xsbayt), waiting for the reviewer.
- In Progress, lane stopped mid-round: BUG-082 (mx8ax4qm-48-hcz3gf) and BUG-061
  (mx89psj9-1d-q1cie8) (T-0507 round 3), TASK-079c (mx89pp7e-17-i8pl0s) (T-0509 round 2, may also be stopped).

Resume when either: the weekly limit resets, Extra Usage is turned on in the OpenCode
Console, or the owner allows another model in RULES.md section 2. Then re-dispatch with
the same session ids and prompts (they are on the cards).
