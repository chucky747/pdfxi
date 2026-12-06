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
  requests both log files' removal without waiting. While that request is
  queued the status says **App log clear requested**; it does not say cleared
  until a re-read proves the files were cleared. The list retries its reload
  until then or until a short bound passes. A failed clear
  re-reads, so any rows that remain are shown again. The causes have their own
  sentences: a full writer queue says the log is busy, a stopped writer says it
  must be reopened, a file held by another program says to close that program,
  and a log that is not being written says there is nothing to clear. A second
  confirmation while a clear is pending does not start a new one. A worker
  failure that happens after the window closes is reported the next time the
  window opens.

Click a row to select it. The row count line says how many lines are visible,
how many are selected, and whether older lines were left out by the row cap.
When more matches than the display cap are loaded, a second line says
`Showing the newest N of M matches`, so older matches are not silently
hidden. Corrupt lines are skipped and counted; they never stop the window.

Opening the window or pressing Refresh reads the files once. If the writer is
busy, the window shows what is already on disk and a later Refresh shows the
rest; it never waits on the writer.

## What a line contains

Each line is one JSON object with the time in RFC 3339 UTC, the level
(`error`, `warn` or `info`), the area (open, save, export, print, sign, OCR,
edit, forms, comments, search, assistant, convert, organize, protect, redact,
library or app), the message, the app version, the process id, a session id that
groups the lines from one run, and a write sequence number. Newest first sorts
by time, then by that sequence, so lines written in the same millisecond keep
their write order. The sequence is per process, so records from two processes
can tie; the time remains the primary order key.

A failure message is a fixed event such as "Open failed", "Save failed",
"Form action failed" or "Print failed". A success is a fixed event such as
"Open finished" or "Search updated". Open and Save may add the document's file
name, checked by the typed file-name wrapper (printable ASCII only); no other
line names a document.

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
brace, comma, semicolon, quote or angle bracket (encoded or not) is omitted. A
percent escape for a non-ASCII byte (for example `%E2%80%AE`) is dropped too,
so the escape never appears as text. This drops accents, Arabic, Greek, tag
characters, soft hyphens, format controls, private-use and unassigned
characters. An ASCII name matching the current account (lowercase, or a broad
ASCII skeleton that includes a small Greek and Cyrillic transliteration) is
also dropped, so `Alexandros.pdf` and `Aleksei.pdf` are caught. The direct
transliteration catches `Dmitrii.pdf` and a whole-name English variant catches
`Dmitry.pdf` for `Дмитрий`; alternate romanizations (`Alexei`, `Dmitri`,
`Dmitriy`, `Dmitrij`), Arabic and other scripts outside that map are a residual.
A decomposed account name does not get the whole-name variant, though the
skeleton still catches `Dmitrii.pdf`. A one-character account name is not
matched and common-word names over-drop.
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
  slash-rooted) with its final file name when that name ends in a short
  extension of one to five ASCII letters or digits (the recognised list includes
  `pdf`, `dll`, `exe`, `log`, `json`, `txt` and `so`), and otherwise
  replaces the run with `<path>`. A path that does not start a
  token, or one very long run with no delimiter, can still remain in a message.
  The banner shows no free-form raw error text, but an allow-listed file name
  taken from that text may appear and may contain whatever the name contains.
- A file name with a space, parenthesis, bracket or comma (encoded or not) is
  omitted. A name inside a path token longer than 256 characters is omitted even
  when the name itself is 128 characters or shorter. A one-character account
  name is not matched; common-word names over-drop (`pdf` hides every `*.pdf`
  name). Greek and Cyrillic account names are matched through a small
  transliteration map, so `Alexandros.pdf` and `Aleksei.pdf` are dropped. The
  direct transliteration drops `Dmitrii.pdf` for `Дмитрий`, and a literal
  whole-name variant adds `Dmitry.pdf`. Alternate romanizations (`Alexei`,
  `Dmitri`, `Dmitriy`, `Dmitrij`), Arabic and other scripts outside that map are
  not transliterated. A decomposed `Дмитрий` loses only the whole-name variant.
  `al1ce`, reversed
  names (`ecilA`), initials and 8.3 aliases can still survive, and a surviving
  ASCII name may contain a secret or account number.
- The log is local only. PDFXI does not send it anywhere.
- Reading it from the command line or from an agent is a separate local tool
  (`pdfxi mcp`); the assistant's fixed read-only document tools do not include
  the log.
- A clear is confirmed by re-reading the files: any line written after the
  request is a new line and is kept, not treated as a failed clear. A re-read
  still reads at most 1000 rows, so an extremely large burst of new lines in
  the retry window is bounded by that read cap.

See [ADR 0017](../../decisions/0017-app-log.md) for the privacy rules and the
reason the log is separate from the assistant's document tools.


## Diagnose a line

Every ERROR row carries a **Diagnose** action. It opens a preview of the exact
sanitized report that would be sent: the fixed area, level and event, plus the
application version and operating-system family. Nothing is sent until **Send**
is pressed, and **Copy** puts the same text on the clipboard when the assistant
is not connected. See [Diagnose with AI](diagnose.md).