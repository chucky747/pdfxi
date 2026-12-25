---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"assistant-launch-origin","title":"Cancel Assistant startup questions on tab leave","tags":["assistant","privacy"],"kind":"lesson","updated":"2026-12-25","verified":"2026-12-23","sources":["docs/evidence/T-0585/review.md"],"claims":[{"id":"assistant-launch-origin","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0585/review.md"]}]}
---

BUG-150: resetting the conversation did not clear the separate startup question.
If connection completed after a tab change, the question used another document's
excerpt. Keep the originating tab with the question, discard it on departure or
disconnect, and check the origin again immediately before asking. Checking only
at send time misses a switch away and back between polls.
