# Pester-free regression test for the viewer test-script PDFium preflight.
#
# Every script that can start pdfxi-ui.exe for tests (ui-smoke, screen-reader
# smoke, e2e, the installed-build check, the capture helper and the installer
# test) must refuse to start any process when pdfium.dll is missing beside the
# chosen exe.
#
# Cleanup is exact-path and non-recursive. The test registers the files and
# directories the cases are expected to create, then deletes only those
# recorded entries: files first, then directories deepest-first with a
# non-recursive Directory.Delete. Anything unexpected is left in place with a
# note. There is no tree walk for deletion and no link traversal. Very deep
# trees or long paths are not supported; they fail safe (left, with a note).
#
# The fake pdfxi-ui.exe is a compiled WindowsApplication marker stub. If any
# script reaches Start-Process/Start-Ui it writes viewer-started.marker beside
# itself; each launcher case polls recursively (read-only) for up to 3 s and
# asserts no marker.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/tests/test-pdfium-preflight.ps1
#
# Test-only switches:
#   -PathProbeOnly          create/print/clean the unique folder, exit 0
#   -CleanupProbeOnly       create a junction to an outside folder plus an unexpected file
#   -ReadOnlyProbeOnly      create a read-only recorded file and clean it
#                           inside the unique folder, run recorded cleanup,
#                           leave the non-empty folder, exit 0
#   -RepoRootOverride <dir> point the repo root at a sandbox (reparse refusal test)

[CmdletBinding()]
param(
    [string]$OutDir = '',
    [switch]$PathProbeOnly,
    [switch]$CleanupProbeOnly,
    [switch]$ReadOnlyProbeOnly,
    [string]$RepoRootOverride = ''
)

$ErrorActionPreference = 'Stop'
$scriptRoot = Split-Path $PSScriptRoot -Parent
$repoRoot = if ($RepoRootOverride) {
    [System.IO.Path]::GetFullPath($RepoRootOverride)
} else {
    Split-Path $scriptRoot -Parent
}
if ($OutDir) {
    # Never use this value for a write or a delete. Kept only for callers that
    # still pass it.
    Write-Output "NOTE: -OutDir '$OutDir' is ignored; the test uses a fresh folder under target\tmp."
}

$targetDir = Join-Path $repoRoot 'target'
$targetTmp = Join-Path $targetDir 'tmp'
foreach ($requiredDir in @($targetDir, $targetTmp)) {
    if (Test-Path -LiteralPath $requiredDir) {
        $requiredItem = Get-Item -LiteralPath $requiredDir -Force
        if (-not $requiredItem.PSIsContainer) {
            Write-Output "REFUSING: $requiredDir is not a directory"
            exit 1
        }
        if ($requiredItem.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
            Write-Output "REFUSING: $requiredDir is a reparse point"
            exit 1
        }
    } else {
        # Clean checkout: create the missing parent, then verify what appeared.
        New-Item -ItemType Directory -Path $requiredDir -ErrorAction Stop | Out-Null
        $requiredItem = Get-Item -LiteralPath $requiredDir -Force
        if (-not $requiredItem.PSIsContainer -or
            ($requiredItem.Attributes -band [System.IO.FileAttributes]::ReparsePoint)) {
            Write-Output "REFUSING: $requiredDir was not created as a real directory"
            exit 1
        }
    }
}

$script:Registered = New-Object System.Collections.Generic.List[object]

function Register-Path {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][ValidateSet('File', 'Directory', 'Junction')][string]$Kind
    )
    $script:Registered.Add([pscustomobject]@{ Path = [System.IO.Path]::GetFullPath($Path); Kind = $Kind })
}

function Clear-ReadOnlyAttribute {
    param([string]$Path)
    $item = Get-Item -LiteralPath $Path -Force
    if (($item.Attributes -band [System.IO.FileAttributes]::ReadOnly) -ne 0) {
        $item.Attributes = $item.Attributes -band (-bnot [System.IO.FileAttributes]::ReadOnly)
    }
}

function Remove-Registered {
    # Files and junctions first, then directories deepest-first. Every delete is
    # exact-path and non-recursive; a non-empty directory is a safe failure.
    foreach ($entry in @($script:Registered | Where-Object { $_.Kind -ne 'Directory' } |
            Sort-Object { $_.Path.Length } -Descending)) {
        if (-not (Test-Path -LiteralPath $entry.Path)) { continue }
        try {
            Clear-ReadOnlyAttribute -Path $entry.Path
            if ($entry.Kind -eq 'File') { [System.IO.File]::Delete($entry.Path) }
            else { [System.IO.Directory]::Delete($entry.Path) }
        } catch {
            Write-Output "NOTE: leaving recorded $($entry.Kind) $($entry.Path): $($_.Exception.Message)"
        }
    }
    foreach ($entry in @($script:Registered | Where-Object { $_.Kind -eq 'Directory' } |
            Sort-Object { $_.Path.Length } -Descending)) {
        if (-not (Test-Path -LiteralPath $entry.Path)) { continue }
        try {
            Clear-ReadOnlyAttribute -Path $entry.Path
            [System.IO.Directory]::Delete($entry.Path)
        } catch [System.IO.IOException] {
            Write-Output "NOTE: leaving non-empty recorded directory $($entry.Path); something unexpected appeared."
        } catch {
            Write-Output "NOTE: leaving recorded directory $($entry.Path): $($_.Exception.Message)"
        }
    }
}

if ($CleanupProbeOnly) {
    $probeRoot = Join-Path $targetTmp ('pdfium-preflight-cleanup-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $probeRoot -ErrorAction Stop | Out-Null
    Register-Path -Path $probeRoot -Kind Directory
    $probeOutside = Join-Path $targetTmp ('pdfium-preflight-cleanup-outside-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $probeOutside -ErrorAction Stop | Out-Null
    $probeSentinel = Join-Path $probeOutside 'sentinel.txt'
    [System.IO.File]::WriteAllText($probeSentinel, "survive`n")
    $probeJunction = Join-Path $probeRoot 'outside-link'
    New-Item -ItemType Junction -Path $probeJunction -Target $probeOutside | Out-Null
    Register-Path -Path $probeJunction -Kind Junction
    $probeExtra = Join-Path $probeRoot 'unexpected.txt'
    [System.IO.File]::WriteAllText($probeExtra, "unexpected`n")
    Remove-Registered
    if (-not (Test-Path -LiteralPath $probeExtra)) {
        Write-Output 'CLEANUP PROBE FAILED: unexpected file was deleted'
        exit 1
    }
    if (-not (Test-Path -LiteralPath $probeSentinel)) {
        Write-Output 'CLEANUP PROBE FAILED: junction target sentinel was deleted'
        exit 1
    }
    if (-not (Test-Path -LiteralPath $probeRoot)) {
        Write-Output 'CLEANUP PROBE FAILED: non-empty folder was deleted'
        exit 1
    }
    Write-Output "CLEANUP PROBE ROOT=$probeRoot"
    Write-Output "CLEANUP PROBE EXTRA=$probeExtra"
    Write-Output "CLEANUP PROBE OUTSIDE=$probeOutside"
    Write-Output "CLEANUP PROBE SENTINEL=$probeSentinel"
    Write-Output 'CLEANUP PROBE NOTE=non-empty folder left with a note'
    Write-Output 'CLEANUP PROBE OK'
    exit 0
}

if ($ReadOnlyProbeOnly) {
    $roRoot = Join-Path $targetTmp ('pdfium-preflight-readonly-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $roRoot -ErrorAction Stop | Out-Null
    Register-Path -Path $roRoot -Kind Directory
    $roFile = Join-Path $roRoot 'readonly.txt'
    [System.IO.File]::WriteAllText($roFile, "readonly`n")
    Register-Path -Path $roFile -Kind File
    (Get-Item -LiteralPath $roFile -Force).Attributes = [System.IO.FileAttributes]::ReadOnly
    Remove-Registered
    if (Test-Path -LiteralPath $roFile) {
        Write-Output 'READONLY PROBE FAILED: read-only file remains'
        exit 1
    }
    if (Test-Path -LiteralPath $roRoot) {
        Write-Output 'READONLY PROBE FAILED: folder remains'
        exit 1
    }
    Write-Output 'READONLY PROBE OK'
    exit 0
}

if ($PathProbeOnly) {
    $probeRoot = Join-Path $targetTmp ('pdfium-preflight-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $probeRoot -ErrorAction Stop | Out-Null
    Register-Path -Path $probeRoot -Kind Directory
    Remove-Registered
    Write-Output "PATH PROBE ROOT=$probeRoot"
    if (Test-Path -LiteralPath $probeRoot) {
        Write-Output 'PATH PROBE FAILED: unique root remains'
        exit 1
    }
    Write-Output 'PATH PROBE OK'
    exit 0
}

$root = Join-Path $targetTmp ('pdfium-preflight-' + [guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $root) {
    Write-Output "REFUSING: unique folder already exists: $root"
    exit 1
}
New-Item -ItemType Directory -Path $root -ErrorAction Stop | Out-Null
Register-Path -Path $root -Kind Directory
Write-Output "PREFLIGHT ROOT $root"

$script:Passes = 0
$script:Failures = 0

function Write-TestPass {
    param([string]$Message)
    $script:Passes++
    Write-Output "PASS $Message"
}

function Write-TestFail {
    param([string]$Message, [string]$Detail = '')
    $script:Failures++
    Write-Output "FAIL $Message"
    if ($Detail) {
        foreach ($line in ($Detail -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -Last 8)) {
            Write-Output "  $line"
        }
    }
}

try {
# A launchable marker stub: WindowsApplication, so a regression that starts it
# cannot open a console window, and it records the launch beside itself.
$markerStub = Join-Path $root 'marker-stub.exe'
$markerSource = @"
using System;
using System.IO;
public static class PdfiumMarkerStub {
    [STAThread]
    public static void Main(string[] args) {
        File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "viewer-started.marker"), "started");
    }
}
"@
Add-Type -TypeDefinition $markerSource -OutputAssembly $markerStub -OutputType WindowsApplication -ErrorAction Stop
Register-Path -Path $markerStub -Kind File
if (-not (Test-Path -LiteralPath $markerStub -PathType Leaf)) { throw "marker stub was not compiled: $markerStub" }

function New-CaseFolder {
    param([string]$Name)
    $dir = Join-Path $root $Name
    New-Item -ItemType Directory -Path $dir -ErrorAction Stop | Out-Null
    Register-Path -Path $dir -Kind Directory
    # The marker stub exists as a valid executable, so the viewer-not-found
    # check is not what stops the script, and a launch would be observable.
    $dummy = Join-Path $dir 'pdfxi-ui.exe'
    Copy-Item -LiteralPath $markerStub -Destination $dummy
    Register-Path -Path $dummy -Kind File
    # The CLI sits beside the viewer in a real install; give the scripts the
    # same shape so a missing CLI cannot mask the missing-DLL check.
    $dummyCli = Join-Path $dir 'pdfxi.exe'
    Copy-Item -LiteralPath $markerStub -Destination $dummyCli
    Register-Path -Path $dummyCli -Kind File
    $outDir = Join-Path $dir 'out'
    New-Item -ItemType Directory -Path $outDir -ErrorAction Stop | Out-Null
    Register-Path -Path $outDir -Kind Directory
    $fixtureDir = Join-Path $dir 'fixtures'
    New-Item -ItemType Directory -Path $fixtureDir -ErrorAction Stop | Out-Null
    Register-Path -Path $fixtureDir -Kind Directory
    return [pscustomobject]@{ Dir = $dir; Dummy = $dummy; Out = $outDir; Fixtures = $fixtureDir }
}

function Invoke-ChildPowerShell {
    param([string]$ScriptPath, [string[]]$Arguments, [string]$CaseDir, [string]$Tag)
    $stdout = Join-Path $CaseDir "$Tag.out.txt"
    $stderr = Join-Path $CaseDir "$Tag.err.txt"
    Register-Path -Path $stdout -Kind File
    Register-Path -Path $stderr -Kind File
    $quoted = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $ScriptPath)
    foreach ($argument in $Arguments) {
        # A trailing backslash before a closing quote would escape it; double it
        # so a path such as target\tmp\ reaches the child unchanged.
        $quotedArgument = $argument
        if ($quotedArgument -match '(\\+)$') { $quotedArgument += $Matches[1] }
        $quoted += ('"{0}"' -f $quotedArgument)
    }
    $process = Start-Process -FilePath 'powershell' -ArgumentList $quoted -Wait -PassThru `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr -NoNewWindow
    $output = ''
    if (Test-Path -LiteralPath $stdout) { $output += (Get-Content -LiteralPath $stdout -Raw) }
    if (Test-Path -LiteralPath $stderr) { $output += (Get-Content -LiteralPath $stderr -Raw) }
    return [pscustomobject]@{ ExitCode = $process.ExitCode; Output = $output }
}

function Wait-ViewerMarker {
    # Read-only poll: a stub that starts late must not slip past one check.
    param([string]$Root, [int]$Seconds = 3)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ($true) {
        $hits = @(Get-ChildItem -LiteralPath $Root -Recurse -Filter 'viewer-started.marker' `
            -File -ErrorAction SilentlyContinue)
        if ($hits.Count) { return $hits }
        if ((Get-Date) -ge $deadline) { return @() }
        Start-Sleep -Milliseconds 100
    }
}

function Invoke-ScriptCase {
    param(
        [string]$Label,
        [string]$Script,
        [string[]]$Arguments,
        [string]$CaseDir
    )
    $name = [System.IO.Path]::GetFileNameWithoutExtension($Script)
    $result = Invoke-ChildPowerShell -ScriptPath (Join-Path $scriptRoot $Script) `
        -Arguments $Arguments -CaseDir $CaseDir -Tag $name
    $missingPattern = 'pdfium\.dll is missing beside pdfxi-ui\.exe'
    $hintPattern = 'Copy the pinned DLL from .*pdfium\.dll to .*pdfium\.dll'

    $problems = @()
    if ($result.ExitCode -ne 1) { $problems += "exit code $($result.ExitCode), expected 1" }
    if ($result.Output -notmatch $missingPattern) { $problems += 'missing the clear pdfium.dll message' }
    if ($result.Output -notmatch $hintPattern) { $problems += 'missing the copy-to-exe-folder hint' }
    $markers = @(Wait-ViewerMarker -Root $CaseDir)
    if ($markers.Count) {
        $paths = ($markers | ForEach-Object { $_.FullName }) -join ', '
        $problems += "the marker stub was launched: $paths"
    }
    if ($problems.Count) {
        Write-TestFail "$Label $($problems -join '; ')" $result.Output
    } else {
        Write-TestPass $Label
    }
}

# --- missing pdfium.dll: every launcher must stop before starting anything ---
foreach ($case in @(
    @{ Label = 'ui-smoke.ps1'; Script = 'ui-smoke.ps1' },
    @{ Label = 'screen-reader-smoke.ps1'; Script = 'screen-reader-smoke.ps1' },
    @{ Label = 'e2e.ps1'; Script = 'e2e.ps1' },
    @{ Label = 'installed-0.1.11-check.ps1'; Script = 'installed-0.1.11-check.ps1' },
    @{ Label = 'capture-ui.ps1'; Script = 'capture-ui.ps1' },
    @{ Label = 'test-installer.ps1'; Script = 'test-installer.ps1' }
)) {
    $folder = New-CaseFolder ($case.Script -replace '\.ps1$', '')
    $arguments = switch ($case.Script) {
        'ui-smoke.ps1' {
            @('-Exe', $folder.Dummy, '-OutDir', $folder.Out)
        }
        'screen-reader-smoke.ps1' {
            @('-Exe', $folder.Dummy, '-FixtureDir', $folder.Fixtures, '-OutDir', $folder.Out)
        }
        'e2e.ps1' {
            @('-Suite', 'selftest', '-Journey', 'selftest-pass', '-Exe', $folder.Dummy, '-OutDir', $folder.Out)
        }
        'installed-0.1.11-check.ps1' {
            @('-Exe', $folder.Dummy, '-FixtureDir', $folder.Fixtures, '-OutDir', $folder.Out)
        }
        'capture-ui.ps1' {
            @('-Out', (Join-Path $folder.Dir 'capture.png'), '-Exe', $folder.Dummy)
        }
        'test-installer.ps1' {
            $installDir = Join-Path $folder.Dir 'install'
            New-Item -ItemType Directory -Path $installDir -ErrorAction Stop | Out-Null
            Register-Path -Path $installDir -Kind Directory
            $installedViewer = Join-Path $installDir 'pdfxi-ui.exe'
            Copy-Item -LiteralPath $folder.Dummy -Destination $installedViewer
            Register-Path -Path $installedViewer -Kind File
            @('-WorkDir', $folder.Dir, '-PreflightOnly')
        }
    }
    # Preflight failures still let some launchers write a log first. Record the
    # known log filenames so cleanup deletes them as exact paths.
    foreach ($knownLog in @(
        (Join-Path $folder.Out 'ui-smoke.log'),
        (Join-Path $folder.Out 'screen-reader.log'),
        (Join-Path $folder.Out 'installed-0.1.11-check.log')
    )) {
        Register-Path -Path $knownLog -Kind File
    }
    Invoke-ScriptCase -Label "$($case.Script) stops before launch (no marker) with exit 1" `
        -Script $case.Script -Arguments $arguments -CaseDir $folder.Dir
}

# --- explicit -PdfiumPath: accepted beside the exe, rejected elsewhere -------
function Invoke-HelperWrapper {
    param([string]$Label, [string]$CaseDir, [string]$Exe, [string]$PdfiumPath, [string]$Expected)
    $wrapper = Join-Path $CaseDir 'run-helper.ps1'
    $helper = Join-Path $scriptRoot 'pdfium-preflight.ps1'
    $wrapperText = @"
. '$helper'
`$resolved = Assert-ViewerPdfium -Exe '$Exe' -PdfiumPath '$PdfiumPath'
Write-Output "HELPER OK: `$resolved"
"@
    [System.IO.File]::WriteAllText($wrapper, $wrapperText, (New-Object System.Text.UTF8Encoding($false)))
    Register-Path -Path $wrapper -Kind File
    $result = Invoke-ChildPowerShell -ScriptPath $wrapper -Arguments @() -CaseDir $CaseDir -Tag 'helper'
    if ($Expected -eq 'ok') {
        $problems = @()
        if ($result.ExitCode -ne 0) { $problems += "exit code $($result.ExitCode), expected 0" }
        if ($result.Output -notmatch 'HELPER OK') { $problems += 'helper did not return a path' }
        if ($problems.Count) { Write-TestFail $Label $result.Output } else { Write-TestPass $Label }
        return
    }
    $problems = @()
    if ($result.ExitCode -ne 1) { $problems += "exit code $($result.ExitCode), expected 1" }
    if ($result.Output -notmatch 'viewer loads only .*pdfium\.dll') {
        $problems += 'missing the "viewer loads only the DLL beside the exe" message'
    }
    if ($problems.Count) { Write-TestFail $Label $result.Output } else { Write-TestPass $Label }
}

$positive = New-CaseFolder 'explicit-pdfium-path-beside'
$besideDll = Join-Path $positive.Dir 'pdfium.dll'
Copy-Item -LiteralPath $markerStub -Destination $besideDll
Register-Path -Path $besideDll -Kind File
Invoke-HelperWrapper -Label 'helper accepts -PdfiumPath that is beside the exe' `
    -CaseDir $positive.Dir -Exe $positive.Dummy -PdfiumPath $besideDll -Expected 'ok'

$elsewhere = New-CaseFolder 'explicit-pdfium-path-elsewhere'
$cacheDir = Join-Path $elsewhere.Dir 'pdfium-cache'
New-Item -ItemType Directory -Path $cacheDir -ErrorAction Stop | Out-Null
Register-Path -Path $cacheDir -Kind Directory
$elsewhereDll = Join-Path $cacheDir 'pdfium.dll'
Copy-Item -LiteralPath $markerStub -Destination $elsewhereDll
Register-Path -Path $elsewhereDll -Kind File
Invoke-HelperWrapper -Label 'helper rejects -PdfiumPath that is not beside the exe' `
    -CaseDir $elsewhere.Dir -Exe $elsewhere.Dummy -PdfiumPath $elsewhereDll -Expected 'reject'

# --- injected -OutDir values cannot write or delete outside the unique root --
$outside = Join-Path $root 'injected-outside'
New-Item -ItemType Directory -Path $outside -ErrorAction Stop | Out-Null
Register-Path -Path $outside -Kind Directory
$outsideSentinel = Join-Path $outside 'sentinel.txt'
[System.IO.File]::WriteAllText($outsideSentinel, "survive`n")
Register-Path -Path $outsideSentinel -Kind File
$sentinelCount = 1

$junction = Join-Path $root 'injected-junction'
New-Item -ItemType Junction -Path $junction -Target $outside | Out-Null
Register-Path -Path $junction -Kind Junction

function Invoke-PathInjectionCase {
    param([string]$Label, [string]$InjectedOutDir)
    $result = Invoke-ChildPowerShell -ScriptPath $PSCommandPath `
        -Arguments @('-PathProbeOnly', '-OutDir', $InjectedOutDir) `
        -CaseDir $root -Tag ('path-probe-' + [guid]::NewGuid().ToString('N'))
    $problems = @()
    if ($result.ExitCode -ne 0) { $problems += "exit code $($result.ExitCode), expected 0" }
    if ($result.Output -notmatch 'PATH PROBE OK') { $problems += 'missing PATH PROBE OK' }
    $rootMatch = [regex]::Match($result.Output, 'PATH PROBE ROOT=(.+)')
    if (-not $rootMatch.Success) {
        $problems += 'missing the unique-root path'
    } elseif (Test-Path -LiteralPath $rootMatch.Groups[1].Value.Trim()) {
        $problems += 'the child unique root remains'
    }
    if (-not (Test-Path -LiteralPath $outsideSentinel)) { $problems += 'the outside sentinel was removed' }
    if ($problems.Count) { Write-TestFail $Label ($problems -join '; ') $result.Output }
    else { Write-TestPass $Label }
}

foreach ($injected in @(
    @{ Label = 'ignores -OutDir pointing through a junction'; Value = $junction },
    @{ Label = 'ignores -OutDir equal to target\tmp'; Value = $targetTmp },
    @{ Label = 'ignores -OutDir with a trailing backslash'; Value = $targetTmp + '\' },
    @{ Label = 'ignores -OutDir with forward slashes'; Value = ($targetTmp -replace '\\', '/') + '/' },
    @{ Label = 'ignores -OutDir with a parent segment'; Value = $targetTmp + '\..' },
    @{ Label = 'ignores -OutDir with an all-dot segment'; Value = $targetTmp + '\...' },
    @{ Label = 'ignores -OutDir with a trailing dot-space segment'; Value = $targetTmp + '\name. ' },
    @{ Label = 'ignores -OutDir outside target\tmp'; Value = $outside }
)) {
    Invoke-PathInjectionCase -Label $injected.Label -InjectedOutDir $injected.Value
}

if (Test-Path -LiteralPath $outsideSentinel) {
    Write-TestPass 'all injected -OutDir values left the outside sentinel intact'
} else {
    Write-TestFail 'all injected -OutDir values left the outside sentinel intact'
}

# --- clean checkout: missing target\tmp is created, used and left empty -----
$cleanRepo = Join-Path $root 'clean-sandbox'
New-Item -ItemType Directory -Path $cleanRepo -ErrorAction Stop | Out-Null
Register-Path -Path $cleanRepo -Kind Directory
$cleanTarget = Join-Path $cleanRepo 'target'
$cleanTmp = Join-Path $cleanTarget 'tmp'
$cleanResult = Invoke-ChildPowerShell -ScriptPath $PSCommandPath `
    -Arguments @('-RepoRootOverride', $cleanRepo, '-PathProbeOnly') `
    -CaseDir $root -Tag 'clean-checkout'
$cleanProblems = @()
if ($cleanResult.ExitCode -ne 0) { $cleanProblems += "exit code $($cleanResult.ExitCode), expected 0" }
if ($cleanResult.Output -notmatch 'PATH PROBE OK') { $cleanProblems += 'missing PATH PROBE OK' }
if (-not (Test-Path -LiteralPath $cleanTarget -PathType Container)) { $cleanProblems += 'target was not created' }
if (-not (Test-Path -LiteralPath $cleanTmp -PathType Container)) { $cleanProblems += 'target\tmp was not created' }
if ((Test-Path -LiteralPath $cleanTmp) -and @(Get-ChildItem -LiteralPath $cleanTmp -Force).Count -ne 0) {
    $cleanProblems += 'target\tmp is not empty after the probe'
}
$cleanRootMatch = [regex]::Match($cleanResult.Output, 'PATH PROBE ROOT=(.+)')
if ($cleanRootMatch.Success -and (Test-Path -LiteralPath $cleanRootMatch.Groups[1].Value.Trim())) {
    $cleanProblems += 'the unique folder remains'
}
if ($cleanProblems.Count) {
    Write-TestFail 'clean checkout creates target\tmp and leaves it empty' ($cleanProblems -join '; ')
} else {
    Write-TestPass 'clean checkout creates target\tmp and leaves it empty'
}
# Record the child-created directories so the parent cleanup removes them.
Register-Path -Path $cleanTarget -Kind Directory
Register-Path -Path $cleanTmp -Kind Directory

# --- target\tmp being a reparse point is refused before any write -----------
$sandboxRepo = Join-Path $root 'reparse-sandbox'
New-Item -ItemType Directory -Path $sandboxRepo -ErrorAction Stop | Out-Null
Register-Path -Path $sandboxRepo -Kind Directory
$sandboxTarget = Join-Path $sandboxRepo 'target'
New-Item -ItemType Directory -Path $sandboxTarget -ErrorAction Stop | Out-Null
Register-Path -Path $sandboxTarget -Kind Directory
$sandboxOutside = Join-Path $root 'reparse-outside'
New-Item -ItemType Directory -Path $sandboxOutside -ErrorAction Stop | Out-Null
Register-Path -Path $sandboxOutside -Kind Directory
$sandboxTmp = Join-Path $sandboxTarget 'tmp'
New-Item -ItemType Junction -Path $sandboxTmp -Target $sandboxOutside | Out-Null
Register-Path -Path $sandboxTmp -Kind Junction
$reparseResult = Invoke-ChildPowerShell -ScriptPath $PSCommandPath `
    -Arguments @('-RepoRootOverride', $sandboxRepo, '-PathProbeOnly') `
    -CaseDir $root -Tag 'reparse-refusal'
if ($reparseResult.ExitCode -eq 1 -and $reparseResult.Output -match 'is a reparse point') {
    Write-TestPass 'refuses target\tmp when it is a reparse point'
} else {
    Write-TestFail 'refuses target\tmp when it is a reparse point' `
        ("exit=$($reparseResult.ExitCode) " + $reparseResult.Output)
}

# --- recorded cleanup leaves an unexpected file and a junction target -------
function Resolve-ReportedCleanupPath {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not $Path) { throw 'empty reported path' }
    $rawSegments = $Path -split '[\\/]'
    if ($rawSegments -contains '..') { throw "reported path contains '..': $Path" }
    $full = [System.IO.Path]::GetFullPath($Path)
    $prefix = $targetTmp.TrimEnd('\', '/') + [System.IO.Path]::DirectorySeparatorChar
    if (-not $full.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "reported path is outside target\tmp: $full"
    }
    $relative = $full.Substring($prefix.Length)
    if ($relative -notmatch '^pdfium-preflight-cleanup-[A-Za-z0-9-]+(\\|$)') {
        throw "reported path is not under the cleanup probe prefix: $full"
    }
    if (Test-Path -LiteralPath $full) {
        $item = Get-Item -LiteralPath $full -Force
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
            throw "reported path is a reparse point: $full"
        }
    }
    return $full
}

function Remove-ReportedProbePath {
    param([Parameter(Mandatory = $true)][string]$Path)
    $full = Resolve-ReportedCleanupPath -Path $Path
    $item = Get-Item -LiteralPath $full -Force
    $kind = if ($item.PSIsContainer) { 'Directory' } else { 'File' }
    Register-Path -Path $full -Kind $kind
    Clear-ReadOnlyAttribute -Path $full
    if ($kind -eq 'Directory') { [System.IO.Directory]::Delete($full) }
    else { [System.IO.File]::Delete($full) }
}

$cleanupProbe = Invoke-ChildPowerShell -ScriptPath $PSCommandPath `
    -Arguments @('-CleanupProbeOnly') -CaseDir $root -Tag 'cleanup-probe'
$probeProblems = @()
if ($cleanupProbe.ExitCode -ne 0) { $probeProblems += "exit code $($cleanupProbe.ExitCode), expected 0" }
if ($cleanupProbe.Output -notmatch 'CLEANUP PROBE OK') { $probeProblems += 'missing CLEANUP PROBE OK' }
if ($cleanupProbe.Output -notmatch 'NOTE=non-empty folder left with a note') {
    $probeProblems += 'missing the non-empty note'
}
$rootMatch = [regex]::Match($cleanupProbe.Output, 'CLEANUP PROBE ROOT=(.+)')
$extraMatch = [regex]::Match($cleanupProbe.Output, 'CLEANUP PROBE EXTRA=(.+)')
$outsideMatch = [regex]::Match($cleanupProbe.Output, 'CLEANUP PROBE OUTSIDE=(.+)')
$sentinelMatch = [regex]::Match($cleanupProbe.Output, 'CLEANUP PROBE SENTINEL=(.+)')
if (-not $rootMatch.Success -or -not $extraMatch.Success -or -not $outsideMatch.Success -or -not $sentinelMatch.Success) {
    $probeProblems += 'missing probe paths'
} else {
    $probeRoot = $rootMatch.Groups[1].Value.Trim()
    $probeExtra = $extraMatch.Groups[1].Value.Trim()
    $probeOutside = $outsideMatch.Groups[1].Value.Trim()
    $probeSentinel = $sentinelMatch.Groups[1].Value.Trim()
    if (-not (Test-Path -LiteralPath $probeExtra)) { $probeProblems += 'unexpected file was deleted' }
    if (-not (Test-Path -LiteralPath $probeSentinel)) { $probeProblems += 'junction target sentinel was deleted' }
    if (-not (Test-Path -LiteralPath $probeRoot)) { $probeProblems += 'non-empty folder was deleted' }
    # Parent deletes only validated and registered reported paths, files first.
    foreach ($reported in @($probeExtra, $probeSentinel, $probeRoot, $probeOutside)) {
        try { Remove-ReportedProbePath -Path $reported }
        catch { $probeProblems += "reported path rejected without delete: $($_.Exception.Message)" }
    }
}
if ($probeProblems.Count) {
    Write-TestFail 'recorded cleanup keeps an unexpected file and junction target' `
        (($probeProblems -join '; ') + [Environment]::NewLine + $cleanupProbe.Output)
} else {
    Write-TestPass 'recorded cleanup keeps an unexpected file and junction target'
}

# Negative self-test: a malformed/outside reported path is rejected before delete.
$outsideBefore = Test-Path -LiteralPath $outsideSentinel
$rejectedReports = 0
foreach ($badReport in @(
    $outsideSentinel,
    (Join-Path $targetTmp '..\outside-malformed'),
    '..\relative-malformed'
)) {
    try { Remove-ReportedProbePath -Path $badReport }
    catch { $rejectedReports++ }
}
if ($rejectedReports -eq 3 -and $outsideBefore -and (Test-Path -LiteralPath $outsideSentinel)) {
    Write-TestPass 'rejects malformed or outside reported paths without deleting'
} else {
    Write-TestFail 'rejects malformed or outside reported paths without deleting' `
        "rejected=$rejectedReports sentinel=$([bool](Test-Path -LiteralPath $outsideSentinel))"
}

# --- read-only recorded file is cleared and removed -------------------------
$readOnlyProbe = Invoke-ChildPowerShell -ScriptPath $PSCommandPath `
    -Arguments @('-ReadOnlyProbeOnly') -CaseDir $root -Tag 'readonly-probe'
if ($readOnlyProbe.ExitCode -eq 0 -and $readOnlyProbe.Output -match 'READONLY PROBE OK') {
    Write-TestPass 'removes a read-only recorded file'
} else {
    Write-TestFail 'removes a read-only recorded file' `
        ("exit=$($readOnlyProbe.ExitCode) " + $readOnlyProbe.Output)
}

# --- source assertion: no recursive deletion in this test ------------------
function Get-ForbiddenCleanupPatterns {
    param([string]$Source)
    # Join lines first so a recursive switch split across lines is still seen.
    $joined = ($Source -replace '\r?\n', ' ')
    $checks = @(
        @{ Name = 'Remove-Item with a recursive switch'
           Pattern = ('Remove' + '-Item\b[^;{}]*?-Rec' + 'urse') },
        @{ Name = 'Get-ChildItem recursive pipe to Remove-Item'
           Pattern = ('Get' + '-ChildItem\b[^;{}]*?-Rec' + 'urse[^;{}]*?\|[^;{}]*?Remove' + '-Item') },
        @{ Name = 'two-argument Directory.Delete'
           Pattern = ('Directory\]::Delete\(' + '[^)]*,[^)]*\)') }
    )
    $bad = @()
    foreach ($check in $checks) {
        if ($joined -match $check.Pattern) { $bad += $check.Name }
    }
    return $bad
}

$testSource = Get-Content -LiteralPath $PSCommandPath -Raw
$sourceProblems = @(Get-ForbiddenCleanupPatterns -Source $testSource)
if ($sourceProblems.Count) {
    Write-TestFail 'the test never uses a recursive delete' ($sourceProblems -join '; ')
} else {
    Write-TestPass 'the test never uses a recursive delete'
}

# Mutation self-test for the strengthened forms: each must be detected.
$mutations = @(
    ('Remove' + '-Item -Path x ' + "`n" + '-Rec' + 'urse'),
    ('Get' + '-ChildItem -Path x -Rec' + 'urse | Remove' + '-Item'),
    ('[IO.Directory]' + '::Delete(' + '$p, $' + 'true)')
)
$detectedMutations = 0
foreach ($mutation in $mutations) {
    $mutatedSource = $testSource + "`n" + $mutation
    if (@(Get-ForbiddenCleanupPatterns -Source $mutatedSource).Count -ge 1) { $detectedMutations++ }
}
if ($detectedMutations -eq $mutations.Count) {
    Write-TestPass "the source check detects $($mutations.Count) recursive-delete mutation forms"
} else {
    Write-TestFail "the source check detects $($mutations.Count) recursive-delete mutation forms" `
        "detected=$detectedMutations"
}

# --- test-installer: every installed-viewer launch is preceded by the guard -
function Get-UnguardedInstalledViewerLaunch {
    param([string]$Source)
    $pattern = '(?m)^[^\r\n]*(?:Start-Process|Start-Ui)[^\r\n]*\$installedViewer'
    $bad = @()
    foreach ($match in [regex]::Matches($Source, $pattern)) {
        $prefix = $Source.Substring(0, $match.Index)
        $lines = $prefix -split "\r?\n"
        $previous = $lines | Where-Object { $_.Trim() -and -not $_.Trim().StartsWith('#') } |
            Select-Object -Last 1
        if ($previous -notmatch 'Assert-InstalledViewerPdfium') {
            $bad += $match.Value.Trim()
        }
    }
    return $bad
}

$installerSource = Get-Content -LiteralPath (Join-Path $scriptRoot 'test-installer.ps1') -Raw
$launchPattern = '(?m)^[^\r\n]*(?:Start-Process|Start-Ui)[^\r\n]*\$installedViewer'
$launchCount = [regex]::Matches($installerSource, $launchPattern).Count
$unguarded = @(Get-UnguardedInstalledViewerLaunch -Source $installerSource)
$installerProblems = @()
if ($installerSource -notmatch 'function Assert-InstalledViewerPdfium') {
    $installerProblems += 'missing the shared Assert-InstalledViewerPdfium function'
}
if ($launchCount -lt 1) { $installerProblems += 'found no installed-viewer launch to check' }
if ($unguarded.Count) {
    $installerProblems += "unguarded launch(es): $($unguarded -join ' | ')"
}
if ($installerProblems.Count) {
    Write-TestFail 'every test-installer installed-viewer launch is guarded' ($installerProblems -join '; ')
} else {
    Write-TestPass "every test-installer installed-viewer launch is guarded ($launchCount launch(es))"
}

# Negative self-test: an appended unguarded launch must be detected.
$negativeSource = $installerSource + "`nStart-Process -FilePath `$installedViewer -PassThru`n"
if (@(Get-UnguardedInstalledViewerLaunch -Source $negativeSource).Count -ge 1) {
    Write-TestPass 'the guard check detects an appended unguarded launch'
} else {
    Write-TestFail 'the guard check missed an appended unguarded launch'
}

} finally {
    Remove-Registered
}

if (Test-Path -LiteralPath $root) {
    Write-TestFail 'the unique preflight folder was removed'
} else {
    Write-TestPass 'the unique preflight folder was removed'
}

if ($script:Failures -gt 0) {
    Write-Output "PDFIUM PREFLIGHT TEST FAILED: passes=$($script:Passes) failures=$($script:Failures)"
    exit 1
}
Write-Output "PDFIUM PREFLIGHT TEST OK: $($script:Passes) checks"
exit 0
