---
{"version":1,"owner":"opencode-memory","scope":"repo","id":"assistant-session-belongs-to-one-service","title":"An Assistant session belongs to one service, one rule picks models, and one function opens panels","tags":["assistant","ui","security"],"kind":"lesson","updated":"2026-12-23","verified":"2026-12-23","sources":["docs/evidence/T-0612/review.md"],"claims":[{"id":"assistant-session-belongs-to-one-service","type":"tested-lesson","status":"active","evidence":["docs/evidence/T-0612/review.md"]}]}
---

Disconnect once stopped only the connection probe, so an old answer could still appear and
the next service got the first one's session id. End the conversation on Disconnect and when
`is_same_service` is false.

Use `can_answer` (enabled and for chat) wherever a model is chosen, listed or asked.

An egui single-line box gives up focus on Enter: look at `lost_focus` with the key press.

Open a side panel with `show_rail_panel`, never by setting `active_rail`; a dismissed drawer
otherwise stays hidden.
