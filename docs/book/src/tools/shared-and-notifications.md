# Shared folder, review sync and notifications

These three surfaces turn a local folder into a lightweight review drop and keep
a local activity log. Nothing is sent to a server
([T-0246](../../../evidence/ui/T-0246.md)).

## Shared folder

Choose a folder in the title-bar gear popup: **Choose folder** uses the native
folder picker, **Clear** removes it, and the choice is persisted immediately.
The **Shared** rail item appears only while a folder is configured. It lists the
folder's PDFs non-recursively (capped at 200 entries), sorted by name with byte
sizes; a rejected root, such as one containing `..`, shows a typed error.

## Shared review by XFDF

When the active document's path is inside the shared folder, the panel shows a
**Shared review** block naming `<stem>.xfdf` as present or "not written yet":

- **Share review comments** exports the document's annotations to the sidecar,
  writing a temporary file and renaming it into place. If the sidecar holds
  comments this document does not have, or different versions of them, nothing is
  written and the panel says so. Import them first, or press **Replace review
  file** to discard them. Replacing applies only to the version you were warned
  about; if someone shares again in between, you are asked again.
- **Import review comments** brings in comments you do not have yet and updates
  the ones only the other reviewer changed. You can import again after every
  update; each comment is added once, and Undo takes the whole import back. A
  comment that you both changed keeps your text and is counted in the panel;
  **Use shared versions** takes the shared text for those comments; a comment that
  only you changed keeps your text. Import is enabled only when the sidecar exists.

Both run in the background, so the page stays usable. If the document changes
before an import is ready, the import is not applied and you are asked to import
again. A failure is shown in the panel and in the status line.

The separate **Import XFDF** / **Export XFDF** commands exchange *form field
values*; review sync exchanges *annotations*. Only annotations travel in the
sidecar. While one viewer shares, others are asked to try again, so two viewers
cannot overwrite each other. Older PDFXI versions do not take part in this and
still overwrite the file. Comments are paired by page, author, type and
identifier. If two reviewers used one identifier for different comments, both are
kept. Author names are what each reviewer typed; they are not checked.

## Notifications

The bell in the title bar shows the unread count and opens a local list with
`YYYY-MM-DD HH:MM UTC` times, a "No notifications yet." empty state, and **Mark
all read**. Entries are recorded for real events only: document opened, document
saved, export finished, signature requested, signed copy returned, and print
finished. The store is a tab-separated file in the platform config directory,
capped at 100 entries with the oldest dropped; a corrupt file loads empty. If it
cannot be written, the entries stay in the list until PDFXI closes, the window says
why, and PDFXI tries again at the next event, when you open the list, and when you
press **Mark all read**.

## Limits

- Notifications are a local log, not desktop toasts, and are not synced.
- Shared review is file-based, one sidecar per document, up to 8 MB and 20,000
  comments. Sharing more than that is refused, and the existing file stays.
- Import adds notes, replies, highlights, underlines and strikeouts. Other kinds,
  such as drawings and stamps, are counted in the panel but not added.
- A comment you deleted comes back if you import a file that still has it.
- The first import after opening a document has no earlier version to compare
  with, so every comment that differs counts as changed on both sides.
- Import checks the tab's read-only flag but not the ANNOTATE permission bit.
- No network location is used by default; a network folder is your own choice.

[Evidence: T-0246](../../../evidence/ui/T-0246.md) ·
[Library](../library.md) · [Comments](../comments.md)
