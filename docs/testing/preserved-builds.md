# Preserved release builds for regression journeys

Some journeys must run against an older release to prove a fix. The packaged
portable ZIPs under `target/package/` are immutable inputs; expand the one you
need under `target/e2e/` and never edit it.

## Expand 0.1.9

Run this from the repository root in Windows PowerShell 5.1. It verifies the
published `.sha256` before extracting, so a corrupted or swapped archive stops
before anything is written.

```powershell
$zip = 'target/package/pdfxi-portable-0.1.9-windows-x86_64.zip'
$expected = ((Get-Content "$zip.sha256" -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
$actual = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $expected) { throw "SHA-256 mismatch for $zip`: $actual" }
$dest = 'target/e2e/preserved-0.1.9'
New-Item -ItemType Directory -Force -Path $dest | Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::ExtractToDirectory(
    (Resolve-Path -LiteralPath $zip).Path,
    (Resolve-Path -LiteralPath $dest).Path)
Get-Item (Join-Path $dest 'pdfxi-ui.exe') |
    Select-Object FullName, @{n='SHA256';e={(Get-FileHash $_.FullName -Algorithm SHA256).Hash}},
        @{n='FileVersion';e={$_.VersionInfo.FileVersion}}
```

Expected output for the checked-in 0.1.9 package:

| Item | Value |
|---|---|
| ZIP SHA-256 | `A7F7F0D9F6E6A558C6368607C4A52CB66E7E70E9205C55B3854D32B52E2BCBF4` |
| `pdfxi-ui.exe` SHA-256 | `A679EA15095DB9D7C8D2C80B4B47A0B1799B69FB0815D0FC12D4CF27FB939FE4` |
| `pdfxi-ui.exe` FileVersion | `0.1.9` |
| `pdfxi.exe` SHA-256 | `A1C440E385B372835DD44BDD0E016752EDCD599C7D607F7E1AE38C808BF36AEF` |

The expanded tree is a build artifact: it lives under `target/` and is not
committed. Do not launch the preserved viewer while a person is using the
installed app; the e2e runner pins the process it starts and leaves other
viewers alone, but only the orchestrator or the human-tester runs journeys.

## Using a preserved build in a journey

```powershell
cargo xtask e2e --suite smoke --journey bug-004-line-selection --pointer-input `
  --exe target\e2e\preserved-0.1.9\pdfxi-ui.exe
```

The companion CLI is picked up from the same directory (`pdfxi.exe`) unless
`--cli` is passed. Pointer journeys need `--pointer-input`; without it they
report `SKIP (pointer_input_unavailable)`.
