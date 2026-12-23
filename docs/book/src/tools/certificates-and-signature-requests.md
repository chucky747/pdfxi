# Certificates and signature requests

This tool has two independent halves: a **certificate signature** that proves
byte integrity, and a **signature request** that composes an email in your own
mail client and tracks replies locally. They share the Sign card but are not the
same operation ([T-0245](../../../evidence/ui/T-0245.md)).

## Certificate signing

Open the **Sign** card from **Tools → Request signature** or from the
**Request signature** button in the command bar; both open the same card and
need a document open. The card requires an active, writable tab; encrypted
documents are refused because the session cannot re-encrypt.

1. **Identity** - choose a PKCS#12 bundle (`.pfx` or `.p12`), enter its password,
   and press **Load identity**. PKCS#12 holds your certificate and private key;
   PFX is the common Windows name for that container, and the container password
   unlocks it. Use the file from your certificate issuer or IT. The key must be
   RSA with at least 2048 bits. The password is cleared after a successful
   import and is never written to settings or logs; the private key stays in
   memory.
2. **Options** - **Reason**, **Location**, page, and **Appearance** text. Blank
   reason and location fall back to `Digitally signed` and `PDFXI`.
3. **Sign** - appends the visible `/Text` note, then the CMS/PKCS#7 signature as
   two incremental revisions. The note is inside the signed byte range.

**Identity**, **Choose PFX...**, **Container password**, **Reason**,
**Location**, **Appearance** and the request fields each explain themselves on
hover, so the card does not depend on a separate help window. The card closes
with the title-bar ✕ or the **Close** button at the bottom; both keep the loaded
identity for the next visit.

The **E-signed** chip appears only when `Valid && bytes_match &&
covers_entire_file && !appended`. That is an integrity-and-coverage claim, not an
identity claim: chain trust is `None` and the readout says **identity not
verified**. See [Signatures: integrity and identity](../security/signatures.md).

## Verification on open

Opening a signed document verifies its signature once and shows the status,
signer, SHA-256 fingerprint, asserted time, whole-file coverage, appended bytes,
and chain. Unsigned documents show nothing. The viewer goes to the page that was
signed and shows the **E-signed** chip there, with the text of that signature. When
the file does not say which page was signed, the card still shows the result, but no
chip is drawn. Any edit, undo, or redo clears the result until the bytes are checked
again.

Every open document keeps its own result. Opening, editing or closing another
document does not change it.

## Requesting a signature

The lower half of the card composes a **mailto:** request. Each field carries a
visible label above its editor:

- **Recipient email**, optional **Subject** and **Message**; blank values get a
  default subject and body.
- **Send request** is enabled once the recipient contains `@`. It accepts one
  address, `ada@example.com` or `Ada <ada@example.com>`; a list, extra mail
  fields or a broken address are refused with a message. A message too long for a
  mail link (2,048 characters after encoding) is refused as well.
- PDFXI hands a `mailto:` URL to the platform mail client - it sends no SMTP or
  API request, attaches no file, and never contacts a service.
- A pending row is recorded only after the mail client launches successfully.

**Tracked requests** lists each request as `<recipient> - <document> -
<pending|signed>` in a local TSV file (`sign-requests.tsv` in the platform config
directory), together with the length and SHA-256 of the file you sent. When you
open a returned copy whose signature is intact, PDFXI marks a row **signed** only
if the copy is that exact file with a signature added, even under a new name, and
the signer's certificate names the recipient's address. If the document matches
but the signer does not settle it, nothing is marked: the list asks you to press
**Mark signed** beside the request the copy answers. The same button works for a
copy that another program rewrote. A signed row means "matched", not "trusted".

## Limits

- No delivery receipt, read receipt, or recipient identity check.
- A request needs a saved document; an unsaved document is refused.
- The tracker has no expiry, deduplication, delete action, or cross-machine sync.
- No trust anchor, revocation, or RFC 3161 timestamp for the certificate
  ([T-0249](../../../evidence/hardening/T-0249.md), T-0267 in progress).

[Signing workflow](../signing.md) · [Security](../security.md) ·
[Evidence: T-0245](../../../evidence/ui/T-0245.md)