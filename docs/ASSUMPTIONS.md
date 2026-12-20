# ASSUMPTIONS

Decisions made without blocking the user. Replace with an ADR when they become
cross-cutting.

1. **Windows-first.** The development host is Windows 11 x64. macOS/Linux support
   follows after M5. Owner decision 2026-12-19 (ADR 0020) limits the 0.1.16
   release to Windows x64 with the MOM PC VM as the only external test
   resource and waives deferred PLAT-002 as a release gate.
2. **GNU bootstrap on this host.** MSVC Build Tools require an elevated install,
   which is unavailable in the autonomous shell. The workspace pins
   `stable-x86_64-pc-windows-gnu` and a user-local WinLibs MinGW toolchain.
   CI adds an MSVC job so the code stays portable.
3. **Git via MinGit.** Winget's Git installer requests elevation; a user-local
   MinGit extraction is used and added to the user PATH.
4. **PDFium as the default renderer.** It is the closest open implementation to
   Acrobat's rendering behavior. The `Renderer` trait keeps a native compositor
   possible.
5. **lopdf for object manipulation.** It exposes the object graph needed for
   editing and incremental save.
6. **egui/eframe for the UI.** Fast iteration, custom canvas, and accesskit
   support. A future native shell can replace it behind the app crate.
7. **Local replacements for retired Adobe cloud services.** FormsCentral,
   EchoSign, Acrobat.com, SendNow, and LiveCycle Rights Management are not
   recreated as remote services.
8. **Tesseract for OCR.** Bundled as an optional sidecar; a pure-Rust fallback is
   used in tests.
9. **No Adobe binary plug-in compatibility.** PDFXI exposes a WASM/JSON plugin
   API instead of loading Adobe plug-ins.
10. **Context cap.** DeepSeek V4.1 Flash is configured with a 588,000-token hard
    context and a 15% compaction buffer, yielding a ~499,800-token compaction
    ceiling.
11. **Doctest execution is host-limited.** The current Windows host denies
    execution of generated doctest binaries with `os error 5`. Rustdoc examples
    remain in the documentation but use non-executed `text` blocks in crates
    that would otherwise fail `cargo test`. Unit and integration tests carry the
    behavioral coverage. Revisit when the host execution policy is understood.
12. **Row verification policy.** A feature row is `verified` when every
    capability it names that can exist inside the libraries is implemented,
    tested, documented and evidenced, and the remaining work is host-only
    integration (native OS API, window/UI widget, external process, printer
    driver or spooler, CLI wiring) that is listed verbatim in the row notes.
    Documented input subsets are acceptable when the unsupported constructs are
    typed and reported. A row is `in-progress` only when a library-level
    capability named by the row is still missing. A row is `replaced` when a
    retired Adobe-specific integration is delivered as a local file-based
    equivalent under ADR 0008. All three terminal states are accepted by
    milestone gates; `in-progress` and `planned` are not.
13. **E2E gate viewer.** `cargo xtask e2e` inside `cargo xtask ci` drives a
    built viewer via `--exe`; release verification reruns the journeys against
    the installed viewer, so a built-viewer PASS is never claimed as an
    installed-build PASS.
14. **Automatic OCR lifecycle.** Edit text on an image-only page runs OCR on one
    bounded worker, requests repaints while the job is live so the result is
    applied on arrival, and on window close cancels and waits synchronously for
    up to 2 s so the sidecar is killed before process exit; a worker still live
    at that bound is the documented exception. "Image-only" is a hard gate:
    automatic editable OCR runs only when the run model has no text block, the
    PDFium text layer extracts no non-whitespace text, and the page content has
    no text-showing, path-painting or shading operator. Editable OCR replaces
    the page `/Contents`, so anything else (text in a Form XObject, unloadable
    fonts, vector highlights) is refused with the status "This page has content
    that OCR would replace. Use Make page editable to continue."; the explicit
    Recognize text / Make page editable controls remain the only destructive
    path. A page whose content is a Form XObject is refused even when the form
    only paints an image and needs one explicit Make page editable click
    (`docs/evidence/ui/T-0410.md`).
15. **Text-first selection scope.** Text-first/nearest-line hit testing is
    scoped to the Edit text action; ordinary clicks keep topmost-object order so
    the whole-page image stays selectable for move, resize and delete.
16. **Pointer input on this host.** Pointer input cannot be synthesized on the
    agent host. Pointer journeys are opt-in (`--pointer-input` / `-PointerInput`)
    and report SKIP (`pointer_input_unavailable`) there; UIA journeys and the
    deterministic widget tests carry the coverage (see
    `orchestration/blockers/T-0401.md`).
