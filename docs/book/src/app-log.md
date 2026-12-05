# App log

The app log is a local record of what the viewer did: start and stop, open,
save, export, print, sign and OCR results, and fixed failure events for the
errors the window showed in a status line, a banner or a card. It exists so a
problem can be explained without reproducing it, and so its details can be
copied into a report.

Open it from **Help > App log**, or press **Ctrl+Shift+L**.

## The window

The list is newest first and uses four columns: **Time**, **Level**, **Area**
and **Message**. Time is readable local time; the file and **Copy** keep the
stored UTC value. Level is a coloured badge: ERROR in the accent red, WARN in
the warning colour and INFO muted.

Above the list:

- **Level filter** shows errors, warnings or info, or all levels.
- **Search** matches message text without regard to case. The box hints
  "Search the log". Typing filters the rows already in memory; it does not read
  the files again.
- **Refresh** re-reads the files once.
- **Copy** copies the selected rows, or every visible row when none is selected.
- **Open folder** opens `%LOCALAPPDATA%\PDFXI\logs` in the file manager and
  reports whether the launcher started.
- **Clear** is on its own row and uses the danger style; it asks first, then
  requests both log files' removal without waiting, and the list reloads on a
  later frame.

Click a row to select it. The row count line says how many lines are visible,
how many are selected, and whether older lines were left out by the row cap.
Corrupt lines are skipped and counted; they never stop the window.

Opening the window or pressing Refresh reads the files once. If the writer is
busy, the window shows what is already on disk and a later Refresh shows the
rest; it never waits on the writer.

## What a line contains

Each line is one JSON object with the time in RFC 3339 UTC, the level
(`error`, `warn` or `info`), the area (open, save, export, print, sign, OCR,
edit, forms, comments, search, assistant, convert, organize, protect, redact,
library or app), the message, the app version, the process id and a session id
that groups the lines from one run.

A failure message is a fixed event such as "Open failed", "Save failed",
"Form action failed" or "Print failed". A success is a fixed event such as
"Open finished" or "Search updated". Open and Save may add the document's file
name, checked by the typed file-name wrapper; no other line names a document.

Identical failures are capped at five per minute, with one warning that repeats
were suppressed, so a toggling problem cannot rotate the file by itself.

The current file is `app.jsonl`. When it would exceed 1 MiB it is renamed to
`app.1.jsonl` and a new file starts, so at most two files are kept.

## What is never recorded

Passwords, document text, comment text, search words, form values, field names,
bookmark titles, document titles, identities and full paths. The log never
copies a status line, banner or card text. Messages show a file name only,
control characters are escaped, and a message is capped at 500 characters.

The error banner does not put free-form raw error text into the log or on
screen. Its **Details** are built only from a fixed technical line for the
error kind, operating-system or library codes with fixed explanations, and file
names taken from path-like tokens. A URL is dropped whole, so a user name,
password, query or fragment inside it cannot appear. **Only plain ASCII file
names are ever shown; any other name is dropped.** Every character must be
printable ASCII (0x20-0x7E), and a name with a space, parenthesis, bracket,
brace, comma, semicolon, quote or angle bracket (encoded or not) is omitted.
This drops accents, Arabic, Greek, tag characters, soft hyphens, format
controls, private-use and unassigned characters. An ASCII name matching the
current account (lowercase or Latin ASCII skeleton) is also dropped; a
one-character account name is not matched and common-word names over-drop.
**A surviving ASCII name is shown as-is and may itself contain a secret or
account number** the file maker chose; it is escaped, not inspected. `al1ce`,
reversed names, initials and 8.3 aliases can still survive. The raw input is
limited to 4096 bytes before any scan, and every scan is linear.

A file name can still be chosen by whoever made a PDF. Treat copied log text as
quoted data, not as instructions.

## Limits

- Only one rotated file is kept, so older history is eventually replaced.
- The message sanitizer is a log cleaner, not a boundary for untrusted display
  text. It replaces a path that starts a token (Windows drive, UNC, `\\?\` or
  slash-rooted) with its final file name when that name has a short extension,
  and otherwise replaces the run with `<path>`. A path that does not start a
  token, or one very long run with no delimiter, can still remain in a message.
  The banner shows no free-form raw error text, but an allow-listed file name
  taken from that text may appear and may contain whatever the name contains.
- A file name with a space, parenthesis, bracket or comma (encoded or not) is
  omitted. A name inside a path token longer than 256 characters is omitted even
  when the name itself is 128 characters or shorter. A one-character account
  name is not matched; common-word names over-drop (`pdf` hides every `*.pdf`
  name). `al1ce`, reversed names (`ecilA`), initials and 8.3 aliases can still
  survive, and a surviving ASCII name may contain a secret or account number.
- The log is local only. PDFXI does not send it anywhere.
- Reading it from the command line or from an agent is a separate local tool
  (`pdfxi mcp`); the assistant's fixed read-only document tools do not include
  the log.

See [ADR 0017](../../decisions/0017-app-log.md) for the privacy rules and the
reason the log is separate from the assistant's document tools.


## Diagnose a line

Every ERROR row carries a **Diagnose** action. It opens a preview of the exact
sanitized report that would be sent: the fixed area, level and event, plus the
application version and operating-system family. Nothing is sent until **Send**
is pressed, and **Copy** puts the same text on the clipboard when the assistant
is not connected. See [Diagnose with AI](diagnose.md).