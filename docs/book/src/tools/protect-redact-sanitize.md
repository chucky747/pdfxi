# Protect PDF, redact and sanitize

Three related operations from two windows. Protect adds a password and permission
mask; Redact removes selected content; Sanitize removes hidden information. All
three write a **new file** and never overwrite the source in place
([T-0263](../../../evidence/ui/T-0263.md)).

## Protect PDF

The **Protect PDF** card has masked boxes for the password that opens the PDF and
for the owner password, checkboxes for printing, copying, annotations, and form
filling, and a **Protect and save as...** action (default
`<stem>-protected.pdf`). With an owner password set, the opening password may be
empty; then anyone can open the PDF. Leaving both empty is refused. Encryption is
AES-256 (revision 6) with fresh random keys and salts on every save.

The app writes a temporary file beside the destination and reopens those bytes
with the security reader. It reports success only when the opening password
decrypts it, the owner password grants the owner role, the page count matches the
source, and the stored permission mask matches the selected grants. Only then is
the temporary file renamed over the destination; a file that fails any check is
removed and reported as an error, never shown as protected. An existing
destination stays byte-identical when the check fails.

The save dialog suggests a name that is free. A closed file is replaced only if
you pick it and confirm the replacement in that dialog. A PDF that is open in any
tab is never replaced, including through a case variant on Windows or a hard link
to it: close its tab or choose a different name.

A **Remove protection...** section reads a protected file with its owner password
and writes a decrypted copy, then opens it. The owner password is required: a
user (open) password unlocks reading but is refused because it must not strip the
owner's permission mask. If the owner password was left empty when the file was
protected, the password that opens the file is also the owner password.

After you pick the protected file, a save dialog suggests
`<stem>-unprotected.pdf`, or a numbered name if that one is taken. Removal only
creates new files: a name that already exists or is open is refused, even if the
Windows dialog offered to replace it. Cancelling writes nothing. Success is
reported only when the new copy has opened and shows exactly the bytes that were
saved.

Permissions are advisory: a reader that ignores the `/P` mask can still open the
file. See [Security](../security.md).

## Redact

**Redact** is enabled only when the current page selection has quads. Each quad
becomes a mark; the tool runs `apply_redaction`, verifies the result, and writes
`<stem>-redacted.pdf`, opened as a new tab. Checkboxes default to redacting
images and removing intersecting annotations, links, and form fields; metadata
removal is off unless enabled.

- Redaction is **selection-only**: no area-drawing tool, no search-and-redact,
  and no review list before applying.
- It is a **full rewrite**, never an incremental append, so earlier bytes are
  not left reachable in an unreferenced revision.
- The highlight shows what will go. Selecting part of a line can highlight, and
  remove, the whole run of text it belongs to.
- If the same words also stand somewhere else in the file, the check finds them
  there and no copy is written. Select a longer passage that occurs only once.
- The status reports "Redacted N area(s) on M page(s); verification: clean" or
  the survivor details.

## Sanitize

**Sanitize and save as...** writes `<stem>-sanitized.pdf` and reports the removed
categories (document info, XMP metadata, attachments, JavaScript, optional
content, thumbnails). Default-hidden optional content fails closed rather than
being revealed ([T-0257](../../../evidence/hardening/T-0257.md)).

## What verification proves, and its limits

Removal is verified by independently reparsing the saved bytes: page text
re-extraction, a whole-file and stream byte scan, and surviving annotation and
field rectangles. The viewer then asks the PDF engine whether any character is
left where the words were selected, and writes no file if one is. `clean` is
true only when there are no survivors. Form XObjects
are recursed and inline images are decoded and refilled
([T-0268](../../../evidence/hardening/T-0268.md)).

**Vector paths and drawing graphics under a mark are not removed.** They are the
main recovery surface. The byte scan also excludes image streams, so image
redaction rests on the supported-format checks and the image tests. Treat a
redaction mark as a request to remove content, not as proof of erasure; require
`clean` and verify an independent reader when it matters. See
[Redaction](../security/redaction.md).

[Evidence: T-0263](../../../evidence/ui/T-0263.md) ·
[Security](../security.md) ·
[Open, save, and print](../open-save-print.md)
