# 0018 — Switching tabs keeps closing document cards and clearing typed text

- Status: accepted
- Date: 2026-12-04
- Task: T-0507 (Kanban card `mx89psj9-1d-q1cie8`, BUG-061)
- Supersedes: none

## Context

BUG-061 reports that switching document tabs closes open boxes (Protect, Sign,
Redact, Organize, Document properties) and loses text typed into them. The owner
had not chosen between "keep the boxes" and "keep closing them"; the card default
is **keep closing the boxes, as now**. The orchestrator took that default for this
round.

The current behaviour comes from `PdfxiApp::on_active_tab_changed`, which calls
`clear_document_ui_state` when the active tab id really changes. Each reset that
closes a card drops its per-document fields; Export is the exception, because it
is a tools-panel section and keeps its panel open. The reset clears the Protect
and Sign password fields it owns. It is not a complete secret-erasure proof:
Sign calls `String::clear()` and leaves egui's text-edit undo history, and other
copies and leaving paths remain (BUG-097).

## Decision

Changing the active tab or document keeps closing every card that belongs to one
document and keeps clearing the text typed into it. The card is not restored when
the person switches back. In particular:

- Protect PDF closes and its three password fields are erased.
- Sign closes; its container password, reason, location and request recipient,
  subject and message are erased. The loaded PFX identity, signer subject, chain
  length and PFX path are app-wide and survive.
- The tab-scoped Sign verification result also survives: while
  `verification_tab` names the current tab, the reset keeps the page and
  appearance that draw the verified badge.
- Redact and sanitize closes; its result, verification and error are dropped.
- Organize Pages closes; its page selection and output path are dropped.
- Document properties closes; its captured rows are dropped.
- Place signature closes and its typed or drawn draft is dropped.
- Edit PDF clears its selection and drafts.
- Fill & Sign stays open (it is a panel) but its focused-field draft and choice
  text are cleared by `refresh_forms`.
- Find stays open with its query when the bar is open; only the old file's
  matches are rebuilt for the new document.
- The App log window, its level filter, and its search text are app-wide and are
  never document-scoped, so they survive.
- Combine sources are files chosen for a new output, not text read from the
  active document, and they survive.
- Export is a tools-panel section rather than a document card: it stays open and
  drops its last path, error, progress and reveal flag.
- Convert to PDF is the documented exception, next to Export: it is not
  document-scoped, so it stays open and keeps its typed title across a tab
  switch. It creates a new document rather than editing the active one, so
  there is no other file's state to leak.
- The print panel closes and its custom page range resets to All. Copies, scale
  and orientation are user preferences and survive; a running print job keeps
  its progress window.

## Reasons

1. **A card belongs to one document.** Its page numbers, object ids and output
   paths mean something different in the next file. Keeping it open invites
   applying the choice made for the old file to the new one.
2. **Typed secrets must not cross documents.** Protect and Sign password fields
   are secrets; carrying them into another document is a privacy and correctness
   bug, and BUG-083 already requires erasing them on every leaving path. This is
   the guarantee for the fields this reset owns, not a claim that every copy of
   a secret is gone: Sign calls `String::clear()` and leaves egui's text-edit
   undo history, and BUG-097 tracks that, the remaining password copies, Escape
   claimants and exit paths. Sign's PFX identity is deliberately app-wide.
3. **Predictable state.** A person who switches tabs sees a clean document, not
   a card holding stale names or a half-typed secret. Reopening the card is one
   command and shows the new file facts.

## Consequences

- The person retypes a card input after a tab switch. This is deliberate.
- A tab switch is one of the paths that must erase typed secrets; the regression
  test asserts the Protect and Sign password fields are empty after switching,
  not only that the cards closed.
- App-wide choices (Find query, App log filter/search, Combine sources, a loaded
  signing identity, print preferences) deliberately survive. They are inputs to
  a command, not state read from the old document.
- There is no per-tab card state and no "restore draft" feature. Adding one would
  have to keep secrets isolated per tab and clear them on close.
- Convert (which creates a document rather than editing the active one) is the
  one card that stays open. Export and Fill & Sign stay as panels with their old
  results/drafts cleared.

## How to revisit

If the owner later chooses "keep the boxes", change the decision by:

1. Replacing the close calls in `clear_document_ui_state` with per-`TabId` card
   state, so each document owns its own card instance and text.
2. Keeping the secret erasure rules: no password may be read by another tab or
   left in the egui undo history.
3. Re-running the BUG-061 pinning tests and the BUG-083/`protect_card` erasure
   tests; both must be updated in the same change.
4. Writing a new ADR that supersedes this one.

Four tests pin the current behaviour together:

- `ui::keyboard::tests::switching_tabs_closes_document_cards_and_clears_typed_text`
  covers an active-tab switch for Protect, Sign, Redact, Fill & Sign, Export and
  Convert.
- `ui::keyboard::tests::switching_tabs_clears_sign_request_and_signature_text`
  covers the Sign reason, location, request recipient, subject and message on an
  active-tab switch.
- `ui::keyboard::tests::closing_the_sign_card_clears_the_container_password`
  covers the container password on the Sign close path.
- `ui::tests::widget_tests::a_document_change_resets_the_other_document_scoped_cards`
  covers opening a different document for Sign, Redact, Organize, Export, Protect
  and Document properties, and asserts that a loaded signing identity and PFX
  path survive.

Together they fail if one of the listed cards stops closing or one of the listed
per-document fields survives a switch.