# Selftest for the PDFXI e2e runner.
#
# Drives no OS input itself. It launches e2e.ps1 as a child process six times:
#  1. static check only (no viewer needed) -> exit 0
#  2. a deliberately passing journey      -> exit 0, report + screenshot exist
#  3. a deliberately failing journey      -> exit 1, triage + failure screenshot exist
#  4. a pointer_input journey             -> exit 0, SKIP with a skip reason
#  5. coverage with an injected extra     -> exit 1, "unmapped capabilities"
#  6. coverage with the real enum         -> exit 0, "E2E COVERAGE OK"
#
# Usage:
#   powershell -NoProfile -File scripts/e2e-selftest.ps1
#   powershell -NoProfile -File scripts/e2e-selftest.ps1 -Exe <viewer.exe> -Cli <cli.exe>

[CmdletBinding()]
param(
    [string]$Exe = '',
    [string]$Cli = '',
    [string]$OutDir = ''
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$script:E2e = Join-Path $PSScriptRoot 'e2e.ps1'
if (-not $OutDir) { $OutDir = Join-Path $root 'target\e2e\selftest' }
if (-not [System.IO.Path]::IsPathRooted($OutDir)) { $OutDir = Join-Path $root $OutDir }
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if (-not $Exe) { $Exe = Join-Path $env:LOCALAPPDATA 'Programs\PDFXI\pdfxi-ui.exe' }

$script:Passes = 0
$script:Failures = 0

function Write-SelftestPass { param([string]$Message)
    $script:Passes++
    Write-Output "PASS $Message"
}
function Write-SelftestFail { param([string]$Message)
    $script:Failures++
    Write-Output "FAIL $Message"
}

function Invoke-E2eChild {
    param([string[]]$Arguments)
    $tag = 'child-{0}' -f (Get-Date -Format 'HHmmss-fff')
    $stdout = Join-Path $OutDir "$tag.out.txt"
    $stderr = Join-Path $OutDir "$tag.err.txt"
    $quoted = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $script:E2e)
    foreach ($argument in $Arguments) { $quoted += ('"{0}"' -f $argument) }
    $process = Start-Process -FilePath 'powershell' -ArgumentList $quoted -Wait -PassThru `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr -NoNewWindow
    $text = ''
    if (Test-Path -LiteralPath $stdout) { $text += (Get-Content -LiteralPath $stdout -Raw) }
    if (Test-Path -LiteralPath $stderr) { $text += (Get-Content -LiteralPath $stderr -Raw) }
    return [pscustomobject]@{ ExitCode = $process.ExitCode; Output = $text }
}

# 1. Static check.
$static = Invoke-E2eChild -Arguments @('-SelfCheckOnly')
if ($static.ExitCode -eq 0 -and $static.Output -match 'STATIC CHECK OK') {
    Write-SelftestPass 'static check rejects OS-level input injection call sites'
} else {
    Write-SelftestFail "static check exit=$($static.ExitCode): $($static.Output.Trim())"
}

# 2. Passing journey.
$passOut = Join-Path $OutDir 'pass'
$pass = Invoke-E2eChild -Arguments @('-Suite', 'selftest', '-Journey', 'selftest-pass', '-Exe', $Exe, '-Cli', $Cli, '-OutDir', $passOut)
if ($pass.ExitCode -eq 0) {
    Write-SelftestPass 'passing journey exits 0'
} else {
    Write-SelftestFail "passing journey exit=$($pass.ExitCode): $($pass.Output.Trim())"
}
$passRuns = @(Get-ChildItem -LiteralPath $passOut -Directory -ErrorAction SilentlyContinue)
foreach ($file in @('report.json', 'report.md', 'triage.md')) {
    if ($passRuns.Count -and (Test-Path -LiteralPath (Join-Path $passRuns[0].FullName $file))) {
        Write-SelftestPass "passing journey wrote $file"
    } else {
        Write-SelftestFail "passing journey did not write $file"
    }
}
$passShots = @()
if ($passRuns.Count) { $passShots = @(Get-ChildItem -LiteralPath $passRuns[0].FullName -Filter *.png -Recurse -ErrorAction SilentlyContinue) }
if ($passShots.Count -gt 0) {
    Write-SelftestPass "passing journey wrote $($passShots.Count) screenshot(s)"
} else {
    Write-SelftestFail 'passing journey wrote no screenshots'
}

# 3. Failing journey.
$failOut = Join-Path $OutDir 'fail'
$fail = Invoke-E2eChild -Arguments @('-Suite', 'selftest', '-Journey', 'selftest-fail', '-Exe', $Exe, '-Cli', $Cli, '-OutDir', $failOut)
if ($fail.ExitCode -eq 1) {
    Write-SelftestPass 'deliberately failing journey exits 1'
} else {
    Write-SelftestFail "failing journey exit=$($fail.ExitCode): $($fail.Output.Trim())"
}
$failRuns = @(Get-ChildItem -LiteralPath $failOut -Directory -ErrorAction SilentlyContinue)
foreach ($file in @('report.json', 'report.md', 'triage.md')) {
    if ($failRuns.Count -and (Test-Path -LiteralPath (Join-Path $failRuns[0].FullName $file))) {
        Write-SelftestPass "failing journey wrote $file"
    } else {
        Write-SelftestFail "failing journey did not write $file"
    }
}
$failShots = @()
if ($failRuns.Count) { $failShots = @(Get-ChildItem -LiteralPath $failRuns[0].FullName -Filter *.png -Recurse -ErrorAction SilentlyContinue) }
if ($failShots.Count -gt 0) {
    Write-SelftestPass "failing journey wrote $($failShots.Count) screenshot(s)"
} else {
    Write-SelftestFail 'failing journey wrote no screenshots'
}
if ($failRuns.Count) {
    $triagePath = Join-Path $failRuns[0].FullName 'triage.md'
    if ((Test-Path -LiteralPath $triagePath) -and ((Get-Content -LiteralPath $triagePath -Raw) -match 'PDFXI E2E SELFTEST SENTINEL')) {
        Write-SelftestPass 'triage names the exact failing assertion'
    } else {
        Write-SelftestFail 'triage did not name the exact failing assertion'
    }
}

# 4. Pointer-input capability skip: default off must skip, not fail.
$pointerOut = Join-Path $OutDir 'pointer-skip'
$pointer = Invoke-E2eChild -Arguments @('-Suite', 'selftest', '-Journey', 'selftest-pointer-skip', '-Exe', $Exe, '-Cli', $Cli, '-OutDir', $pointerOut)
if ($pointer.ExitCode -eq 0 -and $pointer.Output -match 'SKIP \(pointer_input_unavailable\)') {
    Write-SelftestPass 'pointer_input journey skips without -PointerInput and exits 0'
} else {
    Write-SelftestFail "pointer_input skip exit=$($pointer.ExitCode): $($pointer.Output.Trim())"
}
$pointerRuns = @(Get-ChildItem -LiteralPath $pointerOut -Directory -ErrorAction SilentlyContinue)
if ($pointerRuns.Count) {
    $pointerReport = Join-Path $pointerRuns[0].FullName 'report.json'
    if (Test-Path -LiteralPath $pointerReport) {
        try {
            $parsed = Get-Content -LiteralPath $pointerReport -Raw | ConvertFrom-Json
            $items = @($parsed.journeys)
            if ($items.Count -eq 1 -and $items[0].status -eq 'SKIP' -and
                $items[0].reason -eq 'pointer_input_unavailable' -and
                $parsed.summary.skipped -eq 1 -and $parsed.summary.failed -eq 0) {
                Write-SelftestPass 'skip report names pointer_input_unavailable with no failures'
            } else {
                Write-SelftestFail "skip report has wrong summary: $((Get-Content -LiteralPath $pointerReport -Raw).Trim())"
            }
        } catch {
            Write-SelftestFail "skip report is not valid JSON: $($_.Exception.Message)"
        }
    } else {
        Write-SelftestFail 'pointer_input skip did not write report.json'
    }
} else {
    Write-SelftestFail 'pointer_input skip did not create a run directory'
}

# 5. Coverage negative path: inject an enum variant with no journey. This must
# fail with the exact "unmapped capabilities" message, without a viewer.
$covBad = Invoke-E2eChild -Arguments @('-Coverage', '-CoverageExpectExtra', 'SelftestUnmapped')
if ($covBad.ExitCode -eq 1 -and $covBad.Output -match 'unmapped capabilities') {
    Write-SelftestPass 'unmapped capability fails coverage with exit 1'
} else {
    Write-SelftestFail "coverage failure exit=$($covBad.ExitCode): $($covBad.Output.Trim())"
}

# 6. Coverage positive path: every real Capability variant is mapped.
$covOk = Invoke-E2eChild -Arguments @('-Coverage')
if ($covOk.ExitCode -eq 0 -and $covOk.Output -match 'E2E COVERAGE OK') {
    Write-SelftestPass 'full capability coverage exits 0'
} else {
    Write-SelftestFail "coverage pass exit=$($covOk.ExitCode): $($covOk.Output.Trim())"
}

if ($script:Failures -gt 0) {
    Write-Output "E2E SELFTEST FAILED: passes=$($script:Passes) failures=$($script:Failures)"
    exit 1
}
Write-Output "E2E SELFTEST OK: $($script:Passes) checks"
exit 0
