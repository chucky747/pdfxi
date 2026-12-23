# ADR 0021 - macOS and Linux releases

- Status: accepted
- Date: 2026-12-23
- Task: T-0618 (cards `my021oq1-mp-jy2xbf` and `my023x3v-ms-hhsb7z`)
- Supersedes: the platform scope in points 1 and 2 of [ADR 0020](0020-windows-x64-release-scope-and-plat-002-waiver.md)

## Context

ADR 0020 made Windows x64 the only release target. On 2026-12-23 the owner asked for
a macOS release, built in the macOS VM on MOM PC, and for a Linux release, built on
Linux Mint.

## Decision

1. PDFXI is also released as a `.deb` for x86_64 Linux and as `.dmg` files for macOS
   (Intel and Apple Silicon). `scripts/package-unix.sh` builds both kinds on the system
   they are for, with the same pinned PDFium release as Windows.
2. The first of these releases is 0.1.17. It has no Windows installer. On GitHub it is
   not marked as the latest release, so the Windows download stays the main one.
3. The macOS app is signed ad hoc only and is not notarized, because there is no Apple
   Developer certificate. Every release says so.
4. A build that could not be started is released only with a plain statement of that.
   This applies to the Apple Silicon file: the VM is an Intel machine.
5. Printing on both systems uses the CUPS `lp` command and the default printer.
6. The Windows rules of ADR 0020 (signing, installer-only, publication guard) stay.

## Consequences

- Text recognition in the viewer, reading aloud and the virtual PDF printer use Windows components.
  They report that they are not available on macOS and Linux.
- The macOS app does not declare PDF as a document type, because the viewer does not
  receive a file that Finder asks it to open.
- The macOS app needs macOS 13, because the pinned PDFium library does.
- The `.deb` needs glibc 2.39: Linux Mint 22, Ubuntu 24.04 or newer.
- The publication guard `scripts/publish.ps1` still covers Windows only.
