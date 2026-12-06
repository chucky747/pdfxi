# ADR 0019 - Diagnose with AI: one sanitized report, a preview, advice only

- Status: accepted
- Date: 2026-12-05
- Task: T-0509 (TASK-079c), plan
  `2026-12-03-pdfxi-app-logs-mcp-dd6a26da`
- Related: ADR 0011 (assistant tools), ADR 0017 (app log and privacy)

## Context

Every error surface already says one plain sentence: the banner, the cards that
show their own error, and the App log rows. The owner asked that every one of
those surfaces also offer **Diagnose with AI**, that the person sees exactly
what will be sent, and that nothing is sent until **Send** is pressed. A reply
must be advice only: it may not run tools, change files or settings, and it may
not open links.

A PDF is hostile input. The banner **Details** already avoids free-form raw
text: `UserError` builds them from a fixed technical line per `ErrorKind`, codes
with fixed explanations, and plain-ASCII file names that pass the allow-list in
ADR 0017. The App log carries closed `Area`/`Level` values and fixed
`FailureEvent` messages; a sanitized panic line is the only free text. The
diagnostic report must not reintroduce a raw string.

## Decision

1. **One typed report.** `shell::diagnose::DiagnoseReport` is built only from
   structured parts:
   - a banner report copies `UserError::summary` and `UserError::details`
     (fixed line, explained codes, allow-listed plain-ASCII file names);
   - an App log row copies the closed area and level, plus the message only when
     it is exactly a `FailureEvent::message()` constant;
   - a crash copies the previous run version only when it is 1-32 version-safe
     ASCII characters, the closed area of its newest error, and that error
     fixed event.

   `render()` adds the application version, the operating-system family and a
   fixed instruction wrapper. The report body sits between explicit untrusted
   data markers, so error text chosen by someone else is quoted data, not an
   instruction. A hard cap of 2400 characters truncates only the details,
   keeping the begin/end markers and the advice footer, and appends
   `[report shortened]` when it does.
2. **Preview before send.** The preview shows `render()` itself, in a read-only
   monospace box, directly above **Send** and **Cancel**. Opening the preview
   performs no I/O. Before Send, Cancel, Escape and the window close send
   nothing. Once a send has started, they signal the request `CancelFlag`,
   stop waiting and close the preview; they never claim the request was undone.
   A `NotConnected` failure is not terminal: once Connect succeeds the preview
   returns to Ready and Send is available again. When no usable assistant is
   connected the preview also shows **Connect** (the existing assistant
   connection path) and **Copy** (the exact report text to the clipboard).
3. **A trait for the sender.** `DiagnoseSender::send(&str) -> Result<String,
   DiagnoseError>` receives the exact previewed bytes. Production
   `AssistantDiagnoseSender` calls the stateless
   `POST /api/experimental/generate/text` route: no session, no client MCP, no
   document tools. Tests install a fake sender per thread and assert that the
   count is zero before Send, exactly one after Send, and that the recorded
   string equals `report.render()`.
4. **Failure sentences.** Timeout, cancellation, no connection and any other
   transport/protocol failure map to one fixed plain sentence each. The raw
   `AssistantError` text is never shown. (A dedicated `ErrorKind::AssistantFailed`
   in `user_error.rs` is a follow-up; that file belongs to another lane this
   round.)
5. **Advice only.** The reply is escaped, capped at 8000 characters and rendered
   with a plain `egui::Label`; it is never a hyperlink, never parsed, and no code
   path acts on it. The prompt itself asks for advice and no tools.
6. **Every surface.** The error banner first action is **Diagnose** (visible)
   with the AccessKit name "Diagnose with AI". Every App log error row gets a
   per-row **Diagnose** action. An unclean previous run shows a crash banner on
   the next start with the same preview rules. The four typed assistant/signing
   slots are in `error_slots`; card errors reach the same preview through the
   central App log fixed event. **By decision, a card does not add its own
   Diagnose button; the App log row remains the bridge.** A card that fails
   shows its typed sentence and writes the same fixed event to the App log,
   where every error row has the per-row **Diagnose** action, so the diagnosis
   is one step away from the **PDFXI help** window (the title-bar **Help**
   control or F1, then its **App log** button) for Protect, Export, Redact,
   Organize, Convert, Forms, Comments, Print, OCR, the assistant chat and the
   signing cards. The error banner and the crash banner keep their own
   **Diagnose** action. This keeps one question per failure, keeps the App log
   row as the record context, reuses the shared error component that already
   carries the banner entry point, and adds no duplicate error surface; a
   per-card button is a separate follow-up, not a gap. The audit is in
   `docs/evidence/app/T-0509.md`.
7. **Crash detection: three states, and a clean quit.** Each run writes
   `diagnose-running-<pid>.json` in the app-log folder with its pid, session
   id, version, heartbeat and `clean=false`. On the first frame the detector
   returns one of three states:
   - `None`: no usable marker; the bounded log fallback
     (`detect_unclean_previous_run`) runs.
   - `Clean`: a clean marker was consumed, or a dead marker's session recorded
     `App stopped`; the marker is removed and the log fallback is skipped.
   - `Crash(summary)`: the newest dead marker has no clean flag; the banner
     uses that summary.

   Liveness is authoritative: a marker whose pid is alive is ignored, and the
   heartbeat only orders candidates. If the liveness query cannot run, the
   result is unknown and treated as alive; only a positive "gone" answer creates
   a crash. A clean quit calls `mark_clean_exit`, which synchronously rewrites
   the marker as `clean=true` (temp file plus rename, remove-and-rename on
   Windows, in-place last resort; independent of the log channel) and leaves it
   in place. The next start's detector honours that marker, removes it and skips
   the log fallback. `App stopped` is still written and flushed when the writer
   has not dropped or failed a record; otherwise it is only queued, so a full or
   stalled writer cannot block the exit. If the clean marker cannot be written,
   the detector returns `None` and the log stop record is the fallback: with a
   healthy writer the next start is still clean. If both the marker and the log
   stop record are lost, the next start reports a crash; that is the only
   remaining ambiguity, and it never hangs the exit. The clean signal is the
   last step before exit: `finish_clean_window_close` and `Drop` run the up-to-2 s
   OCR wait first and call `mark_clean_exit` after it, so a crash after the clean
   signal is treated as a clean quit (the accepted under-report), while a crash
   before it leaves the running marker. During unwinding, `Drop` still runs the
   OCR wait but skips `mark_clean_exit`, so a panic leaves the running marker and
   the next start reports a crash. The Windows platform close and the resolved
   close already cancel the OCR job and wait before marking. Crash
   details come from a raw scan of `app.jsonl` and `app.1.jsonl` for the marker
   session, not from the bounded 1000-row reader. The non-Windows platform close
   sends `ViewportCommand::Close` without marking clean, because that close
   request can still be cancelled by a dirty-tab prompt; the accepted close
   marks clean, and `Drop` covers the rest.
8. **Question rules.** The preview is a question. It draws in the foreground,
   sets the modal layer, focuses its first control and cycles Tab among its
   buttons. `keyboard.rs` lists `ModalKind::DiagnosePreview`, reads the synced
   `DiagnoseUiState` field and calls its `cancel()` on Escape; Tab and Enter
   reach the preview own buttons. `diagnose_tick` also treats a remaining
   Escape as a cancel, so the preview still closes if it is drawn outside the
   question registry.

## Consequences

- The report is deliberately coarse: it explains the fixed kind, the codes and
  the allowed file name, not the raw sentence. That is the same trade ADR 0017
  accepted for **Details**.
- Residual limits are inherited from `UserError`: a surviving ASCII file name
  can itself contain a secret chosen by the file maker, and `al1ce`, reversed
  names, initials and 8.3 aliases can survive the account-name check. The report
  does not add a new redaction engine; it never adds free text.
- The App log fixed events are the deliberate, documented bridge for card
  errors: cards do not each carry a Diagnose button. A card that shows a raw
  message still logs only its fixed event, and the App log row Diagnose report
  never copies the raw message. The one-step cost (open the title-bar **Help**
  control or F1, then the **App log** button) is accepted; adding a button on
  every card is a separate follow-up.
- The crash banner uses a per-pid marker plus a raw log scan. A process killed
  before the clean signal leaves a running marker, so the next start offers a
  diagnosis. The clean signal is the last step before exit on every path,
  including `Drop`, after the bounded OCR wait; a panic during unwinding skips
  it and reports a crash. A crash after the clean signal is treated as a clean
  quit (the accepted under-report). A
  clean quit rewrites the marker and the next start consumes it and skips the
  log fallback, so a broken log writer cannot create a false crash. A torn
  clean marker is unparseable and skipped; the log stop record then decides. If
  both the marker and the stop record are lost, the next start reports a crash,
  which is the conservative remaining outcome. A live concurrent process is
  ignored by pid, not by the age of its heartbeat; a failed liveness query is
  unknown and treated as alive.
- The preview state lives in `DiagnoseUiState`; a temp-data mirror keeps the
  report and sender contracts independent of the app layout.