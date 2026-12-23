# Installed-build UI smoke for PDFXI (Windows, UI Automation).
#
# Runs the installed viewer against deterministic fixtures and checks the
# behaviours that unit tests cannot prove: the window opens, the accessibility
# tree has no unnamed invokable controls, text search reaches real page text,
# password-protected files unlock, page rotation keeps bookmarks, a dirty
# window close prompts, a deep page tree does not crash, form fields load and
# accept a UI Automation SetValue, and a real drag-select + Ctrl+C reaches the
# clipboard. The selection group snapshots every clipboard format before it
# writes the sentinel and restores the whole snapshot in a finally, retrying
# transient clipboard-busy failures. Stream-backed HGLOBAL formats (DIB, PNG,
# custom) are restored as MemoryStreams because that is the only shape WinForms
# writes as raw bytes. If a format cannot be copied faithfully the clipboard
# half reports SKIP before touching the clipboard; the drag and selection-count
# assertions still run because they do not write it. It generates the protected, rotated, deep
# and selection fixtures
# with the installed CLI and uses the bundled PDFium checker as an independent
# reader. It writes screenshots and a log under -OutDir and exits non-zero on
# the first failed group. Exit codes: 0 PASS, 1 failed assertion, 2 SKIPPED
# (skips present, no failures). A release PASS requires skips=0.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/ui-smoke.ps1 `
#     -Exe "$env:LOCALAPPDATA\Programs\PDFXI\pdfxi-ui.exe"
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/ui-smoke.ps1 -SelfTest
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/ui-smoke.ps1 -ClipboardSelfTest
#
# -ClipboardSelfTest is a viewer-free check of the clipboard save/restore. It
# uses an in-memory fake provider and an in-memory DataObject read through COM
# IDataObject.GetData (TYMED_HGLOBAL): it proves byte[] stream formats corrupt,
# MemoryStream restores the raw bytes, the old text-only save loses pictures and
# file lists, retries work, and a midway failure still restores. It never
# touches the real clipboard.
#
# -SelfTest is a viewer-free check of the chord-abort -> SKIP -> exit 2 path.
# The viewer needs pdfium.dll copied beside it (source:
# %LOCALAPPDATA%\pdfxi\pdfium\bin\pdfium.dll); the check runs before the
# first window opens. The CLI defaults to the viewer's directory.

[CmdletBinding(DefaultParameterSetName = 'Run')]
param(
    [Parameter(Mandatory = $true, ParameterSetName = 'Run')][string]$Exe,
    [Parameter(ParameterSetName = 'Run')][string]$Cli = '',
    [Parameter(ParameterSetName = 'Run')][string]$FixtureDir = '',
    [string]$OutDir = '',
    [Parameter(ParameterSetName = 'Run')][string]$PdfiumPath = '',
    [Parameter(ParameterSetName = 'Run')][int]$WaitMs = 3500,
    [Parameter(Mandatory = $true, ParameterSetName = 'SelfTest')][switch]$SelfTest,
    [Parameter(Mandatory = $true, ParameterSetName = 'ClipboardSelfTest')][switch]$ClipboardSelfTest
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if (-not $OutDir) { $OutDir = Join-Path $root 'target\tmp\ui-smoke' }
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$script:Passes = 0
$script:Failures = 0
$script:Skips = 0
$script:Log = Join-Path $OutDir $(if ($SelfTest) { 'ui-smoke-selftest.log' } else { 'ui-smoke.log' })
Remove-Item -LiteralPath $script:Log -Force -ErrorAction SilentlyContinue

function Write-SmokePass {
    param([string]$Message)
    $script:Passes++
    $line = "PASS $Message"
    Write-Output $line
    Add-Content -LiteralPath $script:Log -Value $line
}

function Write-SmokeFail {
    param([string]$Message)
    $script:Failures++
    $line = "FAIL $Message"
    Write-Output $line
    Add-Content -LiteralPath $script:Log -Value $line
}

function Write-SmokeSkip {
    param([string]$Message)
    $script:Skips++
    $line = "SKIP $Message"
    Write-Output $line
    Add-Content -LiteralPath $script:Log -Value $line
}

function Complete-Smoke {
    # One exit point with three distinct, machine-readable summaries. A skip is
    # never printed as a PASS; callers that require a clean gate check skips=0.
    if ($script:Failures -gt 0) {
        Write-Output "UI SMOKE FAILED: passes=$($script:Passes) failures=$($script:Failures) skips=$($script:Skips)"
        Write-Output "log: $($script:Log)"
        exit 1
    }
    if ($script:Skips -gt 0) {
        Write-Output "UI SMOKE SKIPPED: passes=$($script:Passes) failures=0 skips=$($script:Skips)"
        Write-Output "log: $($script:Log)"
        exit 2
    }
    Write-Output "UI SMOKE PASS: passes=$($script:Passes) failures=0 skips=$($script:Skips)"
    Write-Output "log: $($script:Log)"
    exit 0
}

# --- clipboard provider -----------------------------------------------------
# Every clipboard read/write goes through one function table so the viewer-free
# self-test can substitute a fake. The real table uses System.Windows.Forms;
# the fake keeps an ordered format->value map in memory and never touches the
# user's clipboard. A snapshot copies every present format, not just text.

function New-PdfxiRealClipboardProvider {
    Add-Type -AssemblyName System.Windows.Forms
    @{
        Name = 'real'
        GetFormats = {
            $object = [System.Windows.Forms.Clipboard]::GetDataObject()
            if ($null -eq $object) { return @() }
            return @($object.GetFormats($false))
        }
        GetData = {
            param([string]$Format)
            $object = [System.Windows.Forms.Clipboard]::GetDataObject()
            if ($null -eq $object) { return $null }
            # The comma keeps a byte[]/string[] as one value; without it the
            # pipeline would unroll it into an object[].
            return ,$object.GetData($Format, $false)
        }
        SetDataObject = {
            param($DataObject)
            [System.Windows.Forms.Clipboard]::SetDataObject($DataObject, $true)
        }
        GetText = {
            if ([System.Windows.Forms.Clipboard]::ContainsText()) {
                return [System.Windows.Forms.Clipboard]::GetText()
            }
            return ''
        }
        SetText = {
            param([string]$Text)
            [System.Windows.Forms.Clipboard]::SetText($Text)
        }
        Clear = {
            [System.Windows.Forms.Clipboard]::Clear()
        }
    }
}

function New-PdfxiClipboardStream {
    # A positioned MemoryStream is what WinForms writes as raw HGLOBAL bytes.
    param([byte[]]$Bytes)
    $stream = New-Object System.IO.MemoryStream
    if ($null -ne $Bytes -and $Bytes.Length -gt 0) { $stream.Write($Bytes, 0, $Bytes.Length) }
    $stream.Position = 0
    return $stream
}

function Read-PdfxiStreamBytes {
    param([System.IO.Stream]$Stream)
    if ($Stream -is [System.IO.MemoryStream] -and $Stream.CanSeek) {
        $position = $Stream.Position
        $Stream.Position = 0
        try { return ,$Stream.ToArray() } finally { $Stream.Position = $position }
    }
    $memory = New-Object System.IO.MemoryStream
    $Stream.CopyTo($memory)
    return ,$memory.ToArray()
}

function New-PdfxiBinaryFormatterBytes {
    # WinForms writes a byte[] HGLOBAL by BinaryFormatter-serialising it. A real
    # consumer sees the serialized blob, never the raw bytes. The fake uses the
    # same formatter so a byte[] restore is exposed as corruption.
    param([byte[]]$Bytes)
    $formatter = New-Object System.Runtime.Serialization.Formatters.Binary.BinaryFormatter
    $memory = New-Object System.IO.MemoryStream
    try {
        $formatter.Serialize($memory, $Bytes)
        return ,$memory.ToArray()
    } finally { $memory.Dispose() }
}
function New-PdfxiFakeClipboardProvider {
    # Same surface as the real provider. State is an ordered dictionary of
    # format -> value as an external consumer would see it; Writes records every
    # mutation; Stats counts SetDataObject calls and injected failures.
    param(
        [hashtable]$Initial = @{},
        [int]$FailSetDataObjectTimes = 0
    )
    $state = [ordered]@{}
    foreach ($key in $Initial.Keys) { $state[$key] = $Initial[$key] }
    $writes = New-Object System.Collections.Generic.List[string]
    $stats = @{ SetDataObjectCalls = 0; RemainingFailures = $FailSetDataObjectTimes }
    @{
        Name = 'fake'
        State = $state
        Writes = $writes
        Stats = $stats
        GetFormats = { @($state.Keys) }.GetNewClosure()
        GetData = {
            param([string]$Format)
            if ($state.Contains($Format)) {
                $value = $state[$Format]
                if ($value -is [System.IO.MemoryStream]) {
                    return (New-PdfxiClipboardStream -Bytes $value.ToArray())
                }
                return ,$value
            }
            return $null
        }.GetNewClosure()
        SetDataObject = {
            param($DataObject)
            $stats.SetDataObjectCalls++
            if ($stats.RemainingFailures -gt 0) {
                $stats.RemainingFailures--
                throw (New-Object System.IO.IOException('simulated clipboard busy'))
            }
            $state.Clear()
            foreach ($format in @($DataObject.GetFormats($false))) {
                $value = $DataObject.GetData($format, $false)
                if ($value -is [byte[]]) {
                    # BinaryFormatter-serialised, matching the real HGLOBAL.
                    $state[$format] = New-PdfxiBinaryFormatterBytes -Bytes $value
                } elseif ($value -is [System.IO.Stream]) {
                    $state[$format] = New-PdfxiClipboardStream -Bytes (Read-PdfxiStreamBytes -Stream $value)
                } elseif ($value -is [System.Drawing.Bitmap]) {
                    $state[$format] = [System.Drawing.Bitmap]$value.Clone()
                } else {
                    $state[$format] = $value
                }
            }
            $writes.Add('SetDataObject')
        }.GetNewClosure()
        GetText = {
            foreach ($name in @('UnicodeText', 'Text')) {
                if ($state.Contains($name) -and $null -ne $state[$name]) { return [string]$state[$name] }
            }
            return ''
        }.GetNewClosure()
        SetText = {
            param([string]$Text)
            $state.Clear()
            $state['UnicodeText'] = $Text
            $writes.Add('SetText')
        }.GetNewClosure()
        Clear = {
            $state.Clear()
            $writes.Add('Clear')
        }.GetNewClosure()
    }
}

function Copy-PdfxiClipboardValue {
    # Return a detached copy so later clipboard changes cannot mutate a saved
    # snapshot. Stream-backed HGLOBAL formats (DIB, PNG, Locale, custom) stay
    # Kind='Stream' and are restored as a MemoryStream: WinForms writes raw
    # bytes only for a Stream, while a byte[] is BinaryFormatter-serialised.
    param($Value)
    if ($null -eq $Value) { return @{ Supported = $false; Kind = 'Null'; Value = $null } }
    if ($Value -is [string]) { return @{ Supported = $true; Kind = 'Text'; Value = [string]$Value } }
    if ($Value -is [string[]]) { return @{ Supported = $true; Kind = 'StringArray'; Value = [string[]]$Value.Clone() } }
    if ($Value -is [byte[]]) { return @{ Supported = $true; Kind = 'Stream'; Value = [byte[]]$Value.Clone() } }
    if ($Value -is [System.IO.MemoryStream]) { return @{ Supported = $true; Kind = 'Stream'; Value = $Value.ToArray() } }
    if ($Value -is [System.IO.Stream]) {
        $memory = New-Object System.IO.MemoryStream
        $Value.CopyTo($memory)
        return @{ Supported = $true; Kind = 'Stream'; Value = $memory.ToArray() }
    }
    if ($Value -is [System.Drawing.Bitmap]) {
        return @{ Supported = $true; Kind = 'Bitmap'; Value = [System.Drawing.Bitmap]$Value.Clone() }
    }
    # Other Image types (for example Metafile) would be rasterized by a Bitmap
    # copy, so they are not restorable exactly: the caller must SKIP instead.
    return @{ Supported = $false; Kind = 'Unsupported'; Value = $null }
}

function Get-PdfxiClipboardSnapshot {
    # Capture every format before any write. Skip is true only when the read or
    # a format copy fails; the selection group then reports SKIP and never
    # calls SetText, SetDataObject or Clear.
    param([Parameter(Mandatory = $true)]$Provider)
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    $snapshot = [pscustomobject]@{
        Skip = $false
        Reason = ''
        Empty = $false
        Entries = @()
    }
    try {
        $formats = @(& $Provider.GetFormats)
    } catch {
        $snapshot.Skip = $true
        $snapshot.Reason = "clipboard_unreadable: $($_.Exception.Message)"
        return $snapshot
    }
    if (-not $formats.Count) {
        $snapshot.Empty = $true
        return $snapshot
    }
    $entries = New-Object System.Collections.Generic.List[object]
    foreach ($format in $formats) {
        try {
            $value = & $Provider.GetData $format
        } catch {
            $snapshot.Skip = $true
            $snapshot.Reason = "clipboard_format_unreadable: $format ($($_.Exception.Message))"
            return $snapshot
        }
        $copy = Copy-PdfxiClipboardValue -Value $value
        if (-not $copy.Supported) {
            $snapshot.Skip = $true
            $snapshot.Reason = "clipboard_format_unsupported: $format"
            return $snapshot
        }
        $entries.Add([pscustomobject]@{
            Format = [string]$format
            Kind = $copy.Kind
            Value = $copy.Value
        })
    }
    $snapshot.Entries = $entries.ToArray()
    return $snapshot
}

function Restore-PdfxiClipboardSnapshot {
    # Put the saved formats back. Streams are rebuilt as MemoryStream copies so
    # WinForms writes the raw HGLOBAL bytes instead of a BinaryFormatter blob.
    # Retry transient clipboard-busy failures; the caller reports the final one
    # as a visible FAIL and keeps a non-zero smoke exit.
    param(
        [Parameter(Mandatory = $true)]$Provider,
        [Parameter(Mandatory = $true)]$Snapshot,
        [int]$Retries = 5,
        [int]$DelayMs = 200
    )
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    if ($Snapshot.Skip) { return $false }
    if ($Retries -lt 1) { $Retries = 1 }
    $lastError = $null
    for ($attempt = 1; $attempt -le $Retries; $attempt++) {
        try {
            if ($Snapshot.Empty) {
                & $Provider.Clear
            } else {
                $dataObject = New-Object System.Windows.Forms.DataObject
                foreach ($entry in $Snapshot.Entries) {
                    $value = $entry.Value
                    switch ($entry.Kind) {
                        'Stream' { $value = New-PdfxiClipboardStream -Bytes $entry.Value }
                        'StringArray' { $value = [string[]]$entry.Value.Clone() }
                        'Bitmap' { $value = [System.Drawing.Bitmap]$entry.Value.Clone() }
                    }
                    $dataObject.SetData($entry.Format, $false, $value)
                }
                & $Provider.SetDataObject $dataObject
            }
            return $true
        } catch {
            $lastError = $_
            if ($attempt -lt $Retries) { Start-Sleep -Milliseconds $DelayMs }
        }
    }
    throw "clipboard could not be restored after $Retries attempt(s): $($lastError.Exception.Message)"
}

function Get-PdfxiClipboardText {
    param([Parameter(Mandatory = $true)]$Provider)
    return [string](& $Provider.GetText)
}

function Set-PdfxiClipboardText {
    param(
        [Parameter(Mandatory = $true)]$Provider,
        [Parameter(Mandatory = $true)][string]$Text
    )
    & $Provider.SetText $Text
}

function New-PdfxiTestBitmap {
    param([int]$Width = 3, [int]$Height = 2)
    Add-Type -AssemblyName System.Drawing
    $bitmap = New-Object System.Drawing.Bitmap $Width, $Height
    $bitmap.SetPixel(0, 0, [System.Drawing.Color]::FromArgb(255, 10, 20, 30))
    $bitmap.SetPixel(($Width - 1), ($Height - 1), [System.Drawing.Color]::FromArgb(255, 200, 210, 220))
    return $bitmap
}

function Copy-PdfxiClipboardState {
    param([System.Collections.Specialized.OrderedDictionary]$State)
    $copy = [ordered]@{}
    foreach ($key in $State.Keys) {
        $value = $State[$key]
        if ($value -is [byte[]]) { $copy[$key] = [byte[]]$value.Clone() }
        elseif ($value -is [System.IO.Stream]) { $copy[$key] = New-PdfxiClipboardStream -Bytes (Read-PdfxiStreamBytes -Stream $value) }
        elseif ($value -is [string[]]) { $copy[$key] = [string[]]$value.Clone() }
        elseif ($value -is [System.Drawing.Bitmap]) { $copy[$key] = [System.Drawing.Bitmap]$value.Clone() }
        else { $copy[$key] = $value }
    }
    return $copy
}

function Test-PdfxiClipboardValueEqual {
    param($Left, $Right)
    if ($Left -is [System.IO.Stream] -or $Right -is [System.IO.Stream]) {
        if (-not ($Left -is [System.IO.Stream]) -or -not ($Right -is [System.IO.Stream])) { return $false }
        $leftBytes = Read-PdfxiStreamBytes -Stream $Left
        $rightBytes = Read-PdfxiStreamBytes -Stream $Right
        if ($leftBytes.Length -ne $rightBytes.Length) { return $false }
        for ($i = 0; $i -lt $leftBytes.Length; $i++) { if ($leftBytes[$i] -ne $rightBytes[$i]) { return $false } }
        return $true
    }
    if ($Left -is [byte[]] -or $Right -is [byte[]]) {
        if (-not ($Left -is [byte[]]) -or -not ($Right -is [byte[]])) { return $false }
        if ($Left.Length -ne $Right.Length) { return $false }
        for ($i = 0; $i -lt $Left.Length; $i++) { if ($Left[$i] -ne $Right[$i]) { return $false } }
        return $true
    }
    if ($Left -is [string[]] -or $Right -is [string[]]) {
        if (-not ($Left -is [string[]]) -or -not ($Right -is [string[]])) { return $false }
        if ($Left.Count -ne $Right.Count) { return $false }
        for ($i = 0; $i -lt $Left.Count; $i++) { if ($Left[$i] -ne $Right[$i]) { return $false } }
        return $true
    }
    if ($Left -is [System.Drawing.Bitmap] -or $Right -is [System.Drawing.Bitmap]) {
        if (-not ($Left -is [System.Drawing.Bitmap]) -or -not ($Right -is [System.Drawing.Bitmap])) { return $false }
        if ($Left.Width -ne $Right.Width -or $Left.Height -ne $Right.Height) { return $false }
        for ($x = 0; $x -lt $Left.Width; $x++) {
            for ($y = 0; $y -lt $Left.Height; $y++) {
                if ($Left.GetPixel($x, $y).ToArgb() -ne $Right.GetPixel($x, $y).ToArgb()) { return $false }
            }
        }
        return $true
    }
    return ([string]$Left -eq [string]$Right)
}

function Test-PdfxiClipboardStateEqual {
    param($Left, $Right)
    $leftKeys = @($Left.Keys | Sort-Object)
    $rightKeys = @($Right.Keys | Sort-Object)
    if (($leftKeys -join '|') -ne ($rightKeys -join '|')) { return $false }
    foreach ($key in $leftKeys) {
        if (-not (Test-PdfxiClipboardValueEqual -Left ($Left[$key]) -Right ($Right[$key]))) { return $false }
    }
    return $true
}

function Invoke-PdfxiLegacyClipboardCycle {
    # The exact pre-T-0514 algorithm: save GetText, write the sentinel, read the
    # sentinel, then SetText/clear. Kept only as the red control for the
    # harness; the live smoke path no longer uses it.
    param($Provider, [string]$Sentinel)
    $saved = $null
    try { $saved = & $Provider.GetText } catch { $saved = $null }
    & $Provider.SetText $Sentinel
    $read = & $Provider.GetText
    if ([string]::IsNullOrEmpty($saved)) { & $Provider.Clear }
    else { & $Provider.SetText $saved }
    return $read
}


function Invoke-PdfxiClipboardSentinelRoundTrip {
    # The one clipboard group entry the run uses. It snapshots every format,
    # writes the sentinel, invokes the body, and restores in finally with a
    # bounded retry. The body receives the provider so the self-test can call
    # this exact function with a fake.
    param(
        [Parameter(Mandatory = $true)]$Provider,
        [Parameter(Mandatory = $true)][scriptblock]$Body,
        [string]$Sentinel = 'PDFXI UI smoke clipboard sentinel',
        [int]$RestoreRetries = 5,
        [int]$RestoreDelayMs = 200
    )
    $snapshot = Get-PdfxiClipboardSnapshot -Provider $Provider
    if ($snapshot.Skip) {
        return [pscustomobject]@{
            Status = 'SKIP'
            Reason = $snapshot.Reason
            Restored = $true
            BodyError = $null
            RestoreError = $null
            BodySkipped = $false
            Snapshot = $snapshot
        }
    }
    $bodyError = $null
    $restoreError = $null
    $bodySkipped = $false
    $skipsBefore = $script:Skips
    try {
        Set-PdfxiClipboardText -Provider $Provider -Text $Sentinel
        & $Body $Provider
    } catch {
        $bodyError = $_
    } finally {
        # The body reports its own host limits with Write-SmokeSkip (a focus
        # denial is not a product failure). Remember that so the reporter does
        # not log a full clipboard assertion on a skipped body.
        $bodySkipped = ($script:Skips -gt $skipsBefore)
        try {
            [void](Restore-PdfxiClipboardSnapshot -Provider $Provider -Snapshot $snapshot `
                -Retries $RestoreRetries -DelayMs $RestoreDelayMs)
        } catch {
            $restoreError = $_
        }
    }
    $status = if ($restoreError) { 'FAIL' } elseif ($bodyError) { 'FAIL' } else { 'PASS' }
    return [pscustomobject]@{
        Status = $status
        Reason = if ($restoreError) { 'clipboard could not be restored' } elseif ($bodyError) { $bodyError.Exception.Message } else { '' }
        Restored = ($null -eq $restoreError)
        BodyError = $bodyError
        RestoreError = $restoreError
        BodySkipped = $bodySkipped
        Snapshot = $snapshot
    }
}

function Write-PdfxiClipboardResult {
    # The run's single reporter. A restore failure is never just a log line:
    # it raises the smoke failure counter, which makes Complete-Smoke exit 1.
    param([Parameter(Mandatory = $true)]$Result)
    switch ($Result.Status) {
        'SKIP' {
            Write-SmokeSkip "clipboard assertion: $($Result.Reason); clipboard left untouched"
        }
        'FAIL' {
            if ($Result.RestoreError) {
                Write-SmokeFail "clipboard could not be restored: $($Result.RestoreError.Exception.Message)"
                Add-Content -LiteralPath $script:Log -Value "CLIPBOARD restore=failed $($Result.RestoreError.Exception.Message)"
            } elseif ($Result.BodyError) {
                Write-SmokeFail "selection copy: $($Result.BodyError.Exception.Message)"
            }
        }
        default {
            # A body skip (focus denied) restored the snapshot but never ran the
            # assertion; do not log it as a completed full-format clipboard test.
            if ($Result.BodySkipped) {
                Add-Content -LiteralPath $script:Log -Value ("CLIPBOARD assertion=skipped; snapshot restored ({0} formats)" -f $Result.Snapshot.Entries.Count)
            } else {
                Add-Content -LiteralPath $script:Log -Value ("CLIPBOARD restore=all formats ({0})" -f $Result.Snapshot.Entries.Count)
            }
        }
    }
}

function Invoke-PdfxiClipboardSelfTest {
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    if (-not ('PdfxiClipboardHgProbe' -as [type])) {
        $csharp = 'using System; using System.Runtime.InteropServices; using System.Runtime.InteropServices.ComTypes; using System.Windows.Forms; public static class PdfxiClipboardHgProbe { [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr h); [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr h); [DllImport("kernel32.dll")] static extern UIntPtr GlobalSize(IntPtr h); [DllImport("ole32.dll")] static extern void ReleaseStgMedium(ref STGMEDIUM m); static short Cf(string format) { int id = DataFormats.GetFormat(format).Id; return id > 32767 ? (short)(id - 65536) : (short)id; } public static byte[] Get(DataObject obj, string format) { var com = (System.Runtime.InteropServices.ComTypes.IDataObject)obj; var fmt = new FORMATETC(); fmt.cfFormat = Cf(format); fmt.dwAspect = DVASPECT.DVASPECT_CONTENT; fmt.lindex = -1; fmt.tymed = TYMED.TYMED_HGLOBAL; STGMEDIUM med; com.GetData(ref fmt, out med); if (med.tymed == TYMED.TYMED_NULL) return null; try { int size = (int)GlobalSize(med.unionmember); IntPtr p = GlobalLock(med.unionmember); try { var b = new byte[size]; Marshal.Copy(p, b, 0, size); return b; } finally { GlobalUnlock(med.unionmember); } } finally { ReleaseStgMedium(ref med); } } }'
        Add-Type -ReferencedAssemblies System.Windows.Forms -TypeDefinition $csharp
    }
    $script:ClipboardSelfTestPasses = 0
    $script:ClipboardSelfTestFailures = 0
    $say = {
        param([bool]$Ok, [string]$Message)
        if ($Ok) {
            $script:ClipboardSelfTestPasses++
            Write-Host "PASS $Message"
        } else {
            $script:ClipboardSelfTestFailures++
            Write-Host "FAIL $Message"
        }
    }
    $sameBytes = {
        param($Left, $Right)
        if ($null -eq $Left -or $null -eq $Right) { return $false }
        if ($Left.Length -ne $Right.Length) { return $false }
        for ($i = 0; $i -lt $Left.Length; $i++) { if ($Left[$i] -ne $Right[$i]) { return $false } }
        return $true
    }

    # --- red control: the frozen pre-T-0514 text-only save loses non-text ----
    $imageCase = New-PdfxiFakeClipboardProvider -Initial @{
        'Bitmap' = (New-PdfxiTestBitmap)
        'PNG' = (New-PdfxiClipboardStream -Bytes ([byte[]](1, 2, 3, 4)))
        'DeviceIndependentBitmap' = (New-PdfxiClipboardStream -Bytes ([byte[]](5, 6, 7, 8)))
    }
    $imageBefore = Copy-PdfxiClipboardState -State $imageCase.State
    [void](Invoke-PdfxiLegacyClipboardCycle -Provider $imageCase -Sentinel 'PDFXI sentinel')
    & $say (-not (Test-PdfxiClipboardStateEqual -Left $imageBefore -Right $imageCase.State)) `
        'legacy text-only save loses a picture clipboard (BUG-063 red)'
    & $say (-not $imageCase.State.Contains('Bitmap')) `
        'legacy save drops the picture format'

    $fileCase = New-PdfxiFakeClipboardProvider -Initial @{
        'FileDrop' = [string[]]@('C:\tmp\alpha.txt', 'C:\tmp\beta.pdf')
    }
    $fileBefore = Copy-PdfxiClipboardState -State $fileCase.State
    [void](Invoke-PdfxiLegacyClipboardCycle -Provider $fileCase -Sentinel 'PDFXI sentinel')
    & $say (-not (Test-PdfxiClipboardStateEqual -Left $fileBefore -Right $fileCase.State)) `
        'legacy text-only save loses a file-list clipboard (BUG-063 red)'

    $mixedCase = New-PdfxiFakeClipboardProvider -Initial @{
        'UnicodeText' = 'original text'
        'HTML Format' = '<b>original</b>'
        'FileDrop' = [string[]]@('C:\tmp\alpha.txt')
        'Bitmap' = (New-PdfxiTestBitmap 2 2)
        'CustomFormat' = (New-PdfxiClipboardStream -Bytes ([byte[]](9, 8, 7)))
    }
    $mixedBefore = Copy-PdfxiClipboardState -State $mixedCase.State
    [void](Invoke-PdfxiLegacyClipboardCycle -Provider $mixedCase -Sentinel 'PDFXI sentinel')
    & $say (-not (Test-PdfxiClipboardStateEqual -Left $mixedBefore -Right $mixedCase.State)) `
        'legacy text-only save loses a mixed-format clipboard (BUG-063 red)'

    # --- BLOCKER red/green: real DataObject HGLOBAL bytes (TYMED_HGLOBAL) ----
    $customBytes = [byte[]](1, 2, 3, 4)
    $dibBytes = [byte[]](40, 0, 0, 0, 1, 0, 0, 0, 1, 0, 24, 0, 0, 0, 0, 0)
    $legacyCustom = New-Object System.Windows.Forms.DataObject
    $legacyCustom.SetData('CustomFormat', $false, $customBytes)
    $legacyCustomHg = [PdfxiClipboardHgProbe]::Get($legacyCustom, 'CustomFormat')
    & $say ($null -ne $legacyCustomHg -and -not (& $sameBytes $customBytes $legacyCustomHg)) `
        'red: byte[] custom HGLOBAL is BinaryFormatter-serialized, not the raw bytes'
    $streamCustom = New-Object System.Windows.Forms.DataObject
    $streamCustom.SetData('CustomFormat', $false, (New-PdfxiClipboardStream -Bytes $customBytes))
    $streamCustomHg = [PdfxiClipboardHgProbe]::Get($streamCustom, 'CustomFormat')
    & $say (& $sameBytes $customBytes $streamCustomHg) `
        'green: MemoryStream custom HGLOBAL writes the raw bytes'
    $legacyDib = New-Object System.Windows.Forms.DataObject
    $legacyDib.SetData('DeviceIndependentBitmap', $false, $dibBytes)
    $legacyDibHg = [PdfxiClipboardHgProbe]::Get($legacyDib, 'DeviceIndependentBitmap')
    & $say ($null -ne $legacyDibHg -and -not (& $sameBytes $dibBytes $legacyDibHg)) `
        'red: byte[] DIB HGLOBAL is BinaryFormatter-serialized, not the raw bytes'
    $streamDib = New-Object System.Windows.Forms.DataObject
    $streamDib.SetData('DeviceIndependentBitmap', $false, (New-PdfxiClipboardStream -Bytes $dibBytes))
    $streamDibHg = [PdfxiClipboardHgProbe]::Get($streamDib, 'DeviceIndependentBitmap')
    & $say (& $sameBytes $dibBytes $streamDibHg) `
        'green: MemoryStream DIB HGLOBAL writes the raw bytes'
    $bitmapDibThrew = $false
    try {
        $bitmapDib = New-Object System.Windows.Forms.DataObject
        $bitmapDib.SetData('DeviceIndependentBitmap', $false, (New-PdfxiTestBitmap))
    } catch { $bitmapDibThrew = $true }
    & $say $bitmapDibThrew 'red: a Bitmap under CF_DIB throws NotSupportedException'

    # --- fake contract no longer hides the byte[] corruption ----------------
    $contractCase = New-PdfxiFakeClipboardProvider -Initial @{
        'CustomFormat' = (New-PdfxiClipboardStream -Bytes $customBytes)
    }
    $contractBefore = Copy-PdfxiClipboardState -State $contractCase.State
    $byteObject = New-Object System.Windows.Forms.DataObject
    $byteObject.SetData('CustomFormat', $false, $customBytes)
    & $contractCase.SetDataObject $byteObject
    & $say (-not (Test-PdfxiClipboardStateEqual -Left $contractBefore -Right $contractCase.State)) `
        'red: the fake reproduces byte[] BinaryFormatter corruption'

    # --- run entry: the exact function the smoke calls, with a fake ---------
    $entryState = @{ Read = $null }
    $entryCase = New-PdfxiFakeClipboardProvider -Initial @{
        'Bitmap' = (New-PdfxiTestBitmap)
        'PNG' = (New-PdfxiClipboardStream -Bytes ([byte[]](1, 2, 3, 4)))
        'DeviceIndependentBitmap' = (New-PdfxiClipboardStream -Bytes $dibBytes)
        'FileDrop' = [string[]]@('C:\tmp\alpha.txt')
    }
    $entryBefore = Copy-PdfxiClipboardState -State $entryCase.State
    $entry = Invoke-PdfxiClipboardSentinelRoundTrip -Provider $entryCase -RestoreRetries 3 -RestoreDelayMs 1 -Body {
        param($Provider)
        $entryState.Read = Get-PdfxiClipboardText -Provider $Provider
    }
    & $say ($entry.Status -eq 'PASS' -and $entry.Restored -and $entryState.Read -eq 'PDFXI UI smoke clipboard sentinel') `
        'run entry: PASS through the same group function the smoke uses'
    & $say (Test-PdfxiClipboardStateEqual -Left $entryBefore -Right $entryCase.State) `
        'run entry: the picture/file-list clipboard is restored exactly'

    $midCase = New-PdfxiFakeClipboardProvider -Initial @{
        'Bitmap' = (New-PdfxiTestBitmap)
        'FileDrop' = [string[]]@('C:\tmp\alpha.txt')
        'CustomFormat' = (New-PdfxiClipboardStream -Bytes $customBytes)
    }
    $midBefore = Copy-PdfxiClipboardState -State $midCase.State
    $mid = Invoke-PdfxiClipboardSentinelRoundTrip -Provider $midCase -RestoreRetries 3 -RestoreDelayMs 1 -Body {
        param($Provider)
        throw 'simulated smoke failure after the sentinel'
    }
    & $say ($mid.Status -eq 'FAIL' -and $mid.Restored -and $null -ne $mid.BodyError) `
        'run entry: a midway throw is reported FAIL but the clipboard is restored'
    & $say (Test-PdfxiClipboardStateEqual -Left $midBefore -Right $midCase.State) `
        'run entry: the midway failure still restores the exact clipboard'

    $skipEntryCase = New-PdfxiFakeClipboardProvider -Initial @{
        'Bitmap' = (New-PdfxiTestBitmap)
        'UnsupportedFormat' = [pscustomobject]@{ Kind = 'COM' }
    }
    $skipEntryBefore = Copy-PdfxiClipboardState -State $skipEntryCase.State
    $skipBodyRan = $false
    $skipEntry = Invoke-PdfxiClipboardSentinelRoundTrip -Provider $skipEntryCase -Body {
        param($Provider)
        $skipBodyRan = $true
    }
    & $say ($skipEntry.Status -eq 'SKIP' -and -not $skipBodyRan -and $skipEntryCase.Writes.Count -eq 0) `
        'run entry: a pre-flight skip never runs the body or writes the clipboard'
    & $say (Test-PdfxiClipboardStateEqual -Left $skipEntryBefore -Right $skipEntryCase.State) `
        'run entry: a pre-flight skip leaves the clipboard untouched'

    # A body that reports its own host-limit SKIP (focus denied) still restores
    # the snapshot, but the reporter must not log a full-format assertion.
    $bodySkipCase = New-PdfxiFakeClipboardProvider -Initial @{ 'UnicodeText' = 'keep me' }
    $bodySkipBefore = Copy-PdfxiClipboardState -State $bodySkipCase.State
    $bodySkip = Invoke-PdfxiClipboardSentinelRoundTrip -Provider $bodySkipCase -RestoreRetries 3 -RestoreDelayMs 1 -Body {
        param($Provider)
        Write-SmokeSkip 'clipboard assertion: selftest body skip'
    }
    & $say ($bodySkip.Status -eq 'PASS' -and $bodySkip.BodySkipped -and
            (Test-PdfxiClipboardStateEqual -Left $bodySkipBefore -Right $bodySkipCase.State)) `
        'run entry: a body skip is flagged and still restores the exact clipboard'
    Write-PdfxiClipboardResult -Result $bodySkip | Out-Null
    $bodySkipLog = if (Test-Path -LiteralPath $script:Log) { Get-Content -LiteralPath $script:Log -Raw } else { '' }
    & $say ($bodySkipLog -match 'CLIPBOARD assertion=skipped; snapshot restored' -and
            $bodySkipLog -notmatch 'CLIPBOARD restore=all formats') `
        'run entry: a body skip is not logged as a full clipboard restore'

    $retryCase = New-PdfxiFakeClipboardProvider -Initial @{
        'CustomFormat' = (New-PdfxiClipboardStream -Bytes $customBytes)
    } -FailSetDataObjectTimes 2
    $retryBefore = Copy-PdfxiClipboardState -State $retryCase.State
    $retry = Invoke-PdfxiClipboardSentinelRoundTrip -Provider $retryCase -RestoreRetries 5 -RestoreDelayMs 1 -Body { param($Provider) }
    & $say ($retry.Status -eq 'PASS' -and $retryCase.Stats.SetDataObjectCalls -eq 3 -and
            (Test-PdfxiClipboardStateEqual -Left $retryBefore -Right $retryCase.State)) `
        'run entry: restore retries through two transient clipboard-busy failures'

    $deadCase = New-PdfxiFakeClipboardProvider -Initial @{
        'CustomFormat' = (New-PdfxiClipboardStream -Bytes $customBytes)
    } -FailSetDataObjectTimes 99
    $dead = Invoke-PdfxiClipboardSentinelRoundTrip -Provider $deadCase -RestoreRetries 3 -RestoreDelayMs 1 -Body { param($Provider) }
    & $say ($dead.Status -eq 'FAIL' -and -not $dead.Restored -and
            $dead.Reason -eq 'clipboard could not be restored' -and
            $deadCase.Stats.SetDataObjectCalls -eq 3) `
        'run entry: an exhausted restore returns FAIL after the bounded retry'

    $beforeFailures = $script:Failures
    Write-PdfxiClipboardResult -Result $dead | Out-Null
    $logText = ''
    if (Test-Path -LiteralPath $script:Log) { $logText = (Get-Content -LiteralPath $script:Log -Raw) }
    & $say ($script:Failures -eq $beforeFailures + 1 -and $script:Failures -gt 0 -and
            $logText -match 'FAIL clipboard could not be restored') `
        'run entry: a failed restore emits the visible FAIL line and raises the smoke failure'
    $script:Failures = $beforeFailures

    # --- empty and text-only round trips through the run entry --------------
    $emptyCase = New-PdfxiFakeClipboardProvider
    $empty = Invoke-PdfxiClipboardSentinelRoundTrip -Provider $emptyCase -RestoreRetries 3 -RestoreDelayMs 1 -Body { param($Provider) }
    & $say ($empty.Status -eq 'PASS' -and $empty.Snapshot.Empty -and $emptyCase.State.Count -eq 0) `
        'a run through an empty clipboard restores it empty'

    $textCase = New-PdfxiFakeClipboardProvider -Initial @{ 'UnicodeText' = 'keep me' }
    $textBefore = Copy-PdfxiClipboardState -State $textCase.State
    $text = Invoke-PdfxiClipboardSentinelRoundTrip -Provider $textCase -RestoreRetries 3 -RestoreDelayMs 1 -Body { param($Provider) }
    & $say ($text.Status -eq 'PASS' -and (Test-PdfxiClipboardStateEqual -Left $textBefore -Right $textCase.State)) `
        'a run through a text-only clipboard restores it exactly'

    if ($script:ClipboardSelfTestFailures -gt 0) {
        Write-Host ("CLIPBOARD SELFTEST FAILED: passes={0} failures={1}" -f `
            $script:ClipboardSelfTestPasses, $script:ClipboardSelfTestFailures)
        return $false
    }
    Write-Host ("CLIPBOARD SELFTEST OK: {0} checks" -f $script:ClipboardSelfTestPasses)
    return $true
}

if ($ClipboardSelfTest) {
    $script:Log = Join-Path $OutDir 'ui-smoke-clipboard-selftest.log'
    Remove-Item -LiteralPath $script:Log -Force -ErrorAction SilentlyContinue
    $selfTestResult = Invoke-PdfxiClipboardSelfTest
    if ($selfTestResult -eq $true) { exit 0 } else { exit 1 }
}

function Test-PdfxiFrameworkChromeBounds {
    param([double]$Width, [double]$Height)
    # egui draws its scrollbar and panel-resize chrome as a thin bar with an
    # empty accessible name (around 9 physical pixels wide at 150% DPI). Skip
    # only that thin, long shape plus the tiny corner squares, never a
    # normal-sized app control.
    if ($Width -le 0 -or $Height -le 0) { return $false }
    if ($Width -le 4 -or $Height -le 4) { return $true }
    return (($Width -le 16 -and $Height -ge 24) -or ($Height -le 16 -and $Width -ge 24))
}

if ($SelfTest) {
    # Deterministic, viewer-free check of the ABORTED -> SKIP -> exit 2 path.
    # Real-Chord's env hook returns ABORTED without sending keys, so this proves
    # the skip summary and exit code rather than merely setting a counter.
    . (Join-Path $PSScriptRoot 'ui-harness.ps1')
    $chromeCases = @(
        @{ Width = 9; Height = 330; Expected = $true; Label = 'vertical scrollbar' }
        @{ Width = 741; Height = 9; Expected = $true; Label = 'horizontal scrollbar' }
        @{ Width = 3; Height = 3; Expected = $true; Label = 'tiny framework corner' }
        @{ Width = 80; Height = 24; Expected = $false; Label = 'ordinary button' }
    )
    foreach ($case in $chromeCases) {
        if ((Test-PdfxiFrameworkChromeBounds -Width $case.Width -Height $case.Height) -eq $case.Expected) {
            Write-SmokePass "framework chrome bounds: $($case.Label)"
        } else {
            Write-SmokeFail "framework chrome bounds: $($case.Label)"
        }
    }
    $env:PDFXI_UI_SMOKE_FORCE_CHORD_ABORT = '1'
    try {
        $chord = Real-Chord -Vk 0x11, 0x43
        Write-Output $chord
        if ($chord -match 'ABORTED') {
            Write-SmokeSkip 'clipboard assertion: keyboard_focus_unavailable (selftest forced chord abort)'
        } else {
            Write-SmokeFail 'selftest hook did not force an ABORTED chord'
        }
    } finally {
        Remove-Item Env:\PDFXI_UI_SMOKE_FORCE_CHORD_ABORT -ErrorAction SilentlyContinue
    }
    Complete-Smoke
}

if (-not $FixtureDir) { $FixtureDir = Join-Path $root 'fixtures\ui-smoke' }
$installDir = Split-Path $Exe -Parent
if (-not $Cli) { $Cli = Join-Path $installDir 'pdfxi.exe' }
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "viewer not found: $Exe" }
if (-not (Test-Path -LiteralPath $Cli -PathType Leaf)) { throw "CLI not found: $Cli" }
# Stop before the first window when the viewer cannot load PDFium.
. (Join-Path $PSScriptRoot 'pdfium-preflight.ps1')
$PdfiumPath = Assert-ViewerPdfium -Exe $Exe -PdfiumPath $PdfiumPath
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$Cli = (Resolve-Path -LiteralPath $Cli).Path

# The harness resolves its process by this path and writes screenshots here.
# Set both after dot-sourcing: the harness defaults them to the real install.
. (Join-Path $PSScriptRoot 'ui-harness.ps1')
$script:RvUi = $Exe
$script:RvDir = $OutDir
# BUG-229: a private profile, and proof at the end that the user's own folder
# was left alone.
$script:RvProfileDir = Join-Path $OutDir 'profile'
if (Test-Path -LiteralPath $script:RvProfileDir) { Remove-Item -LiteralPath $script:RvProfileDir -Recurse -Force }
function Get-UserProfileState {
    $folder = Join-Path $env:APPDATA 'PDFXI'
    if (-not (Test-Path -LiteralPath $folder)) { return 'none' }
    @(Get-ChildItem -LiteralPath $folder -Recurse -File | Sort-Object FullName | ForEach-Object {
        '{0} {1}' -f $_.FullName, (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
    }) -join "`n"
}
$userProfileBefore = Get-UserProfileState

# pdfium-check.ps1 preserves a caller-supplied path and loads it on first use.
$script:PdfiumDll = $PdfiumPath
. (Join-Path $PSScriptRoot 'pdfium-check.ps1')

# Clipboard access is a function table so the self-test can use a fake and the
# selection group can snapshot every format before writing the sentinel.
$script:ClipboardProvider = New-PdfxiRealClipboardProvider

function Test-UiAlive {
    @(Get-UiProc).Count -gt 0
}

function Get-TreeHits {
    # `Tree` always appends its "TREE nodes=N" summary, even when a -Match
    # filter is set. Counting raw lines therefore made every Wait-TreePattern
    # succeed on the summary alone (T-0453), hiding a missing status line.
    param([string]$Pattern)
    @(Tree -Match $Pattern | Where-Object { $_ -notmatch '^TREE nodes=' })
}

function Wait-TreePattern {
    param([string]$Pattern, [int]$Seconds = 12)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        if (-not (Test-UiAlive)) { return $false }
        try {
            if ((Get-TreeHits -Pattern $Pattern).Count -gt 0) { return $true }
        } catch { }
        Start-Sleep -Milliseconds 250
    }
    return $false
}

function Assert-TreePattern {
    param([string]$Label, [string]$Pattern, [int]$Seconds = 12)
    if (Wait-TreePattern -Pattern $Pattern -Seconds $Seconds) {
        Write-SmokePass $Label
        $hit = @(Get-TreeHits -Pattern $Pattern | Select-Object -First 1)
        Add-Content -LiteralPath $script:Log -Value ("  {0}" -f $hit)
        return $true
    }
    Write-SmokeFail "$Label (missing /$Pattern/)"
    return $false
}

function Assert-Pdfium {
    param([string]$Label, [string]$Path, [string]$Pattern, [string]$Password = '')
    $report = if ($Password) {
        Pdf-Report -Path $Path -Password $Password -TextChars 0
    } else {
        Pdf-Report -Path $Path -TextChars 0
    }
    $text = ($report -join "`n")
    Add-Content -LiteralPath $script:Log -Value $text
    if ($text -match $Pattern) {
        Write-SmokePass $Label
        return $true
    }
    Write-SmokeFail "$Label (PDFium did not report /$Pattern/)"
    return $false
}

function Invoke-CliResult {
    param([string[]]$Arguments)
    $stdout = Join-Path $OutDir 'cli-stdout.txt'
    $stderr = Join-Path $OutDir 'cli-stderr.txt'
    $process = Start-Process -FilePath $Cli -ArgumentList $Arguments -Wait -PassThru `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr -NoNewWindow
    $out = ''
    if (Test-Path -LiteralPath $stdout) { $out += (Get-Content -LiteralPath $stdout -Raw) }
    if (Test-Path -LiteralPath $stderr) { $out += (Get-Content -LiteralPath $stderr -Raw) }
    @{ ExitCode = $process.ExitCode; Text = $out }
}

function Assert-NoUnnamedControls {
    param([string]$Label)
    $root = Get-UiRoot
    $walker = [System.Windows.Automation.TreeWalker]::RawViewWalker
    $main = Get-UiWin
    $mainRect = New-Object RvW+RECT
    [void][RvW]::GetWindowRect($main, [ref]$mainRect)
    $bad = @()
    $elements = $root.FindAll(
        [System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.Condition]::TrueCondition
    )
    foreach ($element in $elements) {
        try {
            $current = $element.Current
            if (-not [string]::IsNullOrWhiteSpace($current.Name)) { continue }
            $type = $current.ControlType.ProgrammaticName -replace '^ControlType\.', ''
            if ($type -notin @('Button', 'CheckBox', 'ComboBox', 'Custom', 'Edit', 'RadioButton')) { continue }
            $patterns = @($element.GetSupportedPatterns() | ForEach-Object {
                $_.ProgrammaticName -replace 'PatternIdentifiers\.Pattern$', '' -replace 'Pattern$', ''
            }) -join ','
            if ($patterns -notmatch 'Invoke|Toggle|Selection|Value|Text') { continue }
            if ($type -eq 'Custom') {
                # egui's built-in scrollbar and panel-resize chrome is a thin
                # bar with no app-authored accessible name. It is framework
                # chrome, not a button or field: the scroll area's content and
                # every app control are still checked below and above.
                $bounds = $current.BoundingRectangle
                if (-not $bounds.IsEmpty -and
                    (Test-PdfxiFrameworkChromeBounds -Width $bounds.Width -Height $bounds.Height)) {
                    continue
                }
                # egui 0.33 gives a floating Window a private drag handle with no
                # separate accessible name; the Window node itself is named.
                # Skip only that chrome, not app-authored controls.
                $parent = $walker.GetParent($element)
                if ($parent) {
                    $parentCurrent = $parent.Current
                    $parentType = $parentCurrent.ControlType.ProgrammaticName -replace '^ControlType\.', ''
                    if ($parentType -eq 'Window') {
                        $parentRect = $parentCurrent.BoundingRectangle
                        if (-not $parentRect.IsEmpty -and
                            ($parentRect.Width -lt $mainRect.R - $mainRect.L -or
                             $parentRect.Height -lt $mainRect.B - $mainRect.T)) {
                            continue
                        }
                    }
                }
            }
            $bad += Format-El $element
        } catch { }
    }
    if ($bad.Count -eq 0) {
        Write-SmokePass "$Label has no unnamed invokable controls"
    } else {
        Write-SmokeFail "$Label has $($bad.Count) unnamed invokable control(s)"
        foreach ($line in $bad) { Add-Content -LiteralPath $script:Log -Value "  $line" }
    }
}

function Start-SmokeUi {
    param([string[]]$Arguments = @(), [string]$Tag)
    Stop-Ui -Force -WaitMs 1500 | Out-Null
    Start-Sleep -Milliseconds 300
    $line = Start-Ui -ArgList $Arguments -WaitMs $WaitMs -Width 1600 -Height 1000
    Add-Content -LiteralPath $script:Log -Value $line
    if (-not (Test-UiAlive)) { throw "viewer did not stay alive for $Tag" }
}

function Close-SmokeUi {
    param([string]$Tag)
    Stop-Ui -WaitMs 5000 | Out-Null
    if (Test-UiAlive) {
        Write-SmokeFail "$Tag did not close on WM_CLOSE"
        @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
    } else {
        Write-SmokePass "$Tag closed on WM_CLOSE"
    }
}

function New-DeepPagesPdf {
    param([Parameter(Mandatory = $true)][string]$Path, [int]$Depth = 20000)
    $objects = New-Object System.Collections.Generic.List[string]
    $objects.Add("<< /Type /Catalog /Pages 2 0 R >>")
    for ($i = 2; $i -le $Depth; $i++) {
        $objects.Add("<< /Type /Pages /Kids [$($i + 1) 0 R] /Count 1 >>")
    }
    $page = $Depth + 1
    $objects.Add("<< /Type /Pages /Kids [$($page + 1) 0 R] /Count 1 >>")
    $objects.Add("<< /Type /Page /Parent $page 0 R /MediaBox [0 0 612 792] >>")

    $body = New-Object System.Text.StringBuilder
    [void]$body.Append("%PDF-1.7`n%PDFXI deep page tree fixture`n")
    $offsets = New-Object System.Collections.Generic.List[long]
    $offsets.Add(0)
    for ($i = 1; $i -le $objects.Count; $i++) {
        $offsets.Add([long]$body.Length)
        [void]$body.Append("$i 0 obj`n$($objects[$i - 1])`nendobj`n")
    }
    $xref = [long]$body.Length
    [void]$body.Append("xref`n0 $($objects.Count + 1)`n")
    [void]$body.Append("0000000000 65535 f `n")
    for ($i = 1; $i -le $objects.Count; $i++) {
        [void]$body.Append(("{0:0000000000} 00000 n `n" -f $offsets[$i]))
    }
    [void]$body.Append("trailer`n<< /Size $($objects.Count + 1) /Root 1 0 R >>`nstartxref`n$xref`n%%EOF`n")
    [System.IO.File]::WriteAllText($Path, $body.ToString(), (New-Object System.Text.ASCIIEncoding))
}

function New-SelectionPdf {
    param([Parameter(Mandatory = $true)][string]$Path)
    # Twelve full-width-ish lines give the drag a known first and last
    # character at any DPI; the marker makes a stale clipboard value fail.
    $lines = @('B1SELECTIONPROBE alpha')
    for ($i = 2; $i -le 12; $i++) { $lines += ("selection line {0:D2}" -f $i) }
    $text = 'BT /F1 18 Tf 60 740 Td 18 TL '
    foreach ($line in $lines) { $text += '(' + $line + ') Tj T* ' }
    $text += 'ET'
    $objects = @(
        '<< /Type /Catalog /Pages 2 0 R >>',
        '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>',
        ("<< /Length $($text.Length) >>`nstream`n$text`nendstream"),
        '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>'
    )
    $body = New-Object System.Text.StringBuilder
    [void]$body.Append("%PDF-1.4`n%PDFXI B1 selection probe`n")
    $offsets = New-Object System.Collections.Generic.List[long]
    $offsets.Add(0)
    for ($i = 1; $i -le $objects.Count; $i++) {
        $offsets.Add([long]$body.Length)
        [void]$body.Append("$i 0 obj`n$($objects[$i - 1])`nendobj`n")
    }
    $xref = [long]$body.Length
    [void]$body.Append("xref`n0 $($objects.Count + 1)`n")
    [void]$body.Append("0000000000 65535 f `n")
    for ($i = 1; $i -le $objects.Count; $i++) {
        [void]$body.Append(("{0:0000000000} 00000 n `n" -f $offsets[$i]))
    }
    [void]$body.Append("trailer`n<< /Size $($objects.Count + 1) /Root 1 0 R >>`nstartxref`n$xref`n%%EOF`n")
    [System.IO.File]::WriteAllText($Path, $body.ToString(), (New-Object System.Text.ASCIIEncoding))
}

function Get-PageWhiteBounds {
    # Find the white page rectangle in a window screenshot so the selection
    # drag stays inside the page at any DPI or window size.
    param([Parameter(Mandatory = $true)][string]$Png)
    Add-Type -AssemblyName System.Drawing
    $bmp = [System.Drawing.Bitmap]::FromFile($Png)
    try {
        $w = $bmp.Width; $h = $bmp.Height
        # Text lines can split one row into short white runs, so try several
        # rows and keep the widest run; a row below the text spans the page.
        $bestStart = -1; $bestLen = 0
        foreach ($fraction in @(0.50, 0.60, 0.70, 0.80)) {
            $row = [int]($h * $fraction)
            $start = -1
            for ($x = [int]($w * 0.25); $x -lt [int]($w * 0.85); $x++) {
                $c = $bmp.GetPixel($x, $row)
                $white = ($c.R -gt 230 -and $c.G -gt 230 -and $c.B -gt 230)
                if ($white -and $start -lt 0) { $start = $x }
                if ((-not $white) -and $start -ge 0) {
                    if (($x - $start) -gt $bestLen) { $bestLen = $x - $start; $bestStart = $start }
                    $start = -1
                }
            }
            if ($start -ge 0 -and (($w - $start) -gt $bestLen)) { $bestLen = $w - $start; $bestStart = $start }
        }
        if ($bestLen -lt 300) { throw "no white page found in $Png (widest run $bestLen px)" }
        $x1 = $bestStart; $x2 = $bestStart + $bestLen - 1
        $col = $x1 + 8
        $bestY1 = -1; $bestY2 = -1; $bestH = 0; $ystart = -1
        for ($y = [int]($h * 0.15); $y -lt [int]($h * 0.95); $y++) {
            $c = $bmp.GetPixel($col, $y)
            $white = ($c.R -gt 230 -and $c.G -gt 230 -and $c.B -gt 230)
            if ($white -and $ystart -lt 0) { $ystart = $y }
            if ((-not $white) -and $ystart -ge 0) {
                if (($y - $ystart) -gt $bestH) { $bestH = $y - $ystart; $bestY1 = $ystart; $bestY2 = $y - 1 }
                $ystart = -1
            }
        }
        if ($ystart -ge 0 -and (($h - $ystart) -gt $bestH)) { $bestH = $h - $ystart; $bestY1 = $ystart; $bestY2 = $h - 1 }
        if ($bestH -lt 300) { throw "no white page column found in $Png (tallest run $bestH px)" }
        @($x1, $bestY1, $x2, $bestY2)
    } finally { $bmp.Dispose() }
}

# --- fixtures --------------------------------------------------------------
$excel = Join-Path $root 'fixtures\realworld\microsoft-excel-2019-sample.pdf'
$slides = Join-Path $root 'fixtures\realworld\powerpoint-slides.pdf'
$forms = Join-Path $FixtureDir 'ff-test-gui.pdf'
foreach ($required in @($excel, $slides, $forms)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        Write-SmokeFail "fixture missing: $required"
        Write-Output "UI SMOKE FAILED (fixtures)"
        exit 1
    }
}

$protected = Join-Path $OutDir 'protected.pdf'
$protectedResult = Invoke-CliResult -Arguments @('protect', '--out', $protected, '--password', 'test-password', '--owner', 'owner-password', $excel)
if ($protectedResult.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $protected)) {
    Write-SmokeFail "could not create protected fixture: $($protectedResult.Text.Trim())"
} else {
    Assert-Pdfium -Label 'protected fixture is encrypted' -Path $protected -Pattern 'securityRevision=[1-9]' -Password 'test-password' | Out-Null
}

$slidesCopy = Join-Path $OutDir 'slides-source.pdf'
$slidesRotated = Join-Path $OutDir 'slides-rotated.pdf'
Copy-Item -LiteralPath $slides -Destination $slidesCopy -Force
$rotateResult = Invoke-CliResult -Arguments @('pages', 'rotate', '--angle', '90', '--out', $slidesRotated, $slidesCopy)
if ($rotateResult.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $slidesRotated)) {
    Write-SmokeFail "could not rotate the slides fixture: $($rotateResult.Text.Trim())"
} else {
    Assert-Pdfium -Label 'rotation kept all three bookmarks' -Path $slidesRotated -Pattern 'bookmarks\(top\)=3' | Out-Null
    Assert-Pdfium -Label 'rotated fixture is at 90 degrees' -Path $slidesRotated -Pattern 'rotate=90' | Out-Null
}

$deep = Join-Path $OutDir 'deep-pages.pdf'
New-DeepPagesPdf -Path $deep -Depth 20000
$deepResult = Invoke-CliResult -Arguments @('info', $deep)
if ($deepResult.ExitCode -eq 0) {
    Write-SmokeFail 'deep page tree was accepted by the CLI'
} elseif ($deepResult.Text -notmatch 'nested deeper than 64') {
    Write-SmokeFail "deep page tree error was not typed: $($deepResult.Text.Trim())"
} else {
    Write-SmokePass 'CLI rejects the 20,000-deep page tree with a typed depth error'
}

# --- 1. shell and accessibility tree ---------------------------------------
try {
    Start-SmokeUi -Tag 'shell'
    Shot -Name '01-shell' | Out-Null
    Assert-NoUnnamedControls -Label 'shell'
    Close-SmokeUi -Tag 'shell'
} catch {
    Write-SmokeFail "shell session: $($_.Exception.Message)"
    @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
}

# --- 2. text search over real page text ------------------------------------
try {
    Start-SmokeUi -Arguments @($excel) -Tag 'find'
    Assert-TreePattern -Label 'document opened for find' -Pattern 'microsoft-excel-2019-sample' | Out-Null
    Assert-NoUnnamedControls -Label 'document shell'
    Real-Chord -Vk 0x11, 0x46 | Out-Null
    # The first chord can be lost while the shell is still settling after the
    # open; retry once before treating the bar as broken (observed flaky in the
    # 0.1.11 installer test and passing on rerun).
    if (-not (Wait-TreePattern -Pattern 'Find:')) {
        Real-Chord -Vk 0x11, 0x46 | Out-Null
    }
    if (Wait-TreePattern -Pattern 'Find:') {
        Real-Type -Text 'orchestra' | Out-Null
        Real-Chord -Vk 0x0D | Out-Null
        Assert-TreePattern -Label 'find reports one match for orchestra' -Pattern '1 of 1' | Out-Null
        Shot -Name '02-find' | Out-Null
    } else {
        Write-SmokeFail 'find bar did not open'
    }
    Close-SmokeUi -Tag 'find'
} catch {
    Write-SmokeFail "find session: $($_.Exception.Message)"
    @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
}

# --- 3. password-protected document ----------------------------------------
try {
    Start-SmokeUi -Arguments @($protected) -Tag 'password'
    if (Assert-TreePattern -Label 'password prompt appeared' -Pattern 'Password required') {
        Real-Type -Text 'test-password' | Out-Null
        Real-Chord -Vk 0x0D | Out-Null
        Assert-TreePattern -Label 'correct password unlocks the document' -Pattern 'Document unlocked' | Out-Null
        Shot -Name '03-password' | Out-Null
    }
    Close-SmokeUi -Tag 'password'
} catch {
    Write-SmokeFail "password session: $($_.Exception.Message)"
    @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
}

# --- 4. bookmarks survive rotation; dirty window close prompts -------------
try {
    Start-SmokeUi -Arguments @($slidesRotated) -Tag 'bookmarks'
    Assert-TreePattern -Label 'rotated document shows three bookmarks' -Pattern '3 bookmarks' | Out-Null
    Invoke-El -Name 'Organize Pages' -Type Button | Out-Null
    if (Wait-TreePattern -Pattern 'Organize Pages') {
        Invoke-El -Name 'Page 1' -Type Button | Out-Null
        Invoke-El -Name 'Rotate left' -Type Button | Out-Null
        Assert-TreePattern -Label 'rotation keeps three bookmarks in the panel' -Pattern '3 bookmarks' | Out-Null
        $handle = Get-UiWin
        [void][RvW]::PostMessage($handle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        if (Assert-TreePattern -Label 'dirty window close shows Unsaved changes' -Pattern 'Unsaved changes') {
            Shot -Name '04-close-prompt' | Out-Null
            Real-Chord -Vk 0x44 | Out-Null
            Start-Sleep -Milliseconds 1500
            if (Test-UiAlive) {
                Write-SmokeFail 'Discard did not close the viewer'
                @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
            } else {
                Write-SmokePass 'Discard closed the dirty viewer'
            }
        }
    } else {
        Write-SmokeFail 'Organize Pages window did not open'
    }
} catch {
    Write-SmokeFail "bookmarks session: $($_.Exception.Message)"
    @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
}

# --- 5. deep page tree does not crash the viewer ---------------------------
try {
    Start-SmokeUi -Arguments @($deep) -Tag 'deep'
    Start-Sleep -Seconds 3
    if (Test-UiAlive) {
        Write-SmokePass 'viewer stays alive on the 20,000-deep page tree'
    } else {
        Write-SmokeFail 'viewer exited on the 20,000-deep page tree'
    }
    Shot -Name '05-deep' | Out-Null
    Close-SmokeUi -Tag 'deep'
} catch {
    Write-SmokeFail "deep session: $($_.Exception.Message)"
    @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
}

# --- 6. form fields load and validate --------------------------------------
try {
    Start-SmokeUi -Arguments @($forms) -Tag 'forms'
    Assert-TreePattern -Label 'form fixture opened' -Pattern 'ff-test-gui' | Out-Null
    Invoke-El -Name 'Fill & Sign' -Type Button | Out-Null
    if (Assert-TreePattern -Label 'Fill & Sign lists readonly_ff1' -Pattern 'readonly_ff1') {
        Assert-TreePattern -Label 'Fill & Sign lists required_ff2' -Pattern 'required_ff2' | Out-Null
        Assert-TreePattern -Label 'Fill & Sign lists plain_ff0' -Pattern 'plain_ff0' | Out-Null
        $setValue = Set-ElValue -Name 'Form field plain_ff0' -Value 'uia-set-value'
        if ($setValue -match "ok now='uia-set-value'") {
            Write-SmokePass 'UI Automation SetValue writes plain_ff0'
        } else {
            Write-SmokeFail "UI Automation SetValue did not write plain_ff0: $setValue"
        }
        Assert-TreePattern -Label 'UIA SetValue reaches the form model' -Pattern 'Filled plain_ff0' | Out-Null
        Assert-NoUnnamedControls -Label 'forms shell'
        Shot -Name '06-forms' | Out-Null
    }
    $validate = Invoke-CliResult -Arguments @('form', 'validate', $forms)
    if ($validate.ExitCode -eq 2 -and $validate.Text -match "required field 'required_ff2' has no value") {
        Write-SmokePass 'form validate reads the Required bit on required_ff2'
    } else {
        Write-SmokeFail "form validate did not report required_ff2: $($validate.Text.Trim())"
    }
    # The SetValue edit above marks the document dirty, so the close must prompt.
    $handle = Get-UiWin
    [void][RvW]::PostMessage($handle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    if (Assert-TreePattern -Label 'dirty form edit prompts on close' -Pattern 'Unsaved changes') {
        Real-Chord -Vk 0x44 | Out-Null
        Start-Sleep -Milliseconds 1500
        if (Test-UiAlive) {
            Write-SmokeFail 'Discard did not close the dirty form viewer'
            @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
        } else {
            Write-SmokePass 'Discard closed the dirty form viewer'
        }
    }
} catch {
    Write-SmokeFail "forms session: $($_.Exception.Message)"
    @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
}

# --- 7. B1: drag-select page text and copy it -----------------------------
try {
    $selection = Join-Path $OutDir 'selection-content.pdf'
    New-SelectionPdf -Path $selection
    # Get-PageWhiteBounds finds the white page against the dark shell theme.
    # Force dark for this fixture so a saved light theme or the host's system
    # theme cannot make the whole window white and break the drag bounds.
    Start-SmokeUi -Arguments @('--dark', $selection) -Tag 'selection'
    Assert-TreePattern -Label 'selection fixture opened' -Pattern 'selection-content' | Out-Null
    Shot -Name '07-selection-before' | Out-Null
    $bounds = Get-PageWhiteBounds -Png (Join-Path $OutDir '07-selection-before.png')
    Add-Type -AssemblyName System.Windows.Forms
    # The drag and the UIA selection-count assertion do not touch the clipboard,
    # so they run before the clipboard pre-flight and are never skipped by it.
    # Only Ctrl+C and the clipboard read need the snapshot/sentinel round trip;
    # a non-text or unreadable clipboard skips just that half.
    #
    # Keep one focus session across the drag and the copy. Real-Drag would call
    # Exit-Real between them, so a second Enter-Real in Real-Chord could not
    # reacquire the viewer on hosts that deny foreground activation.
    # Real-DragSession owns the point-ownership guard and never sends a
    # MouseButton when focus or point ownership is unavailable.
    $win = Get-UiWin
    $fg = Enter-Real $win
    $realSession = $script:RvSaved
    try {
        $x1 = $bounds[0] + 12; $y1 = $bounds[1] + 12
        $x2 = $bounds[2] - 12; $y2 = $bounds[3] - 12
        $drag = Real-DragSession -X1 $x1 -Y1 $y1 -X2 $x2 -Y2 $y2 -Foreground $fg -Hwnd $win
        Write-Output $drag
        Add-Content -LiteralPath $script:Log -Value $drag
        if ($drag -match 'ABORTED') {
            Write-SmokeSkip 'page drag: pointer_focus_unavailable (selection not exercised; clipboard untouched)'
        } elseif (-not (Assert-TreePattern -Label 'page drag selects text without a tool switch' -Pattern 'Selected [1-9][0-9]* characters')) {
            # The assertion already reported the failure; the clipboard half
            # would have nothing to copy, so it is not attempted.
        } else {
            # Read the count from the named status label itself. A raw tree
            # search could also match Tree's own summary line.
            $statusHit = @(Find-El -Name '^Selected [1-9][0-9]* characters$' -Regex | Select-Object -First 1)
            $selectedChars = if ($statusHit.Count -and $statusHit[0].Current.Name -match 'Selected (\d+) characters') { [int]$Matches[1] } else { -1 }
            # The group entry snapshots every format before the sentinel and
            # restores in finally with a bounded retry. The body is the real
            # chord/read path; the self-test calls the same entry with a fake.
            # The body also emits its drag/chord/pass/skip lines on the output
            # stream. Keep the result object and re-emit those lines so a
            # body-level SKIP stays visible instead of being captured here.
            $clipboardResult = $null
            Invoke-PdfxiClipboardSentinelRoundTrip -Provider $script:ClipboardProvider -Body {
                param($Provider)
                # Capture the chord's status: piping it to Out-Null used to hide
                # REALCHORD ABORTED and turn a host focus limit into a false
                # clipboard failure.
                $chord = Real-Chord -Vk 0x11, 0x43
                Write-Output $chord
                Add-Content -LiteralPath $script:Log -Value $chord
                if ($chord -match 'ABORTED') {
                    Write-SmokeSkip 'clipboard assertion: keyboard_focus_unavailable (drag selected text; Ctrl+C could not reach the viewer)'
                    return
                }
                Start-Sleep -Milliseconds 700
                $clip = Get-PdfxiClipboardText -Provider $Provider
                $clipLines = @(($clip -replace "`r`n", "`n") -split "`n")
                Add-Content -LiteralPath $script:Log -Value ("CLIPBOARD len={0} lines={1} first='{2}' last='{3}'" -f $clip.Length, $clipLines.Count, $clipLines[0], $clipLines[$clipLines.Count - 1])
                # Require the whole selection the app reports: the marker line,
                # twelve non-empty lines, the complete final line, and a UIA count
                # equal to the clipboard length. The drag ends past the right edge
                # of the last line so the app's endpoint rounding includes its final
                # glyph.
                $lastLine = $clipLines[$clipLines.Count - 1]
                if ($clipLines.Count -eq 12 -and
                    $clipLines[0] -eq 'B1SELECTIONPROBE alpha' -and
                    $lastLine -eq 'selection line 12' -and
                    $clip.Length -eq $selectedChars) {
                    Write-SmokePass "Ctrl+C copied $($clip.Length) selected characters to the clipboard (UIA Selected $selectedChars; B1SELECTIONPROBE alpha -> selection line 12)"
                } else {
                    Write-SmokeFail "clipboard did not receive the whole selection (length $($clip.Length), UIA selected $selectedChars, lines $($clipLines.Count), first='$($clipLines[0])', last='$lastLine'; expected B1SELECTIONPROBE alpha through selection line 12)"
                }
            } | ForEach-Object {
                if ($_ -is [pscustomobject] -and $_.PSObject.Properties['Status']) { $clipboardResult = $_ }
                else { Write-Output $_ }
            }
            if ($clipboardResult) { Write-PdfxiClipboardResult -Result $clipboardResult }
        }
    } finally {
        # Restore the group's focus snapshot so this single Exit-Real returns the
        # foreground and cursor captured before the drag.
        $script:RvSaved = $realSession
        Exit-Real
    }
    Shot -Name '07-selection-after' | Out-Null
    Close-SmokeUi -Tag 'selection'
} catch {
    Write-SmokeFail "selection session: $($_.Exception.Message)"
    @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
}
# --- the user's own settings ------------------------------------------------
$privateLibrary = Join-Path $script:RvProfileDir 'AppData\PDFXI\library.toml'
if ((Get-UserProfileState) -ceq $userProfileBefore -and (Test-Path -LiteralPath $privateLibrary)) {
    Write-SmokePass 'the viewer used a private profile; the user settings folder is unchanged'
} else {
    Write-SmokeFail 'the user settings folder changed, or the private profile was not used'
}

# --- summary ---------------------------------------------------------------
# Distinct PASS / SKIPPED / FAILED summaries with exit codes 0 / 2 / 1.
Complete-Smoke
