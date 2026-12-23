# Diagnose with AI

When PDFXI shows an error, the banner and every error row in
**Help > App log** offer **Diagnose**. It prepares a short, sanitized report and
shows it to you before anything leaves the app.

## What the report contains

The report is built only from parts PDFXI already knows are safe:

- one fixed sentence for the kind of failure;
- the operating-system or library codes, each with a fixed explanation;
- a file name only when it is plain ASCII and passes the same allow-list as the
  banner's **Details**;
- the application version and the operating-system family;
- for a crash, the previous version and the last fixed event, when they are
  well formed.

It never contains document text, comment text, form values, search words,
passwords, the current user name, a full path or a URL. A file name chosen by
someone else can still contain a secret; that residual limit is the same one
described in [Privacy and local data](privacy.md).

## What you see before sending

The preview shows the exact text, between `BEGIN DIAGNOSTIC REPORT` and
`END DIAGNOSTIC REPORT` markers. Nothing is sent until you press **Send**.

- Before you press **Send**, **Cancel**, Escape and the window close send
  nothing. After a send has started, they stop waiting and cancel the request;
  they do not claim the request was undone.
- If the AI assistant is not connected, the preview offers **Connect** and
  **Copy**. **Copy** puts the exact report on the clipboard so you can send it
  yourself.
- A timeout, a cancellation or a connection failure shows one plain sentence,
  not a raw transport message.

## The answer is advice only

The reply is shown as plain text. PDFXI does not run it, does not change files
or settings from it, and does not open any link in it. The request uses the
stateless text route of your local OpenCode service: no session, no tools and no
document text.

## After a crash

If the previous run did not mark itself cleanly stopped, the next start shows a
banner: **PDFXI closed unexpectedly during the previous run.** **Diagnose**
opens the same preview with the crash summary. Nothing is sent until you press
**Send**.

A clean quit marks itself as the last step before it exits on every close path,
including the final drop, after the bounded OCR cleanup attempt (up to 2
seconds). When the app is panicking it still performs that cleanup but does not
record a clean quit. A crash after the clean mark is treated as a clean quit. If the
mark cannot be written, the normal stop record is used instead. If both are
missing, the banner appears; nothing is reported as a crash merely because a
log write failed. Another PDFXI window that is still open is not a crash either.

## Keyboard and screen readers

The preview is a question: its first control takes focus, Tab moves among its
buttons, and Escape cancels. **Diagnose** is the visible label; a screen reader
announces **Diagnose with AI**. The shell question registry
(`ModalKind::DiagnosePreview`) owns Escape and Tab while the preview is open, so
no document shortcut runs behind it.