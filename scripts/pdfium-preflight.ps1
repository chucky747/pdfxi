# Shared preflight for every script that starts the viewer for tests.
#
# A release viewer loads pdfium.dll only from its own directory. Starting a
# build without the DLL opens a window that shows a raw loader error, and the
# test fails late with a confusing result. These scripts call this check before
# they start any process or window.
#
# Dot-source this file and call Assert-ViewerPdfium. The function writes one
# actionable line and exits with code 1 when the DLL is absent; otherwise it
# returns the resolved DLL path so callers can pass it to the PDFium checker.
#
# The only accepted DLL is <exeDir>\pdfium.dll. A -PdfiumPath elsewhere is
# rejected: a release viewer ignores PDFIUM_PATH and loads only the file beside
# itself, so accepting another path would let the viewer fail after the check
# has passed.

function Assert-ViewerPdfium {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory = $true)][string]$Exe,
        # Optional explicit path; must resolve to <exeDir>\pdfium.dll.
        [string]$PdfiumPath = ''
    )

    $exeName = Split-Path -Leaf $Exe
    $exeDir = Split-Path -Parent $Exe
    if (-not $exeDir) { $exeDir = '.' }
    $expected = Join-Path $exeDir 'pdfium.dll'
    if (Test-Path -LiteralPath $expected -PathType Leaf) {
        return (Resolve-Path -LiteralPath $expected).Path
    }

    $source = if ($env:LOCALAPPDATA) {
        Join-Path $env:LOCALAPPDATA 'pdfxi\pdfium\bin\pdfium.dll'
    } else {
        'the PDFium cache created by scripts/fetch-pdfium.ps1'
    }
    if ($PdfiumPath) {
        if (Test-Path -LiteralPath $PdfiumPath -PathType Leaf) {
            Write-Output "pdfium.dll is at $PdfiumPath, but the viewer loads only $expected. Copy the pinned DLL there."
        } else {
            Write-Output "pdfium.dll is missing at $PdfiumPath. Copy the pinned DLL from $source to $expected."
        }
    } else {
        Write-Output "pdfium.dll is missing beside $exeName. Copy the pinned DLL from $source to $expected."
    }
    exit 1
}