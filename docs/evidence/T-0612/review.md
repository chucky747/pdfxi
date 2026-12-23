# Assistant: clean disconnect, usable models, Enter and the hidden panel

Cards: BUG-151, BUG-152, BUG-153, BUG-189.

## What changed

- BUG-151: **Disconnect** ends the conversation. A running question is cancelled, an answer
  that still comes is not shown, and the session is forgotten. A conversation also ends when
  another service (another address or password) is connected, so that service never gets the
  first one's session. Text being typed is kept, and so is the conversation when the same
  service is connected again.
- BUG-152: one rule, "enabled and for chat", now decides which model is chosen, listed and
  asked. A service without such a model does not enable **Ask**; the panel says why and
  offers **Reconnect**. The remembered model is not erased.
- BUG-153: Enter in the question box sends the question once. Enter in an empty box or while
  an answer is coming sends nothing and keeps the keyboard in the box.
- BUG-189: every command that asks for a panel goes through `show_rail_panel`, which also
  reopens a dismissed drawer. Only a second click on the active rail entry closes one.

## Tests

[focused.log](focused.log) has the commands and output: every test fails with the old
behaviour put back and passes with the fix.

- `a_late_answer_does_not_follow_a_disconnect`: the simulated service really answers after
  Disconnect.
- `another_service_gets_a_fresh_session`: two simulated services, with and without
  Disconnect between them; the second gets no session request before it made its own.
- `only_an_enabled_chat_model_can_be_chosen_listed_or_asked`: seven lists of models.
- `enter_sends_the_question_once_and_only_from_its_box`: real key presses in the drawn panel.
- `the_assistant_commands_reopen_a_dismissed_drawer`: the toolbar command and the rail command
  at 800x512 without a connection.

## Visual review - 2026-12-23

[states-640.png](states-640.png), [states-800.png](states-800.png) and
[states-1200.png](states-1200.png): light above dark; left the panel after a dismissed drawer,
right a service without a usable model. Standard: `docs/design/DESIGN.md` sections 3 to 6.

- Panel shown PASS: at 640 and 800 the drawer is open after the command; at 1200 it is docked.
- Message PASS: the reason is whole, wraps inside the panel and uses the error colour.
- Next step PASS: **Reconnect** is visible with the reason, and no **Ask** is shown.
- Contrast and alignment PASS: readable in light and dark, on the panel's own left edge.

## Stated limits

- Simulated services were used, not a real OpenCode service or a real model.
- A cancelled question may already have reached the service; only its answer is dropped.
