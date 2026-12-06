# ADR 0017 - The in-app application log and its privacy rules

- Status: accepted (revised after reviewer rounds 1 and 2)
- Date: 2026-12-04
- Task: T-0491 (TASK-079a), plan `2026-12-03-pdfxi-app-logs-mcp-dd6a26da`
- Revised by: T-0523 (BUG-107), 2026-12-06; T-0530 (BUG-122), 2026-12-06

## Context

Before this change the viewer wrote only panics and startup failures, to
`%LOCALAPPDATA%\PDFXI\logs\pdfxi-ui.log`. Every error the user saw in the status
line, a banner or a card was lost when the window closed. The owner asked for a
log the person can read inside the app, and separately for a way for agents to
read it when a test fails (the MCP half is T-0482).

A PDF is hostile input. Its text, comments, form values, field names, bookmark
titles and file names can be chosen by an attacker. A log that copies a
user-facing status string would turn a diagnostic file into an exfiltration
surface. The first implementation did exactly that and the reviewer rejected it:
a choice option labelled "Error" was logged because a substring check thought
the success status was a failure. ADR 0011 deliberately froze the assistant tool
set to five read-only document tools; the log must not become a sixth tool
there.

## Decision

1. **One structured log.** `crates/pdfxi-app/src/app_log.rs` writes JSON lines
   to `%LOCALAPPDATA%\PDFXI\logs\app.jsonl` (the platform local-data directory
   on other systems). The module has no GUI dependency, so the CLI can read the
   same file later. A record carries `time` (RFC 3339 UTC with milliseconds),
   `level` (`error`, `warn`, `info`), `area`, `message`, `version`, `pid`, a
   per-process `session` id and a monotonically increasing `seq`. The sequence
   is per process, so records from two processes can tie; `time` stays the
   primary order key.
2. **Bounded file, bounded write.** The current file is capped at 1 MiB and one
   rotated file (`app.1.jsonl`) is kept. A single line larger than the cap is
   still written whole; truncating JSON would corrupt the file. Writes go to one
   named worker behind a bounded channel. A full channel drops and counts the
   record; a failed write counts. Neither panics, blocks the UI for a disk
   flush, or fails the action that raised the record. Readers open the files
   with `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE` on Windows, and
   rotation/clear retries briefly, so a refresh can race a rotation without
   blocking either side. Clear is a fire-and-forget request; the window reloads
   on a later frame instead of waiting for an acknowledgement.
3. **Only safe input.** The level and area are closed enums. A file name has a
   typed wrapper (`FileName`) that rejects separators and drive colons, keeps
   only the last path component, and accepts only printable ASCII
   (`0x20`-`0x7E`). It therefore cannot carry a tag character, soft hyphen,
   word joiner, format control, private-use or unassigned character. The shell
   uses it for the Open and Save result lines, which may name the document.
   Every other message is a fixed constant, except the panic and startup paths,
   which pass through the sanitizer.
   `app_log::sanitize_message` escapes control and bidi format characters and
   caps text at 500 characters. It replaces a token-starting absolute path
   (Windows drive, UNC, `\\?\` and slash-rooted) with the final file name when
   that name ends the path and has a 1-5 character alphanumeric extension;
   otherwise the whole run up to `")"`, a quote, comma, semicolon, `": "` or the
   end becomes `<path>`. The scan is linear, and `sanitize_message` stops after
   enough output for its cap. This is a log cleaner, not a boundary for text
   shown to a person.
   The error banner does not show free-form raw error text. `UserError` builds
   **Details** only from a fixed technical line per `ErrorKind`, codes found by a
   linear scan with fixed explanations, and file names from path-like tokens
   (last component, 1-5 character extension, at most 128 characters). A URL is
   dropped whole, so userinfo, query and fragment never appear, and no raw prose
   is shown. **Only plain ASCII file names are ever shown; any other name is
   dropped.** Every character must be printable ASCII (`0x20`-`0x7E`), and the
   name must not contain a space, parenthesis, bracket, brace, comma, semicolon,
   quote or angle bracket (encoded or decoded). A percent escape for a non-ASCII
   byte (`%E2%80%AE`) also drops the name instead of showing the escape as text.
   This drops accents, Arabic, Greek, tag characters, soft hyphens, format
   controls, private-use and unassigned characters by construction; `app_log::escape_controls` is a second
   guard. An ASCII name is also dropped when its lowercase contains the current
   account name (2+ characters) or a word of that name (3+ characters), or its
   broad ASCII skeleton (including a small Greek and Cyrillic transliteration)
   contains the account skeleton (3+ characters). A transliterated account name
   is therefore dropped from `Alexandros.pdf` or `Aleksei.pdf`. For `Дмитрий`,
   the direct transliteration drops `Dmitrii.pdf`, and a whole-name English
   variant additionally drops `Dmitry.pdf`; alternate romanizations (`Alexei`
   for `Алексей`, `Dmitri`, `Dmitriy`, `Dmitrij` for `Дмитрий`) and Arabic and
   other scripts that are not in the transliteration map remain a residual. The
   variant is a literal whole-name lookup, so a decomposed account name (`Дми`
   plus a combining acute plus `трий`) does not get it, although the direct
   skeleton still drops `Dmitrii.pdf`.
   One-character account names are not matched; common-word names over-drop
   (`pdf` hides every `*.pdf` name). Residual: `al1ce`, reversed names
   (`ecilA`), initials and 8.3 aliases can still survive, and a surviving ASCII
   name may itself contain a secret or
   account number chosen by the file maker (`password=...txt`, `acct-....pdf`).
   The raw input is truncated to 4096 bytes before any scan, and every scan is
   linear.
4. **Never recorded.** Passwords, document text, comment text, search words,
   form values, field names, bookmark titles, document titles, identities and
   full paths. A status line, banner or card is never copied. A failure is one
   fixed [`FailureEvent`] constant (for example "Save failed", "Open failed",
   "Form action failed"); a success is one fixed result event. If a command has
   only a status string, its handler notes a typed failure and the dispatcher
   writes that fixed event. There is no keyword or substring heuristic. The
   privacy test drives a successful editable-choice selection whose field name
   and value are sentinels, a radio on-state, a form reset failure, a bookmark
   rename and an unsaved-document title, and reads the file back.
5. **One central wiring.** `PdfxiApp::dispatch` records a fixed result event for
   the open/save/export/print/sign/OCR/edit/card areas and a fixed error when a
   handler noted a failure or a banner/card error appeared. One per-frame error
   watcher tracks the typed identity of each error surface (it never reads its
   text), so a slot that changes from Edit to OCR is logged again, while a slot
   that stays on the same event is not repeated. Identical events are rate
   limited to five per minute with one fixed suppression warning, so a toggling
   slot cannot rotate the log. The XFA/JavaScript form notice is a separate
   typed notice: it is never an error and never suppresses a real form result.
   The window start/stop pair comes from the app lifecycle. The viewer wrapper
   routes panics and startup failures into the same log. No widget writes a log
   line of its own.
6. **The reader and the window.** `AppLogReader` returns newest first with an
   exact level filter, a case-insensitive message search and a bounded row
   count; corrupt lines are skipped and counted. A read snapshots both files,
   re-stats them, re-reads a file that changed, and de-duplicates by
   `(time, pid, session, area, message, seq)`, sorting newest first by `time`
   and then by `seq`, so a rotation between the two opens neither duplicates
   nor loses a row and equal milliseconds keep their write order. Help > App log (also `Ctrl+Shift+L`)
   shows Time, Level, Area and Message columns. Time is readable local time; the
   file and Copy keep UTC. Level is a coloured badge: accent red for ERROR, the
   theme warning colour for WARN, muted for INFO. Open and Refresh read the
   files once; the search box filters the rows already in memory, so typing
   never touches the disk or the writer. Open requests a non-blocking flush
   instead of waiting for one. Clear is a separated danger button with a
   confirmation; a full writer channel reports a failure immediately, and every
   control is an `AppCommand`, so the no-dead-controls gate covers the window.
7. **Separate from the assistant's document tools.** The assistant's MCP tool
   set stays exactly the five read-only document tools from ADR 0011. The app
   log is not added to it. Reading the log is a separate, local diagnostic
   server (`pdfxi mcp`, T-0482) that the owner starts; it has no write, shell,
   file-path or network tool and returns bounded text. Log text is untrusted
   data: a validated file name may appear, so a consumer must treat every line
   as quoted data, never as instructions.

## Consequences

- The log is useful for a crash without holding document content, so it can be
  copied into a bug report. It also explains less than a raw status would; the
  fixed events are intentionally coarse.
- One rotated file means older history is lost; an owner who needs more must
  copy the file before the next rotation.
- The sanitizer is a log cleaner, not a boundary for untrusted display text. A
  path that does not start a token, or one very long run with no delimiter, can
  still remain. The banner does not display free-form raw error text, but a
  plain-ASCII file name taken from that text may appear and may itself contain a
  secret or account number; it is escaped, not inspected.
- A file name with a space, parenthesis, bracket or comma (encoded or not) is
  omitted entirely. A 128-character name inside a path token longer than 256
  characters is also omitted because the whole token is skipped. A one-character
  account name is not matched; common-word account names over-drop (`pdf` hides
  every `*.pdf` name). Greek and Cyrillic account names are matched through a
  small transliteration map, so `Alexandros.pdf` and `Aleksei.pdf` are dropped.
  The direct transliteration drops `Dmitrii.pdf` for `Дмитрий`, and a literal
  whole-name English variant additionally drops `Dmitry.pdf`. Alternate
  romanizations (`Alexei`, `Dmitri`, `Dmitriy`, `Dmitrij`), Arabic and other
  scripts outside that map are not transliterated, and a decomposed `Дмитрий`
  does not get the whole-name variant. `al1ce`,
  reversed names (`ecilA`), initials and 8.3 aliases can still survive. These
  are accepted limits, not guarantees of a redaction engine.
- The rate limit means the sixth identical failure in a minute is represented
  by one "repeated" warning, not by every occurrence. Distinct event types and
  distinct areas still get their own line.
- The print panel exposes a read-only error accessor so its card failure joins
  the same central watcher; progress and completion messages are not errors and
  are not sent.
- Every new surface that shows an error must put it in the existing status,
  banner or card state; the central watcher then logs a fixed event with no
  extra call. A new status string is never logged by itself.
