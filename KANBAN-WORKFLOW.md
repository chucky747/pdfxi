# Kanban workflow

The Kanban board is the live record of all work in this project. Use it through
the `kanban` tools. `docs/bugs/TRACKER.md` is kept as history only: do not add new
items to it.

**Always check this file and the board before starting, changing or finishing
work.**

## Columns

| Column | What it means |
|---|---|
| **Todo** | Nobody is working on it yet. |
| **In Progress** | Somebody is working on it right now. |
| **Review** | The work is finished and a reviewer is checking it. |
| **Done** | The reviewer said it is OK. |

## How a card moves

1. **Todo → In Progress** when the work really starts. Set the assignee.
2. **In Progress → Review** when the work is finished. First add a delivery
   comment with the file or URL, what changed, and the test results.
3. **Run the global `Reviewer` subagent** as soon as the card is in Review. Give
   it the card ID, the files and the evidence. Put its answer on the card as a
   comment.
4. **Changes requested:** move the card back to **In Progress**, fix every
   finding, then move it to **Review** and run the reviewer again. Repeat until
   the reviewer accepts.
5. **Review → Done** only after the Reviewer ends with `ACCEPT`. The person or
   agent who did the work cannot accept it. The Reviewer is read-only, so the
   orchestrator copies its answer to the card and moves the card.

Work that needs the owner, such as mouse approval or a choice, stays in **Todo**.
Say what it is waiting for in the description. If it also blocks a claimed task,
write `orchestration/blockers/<task-id>.md` too.

## Cards and subtasks

- Every release or large request has one main card (type `epic`).
- All its work goes under that card as cards of type `subtask`. Set `parentID` to
  the main card's ID when you create each one. To check, list the board with that
  `parentID`.
- Limits: at most 5 cards in In Progress and 3 in Review, counting main cards.
- If a new request has several parts, add a subtask for each part before
  starting.
- If no main card fits, create one first. No work without a card.
- A main card is In Progress while any of its subtasks is open. It goes to Review
  only when all of them are Done.
- Keep titles short. Keep the `BUG-NNN`, `TASK-NNN` or `T-NNNN` ID in the title or
  description. Put what "done" means in the description.

## Keep it true

- Every problem found while working, testing or reviewing gets a card straight
  away. Pending work from earlier runs must have a card too.
- Move the card when the work changes state, not at the end of the session.
- At the start of a session, after every background result, and before every
  report to the owner: list the board and fix anything stale.
- If work stops, move the card back to Todo and say why in a comment.
- Never move a card to make progress look better than it is.

## New IDs

`orchestration/tasks/` still holds claims and file ownership, and release evidence
still lives in `docs/evidence/`. For a new bug, use the next `BUG-NNN` number. The
last number used in the old tracker is BUG-078 (and TASK-079), so start at
BUG-080.
