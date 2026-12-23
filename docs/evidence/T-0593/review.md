# BUG-160 - One return closes one request

A returned copy used to close every pending request whose path was equal OR
whose recipient text appeared anywhere in the signer's name. One return could
therefore mark other people, or other documents, as signed.

Each request now stores the length and SHA-256 of the file that was sent. PDF
signatures are appended, so a returned copy starts with exactly those bytes even
after a rename. A request closes on its own only when:

1. the signature is intact,
2. the copy is that sent file with something added, and
3. the recipient's address is a whole e-mail or common-name value of the signer.

If the document matches but the signer does not settle it, or the same person was
asked twice, nothing is marked. The list explains this and offers **Mark signed**
beside each pending request. A failed save is reported and undone.

Tests: `a_return_answers_only_the_request_for_its_document_and_signer` (extra
recipients, similar and embedded addresses, renamed copy, two revisions),
`duplicate_and_older_requests_wait_for_the_user`, and
`a_returned_signed_copy_closes_only_the_confirmed_request` (a really signed PDF
opened through the viewer). `focused.log` records the run.

Stated limits: a copy rewritten by another program does not contain the original
bytes, so it needs the button. The test certificate has no address, so the
automatic match is proven in the tracker test, not with a real certificate. Rows
written by older versions have no fingerprint and always need the button. An older
PDFXI version skips rows written by this one. No mail client was opened.

## Visual review - 2026-12-23

Standard: `docs/design/DESIGN.md` sections 3-6. With `PDFXI_RETURN_SHOTS` set, the
env-gated test draws the real viewer offscreen with made-up addresses; Pillow crops
the frames, unscaled, into [640 wide](states-640.png) and
[1200 wide](states-1200.png), light above dark. Left: waiting for a decision.
Right: after one request was marked.

- Typography and alignment PASS: heading, hint, rows and buttons share one left edge.
- States and recovery PASS: the hint says what to do; marked rows lose the button and read "signed".
- Colour and contrast PASS: normal text and button colours in both themes.
- Wrapping and bounds PASS: the hint wraps clear of the scrollbar; the pinned Sign and Close rows stay visible.
