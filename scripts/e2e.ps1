# Human-like end-to-end journey runner for PDFXI (Windows, UI Automation).
#
# Drives the real installed or built viewer through JSON journeys using UI
# Automation and posted window messages by default. With -PointerInput it uses
# real OS input through scripts/ui-harness.ps1 (SendInput), because the app
# ignores posted pointer messages (see ADR 0016). Real input is confined to the
# marked block below and is only reachable when -PointerInput is set.
# The static check rejects SendInput call sites and Real-* call sites outside
# that marked block, so a stray injection path cannot be added silently.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e.ps1 -List
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e.ps1 -Coverage
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e.ps1 -Suite smoke -Exe <viewer.exe>
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e.ps1 -Suite smoke -Journey home-recent-compact -Exe <exe>
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e.ps1 -Journey bug-004-line-selection -PointerInput -Exe <exe>
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e.ps1 -Suite smoke -Exe target\debug\pdfxi-ui.exe -PdfiumPath <pdfium.dll>
#
# Copy pdfium.dll from the PDFium cache beside the viewer; the check runs
# before the first journey window opens.
#
# Pointer input (click/drag/wheel) is opt-in: -PointerInput is off by default.
# A journey declaring requires: "pointer_input", or containing a pointer step,
# reports SKIP (pointer_input_unavailable) instead of a failure when the switch
# is off. With the switch on, a pointer step that cannot prove the viewer is
# foreground and owns the target point reports SKIP (pointer_focus_unavailable)
# for the journey; it is never a PASS and never a product FAIL. Pass
# -PointerInput only from the human-tester agent or an interactive desktop.
#
# Process isolation: only the viewer process this run started is targeted.
# Get-UiProc/Get-UiWin below are pinned to $script:E2ePid, so another viewer
# from the same executable path is never clicked or closed.
#
# Artifacts (default target/e2e/<run-id>/): report.json, report.md, triage.md,
# journey copies, isolated profile/, screenshots/ and logs/.

[CmdletBinding()]
param(
    [string]$Suite = 'smoke',
    [string]$Exe = '',
    [string]$Cli = '',
    [string]$PdfiumPath = '',
    [string]$OutDir = '',
    [string]$Journey = '',
    [switch]$List,
    [switch]$Coverage,
    # Test hook: simulate an enum variant with no journey; used by e2e-selftest.ps1.
    [string]$CoverageExpectExtra = '',
    [switch]$Keep,
    [switch]$PointerInput,
    [string]$ProfileDir = '',
    [int]$TimeoutSec = 240,
    [switch]$SelfCheckOnly,
    # Viewer-free checks for the opt-in real pointer input path.
    [switch]$PointerSelfTestOnly,
    # Viewer-free checks for the clipboard text-only pre-flight.
    [switch]$ClipboardSelfTestOnly
)

$ErrorActionPreference = 'Stop'
$script:Root = Split-Path $PSScriptRoot -Parent
$script:JourneysDir = Join-Path $PSScriptRoot 'e2e\journeys'

function Resolve-E2ePath {
    param([string]$Path)
    if (-not $Path) { return '' }
    if ([System.IO.Path]::IsPathRooted($Path)) {
        return [System.IO.Path]::GetFullPath($Path)
    }
    return [System.IO.Path]::GetFullPath((Join-Path $script:Root $Path))
}

# Refuse forbidden call sites. SendInput is never called in the runner, its
# selftest or scripts/e2e/**. Real-* calls are allowed only inside the marked
# opt-in block in this file, which is reachable only when -PointerInput is set.
# The patterns are assembled from fragments so this checker's own source does
# not match them. Definitions in the shared harness are outside the scanned set
# and are therefore allowed.
function Test-NoInputInjection {
    $realPattern = 'Real-' + '(Click|Drag|Chord|Type|ClickType|Seq)\s*\('
    $sendPattern = 'Send' + 'Input\s*\('
    $blockPattern = '(?s)# BEGIN OPT-IN REAL POINTER INPUT.*?# END OPT-IN REAL POINTER INPUT'
    $files = @(
        (Join-Path $PSScriptRoot 'e2e.ps1'),
        (Join-Path $PSScriptRoot 'e2e-selftest.ps1')
    )
    $e2eDir = Join-Path $PSScriptRoot 'e2e'
    if (Test-Path -LiteralPath $e2eDir) {
        $files += @(Get-ChildItem -LiteralPath $e2eDir -Recurse -File -Filter *.ps1 |
            ForEach-Object { $_.FullName })
    }
    $bad = @()
    foreach ($file in $files) {
        if (-not (Test-Path -LiteralPath $file)) { continue }
        $text = Get-Content -LiteralPath $file -Raw
        if ($text -match $sendPattern) { $bad += "$file (SendInput)" }
        $scanText = [regex]::Replace($text, $blockPattern, '')
        if ($scanText -match $realPattern) { $bad += "$file (Real-* outside the opt-in block)" }
    }
    if ($bad.Count) {
        $script:StaticCheckDetail = "FORBIDDEN INPUT CALL SITE: $($bad -join ', ')"
        return $false
    }
    $script:StaticCheckDetail = 'STATIC CHECK OK: no OS-level input injection outside the opt-in block'
    return $true
}

function Load-Journeys {
    # Assign to a script-scoped variable instead of returning the array:
    # PowerShell's pipeline enumeration turns PSCustomObject arrays into strings
    # at the call site, which loses every journey field.
    $script:AllJourneys = @()
    if (-not (Test-Path -LiteralPath $script:JourneysDir)) { return }
    foreach ($file in (Get-ChildItem -LiteralPath $script:JourneysDir -Recurse -File -Filter *.json)) {
        try {
            $definition = Get-Content -LiteralPath $file.FullName -Raw | ConvertFrom-Json
        } catch {
            Write-Warning "skip invalid journey $($file.FullName): $($_.Exception.Message)"
            continue
        }
        $capabilities = @()
        if ($null -ne $definition.capabilities) { $capabilities = @($definition.capabilities) }
        $script:AllJourneys += [pscustomobject]@{
            Id               = [string]$definition.id
            Title            = [string]$definition.title
            Suite            = [string]$definition.suite
            Bug              = [string]$definition.bug
            Requires         = [string]$definition.requires
            Capabilities     = $capabilities
            NeedsPointerInput = (Test-JourneyPointerInput $definition)
            Definition       = $definition
            Path             = $file.FullName
        }
    }
}

# A journey needs pointer input when it declares the capability or when any
# step is a click/drag/wheel. UIA invocation, posted text and window messages
# are not pointer input and stay runnable on headless hosts.
$script:PointerStepKinds = @(
    'click', 'click_el', 'harness_click', 'click_page_fraction', 'wheel', 'drag'
)

function Test-JourneyPointerInput {
    param($Definition)
    if ([string]$Definition.requires -eq 'pointer_input') { return $true }
    foreach ($step in @($Definition.steps)) {
        if ($script:PointerStepKinds -contains [string]$step.kind) { return $true }
    }
    return $false
}

# Read the Capability enum without compiling or editing the app crate. Only the
# enum body is scanned, and doc comments are stripped before the variant regex,
# so a prose mention of a capability cannot create a phantom requirement.
function Get-CapabilityVariants {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "capability source not found: $Path"
    }
    $text = Get-Content -LiteralPath $Path -Raw
    $start = [regex]::Match($text, '(?m)^\s*pub\s+enum\s+Capability\s*\{')
    if (-not $start.Success) { throw "Capability enum not found in $Path" }
    $open = $text.IndexOf('{', $start.Index)
    $depth = 0
    $close = -1
    for ($i = $open; $i -lt $text.Length; $i++) {
        if ($text[$i] -eq '{') { $depth++ }
        elseif ($text[$i] -eq '}') {
            $depth--
            if ($depth -eq 0) { $close = $i; break }
        }
    }
    if ($close -lt 0) { throw "unterminated Capability enum in $Path" }
    $body = $text.Substring($open + 1, $close - $open - 1)
    $body = [regex]::Replace($body, '(?m)^\s*///.*$', '')
    $body = [regex]::Replace($body, '(?m)^\s*//.*$', '')
    $variants = @()
    foreach ($match in [regex]::Matches($body, '(?m)^\s*([A-Z][A-Za-z0-9]*)\s*,')) {
        $variants += $match.Groups[1].Value
    }
    return @($variants | Select-Object -Unique)
}

# Print capability -> journeys and fail when a variant is unmapped or a journey
# names a capability the enum does not declare. The -CoverageExpectExtra hook
# lets the selftest prove the failure path without editing a journey file.
function Invoke-CapabilityCoverage {
    param($Journeys, [string]$ExpectExtra = '')
    $source = Join-Path $script:Root 'crates\pdfxi-app\src\shell\capabilities.rs'
    $variants = @(Get-CapabilityVariants -Path $source)
    if ($ExpectExtra) {
        foreach ($extra in ($ExpectExtra -split ',')) {
            $name = $extra.Trim()
            if ($name) { $variants += $name }
        }
    }
    $variants = @($variants | Select-Object -Unique)

    $map = @{}
    foreach ($variant in $variants) { $map[$variant] = @() }
    $unknown = @()
    foreach ($journey in $Journeys) {
        foreach ($name in @($journey.Capabilities)) {
            $capability = [string]$name
            if (-not $capability) { continue }
            if (-not $map.ContainsKey($capability)) {
                $unknown += "$capability ($($journey.Id))"
                continue
            }
            $map[$capability] = @($map[$capability]) + @($journey.Id)
        }
    }

    Write-Output 'CAPABILITY                 JOURNEYS'
    Write-Output '-------------------------  --------------------------------------------------'
    foreach ($variant in ($variants | Sort-Object)) {
        $names = @($map[$variant])
        $cell = if ($names.Count) { $names -join ', ' } else { '(none)' }
        Write-Output ('{0,-25}  {1}' -f $variant, $cell)
    }

    $unmapped = @($variants | Where-Object { @($map[$_]).Count -eq 0 } | Sort-Object)
    $unknownNames = @($unknown | Select-Object -Unique | Sort-Object)
    $script:CoverageExitCode = 0
    if ($unmapped.Count) {
        Write-Output "E2E COVERAGE FAILED: unmapped capabilities: $($unmapped -join ', ')"
        $script:CoverageExitCode = 1
    }
    if ($unknownNames.Count) {
        Write-Output "E2E COVERAGE FAILED: unknown capabilities: $($unknownNames -join ', ')"
        $script:CoverageExitCode = 1
    }
    if ($script:CoverageExitCode -ne 0) { return }

    $coveredJourneys = @($Journeys | Where-Object { @($_.Capabilities).Count -gt 0 }).Count
    Write-Output ("E2E COVERAGE OK: {0} capabilities mapped by {1} journey(s)" -f $variants.Count, $coveredJourneys)
}

function Resolve-Tokens {
    param([string]$Value)
    if (-not $Value) { return $Value }
    $value = $Value -replace '\{ROOT\}', ($script:Root -replace '\\', '/')
    $value = $value -replace '\{RUN\}', ($script:RunDir -replace '\\', '/')
    $value = $value -replace '\{JOURNEY\}', ($script:JourneyDir -replace '\\', '/')
    return $value
}

function Seed-Library {
    param([int]$Count)
    if ($Count -le 0) { return }
    $appData = Join-Path $script:ProfileDir 'AppData\PDFXI'
    New-Item -ItemType Directory -Force -Path $appData | Out-Null
    $fixture = Join-Path $script:Root 'fixtures\text-hello.pdf'
    $lines = @()
    for ($i = 1; $i -le $Count; $i++) {
        $title = 'E2E Recent {0:D2}' -f $i
        $lines += '[[recent]]'
        $lines += 'path = "{0}"' -f ($fixture -replace '\\', '/')
        $lines += 'title = "{0}"' -f $title
        $lines += 'last_opened = "2026-11-29T12:00:00Z"'
        $lines += 'last_page = 1'
    }
    $path = Join-Path $appData 'library.toml'
    [System.IO.File]::WriteAllLines($path, $lines, (New-Object System.Text.UTF8Encoding($false)))
    Write-Output "SEEDED $Count recents in $path"
}

function Get-PageBoundsFromImage {
    param([Parameter(Mandatory = $true)][string]$Png)
    Add-Type -AssemblyName System.Drawing
    $bmp = [System.Drawing.Bitmap]::FromFile($Png)
    try {
        $w = $bmp.Width; $h = $bmp.Height
        $bestStart = -1; $bestLen = 0
        foreach ($fraction in @(0.35, 0.45, 0.55, 0.65, 0.75)) {
            $row = [int]($h * $fraction)
            $start = -1
            for ($x = [int]($w * 0.15); $x -lt [int]($w * 0.90); $x++) {
                $c = $bmp.GetPixel($x, $row)
                $white = ($c.R -gt 225 -and $c.G -gt 225 -and $c.B -gt 225)
                if ($white -and $start -lt 0) { $start = $x }
                if ((-not $white) -and $start -ge 0) {
                    if (($x - $start) -gt $bestLen) { $bestLen = $x - $start; $bestStart = $start }
                    $start = -1
                }
            }
            if ($start -ge 0 -and (($w - $start) -gt $bestLen)) { $bestLen = $w - $start; $bestStart = $start }
        }
        if ($bestLen -lt 200 -or $bestStart -lt 0) { return $null }
        $col = $bestStart + [int]($bestLen * 0.1)
        $bestY1 = -1; $bestY2 = -1; $bestH = 0; $ystart = -1
        for ($y = [int]($h * 0.05); $y -lt [int]($h * 0.98); $y++) {
            $c = $bmp.GetPixel($col, $y)
            $white = ($c.R -gt 225 -and $c.G -gt 225 -and $c.B -gt 225)
            if ($white -and $ystart -lt 0) { $ystart = $y }
            if ((-not $white) -and $ystart -ge 0) {
                if (($y - $ystart) -gt $bestH) { $bestH = $y - $ystart; $bestY1 = $ystart; $bestY2 = $y - 1 }
                $ystart = -1
            }
        }
        if ($ystart -ge 0 -and (($h - $ystart) -gt $bestH)) {
            $bestH = $h - $ystart; $bestY1 = $ystart; $bestY2 = $h - 1
        }
        if ($bestH -lt 200 -or $bestY1 -lt 0) { return $null }
        return @($bestStart, $bestY1, $bestLen, $bestH)
    } finally { $bmp.Dispose() }
}

function StepInt {
    param($Step, [string]$Name, [int]$Default)
    if ($null -ne $Step.$Name) { return [int]$Step.$Name }
    return $Default
}

function Get-TreeLines {
    param([int]$MaxNodes = 1500)
    $lines = @(Tree -MaxNodes $MaxNodes)
    return @($lines | Where-Object { $_ -notmatch '^TREE nodes=' })
}

function Get-ElsByName {
    param([string]$Name, [string]$Type = '', [switch]$Regex, [IntPtr]$Hwnd = [IntPtr]::Zero)
    if ($Hwnd -eq [IntPtr]::Zero) { $Hwnd = Get-UiWin }
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($Hwnd)
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.Condition]::TrueCondition)
    $found = @()
    foreach ($element in $all) {
        try {
            $current = $element.Current
            $nameOk = if ($Regex) { $current.Name -match $Name } else { $current.Name -eq $Name }
            $typeName = $current.ControlType.ProgrammaticName -replace '^ControlType\.', ''
            if ($nameOk -and (-not $Type -or $typeName -eq $Type)) { $found += $element }
        } catch { }
    }
    return $found
}

function Get-ElCenter {
    param($Element)
    if ($null -eq $Element) { return $null }
    # Never let an array of elements reach member access: PowerShell's member
    # enumeration would produce an Object[] for Width/Height and the scalar
    # division below would throw "op_Division".
    if ($Element -is [array]) { $Element = $Element | Select-Object -First 1 }
    if ($null -eq $Element) { return $null }
    try {
        $rect = [System.Windows.Rect]($Element.Current.BoundingRectangle)
    } catch {
        return $null
    }
    if ($rect.IsEmpty) { return $null }
    $x = [double]$rect.X
    $y = [double]$rect.Y
    $w = [double]$rect.Width
    $h = [double]$rect.Height
    return @(($x + ($w / 2.0)), ($y + ($h / 2.0)))
}

function Find-NearElement {
    param(
        [string]$Anchor,
        [string]$Name,
        [int]$MaxDistancePx = 200,
        [int]$SameRowTolerancePx = 16
    )
    $anchorEl = Get-ElsByName -Name $Anchor -Type 'Button' | Select-Object -First 1
    if ($null -eq $anchorEl) { return $null }
    $ac = Get-ElCenter $anchorEl
    if ($null -eq $ac) { return $null }
    $candidates = @(Get-ElsByName -Name $Name -Type 'Button')
    $best = $null
    $bestDistance = [double]::MaxValue
    foreach ($candidate in $candidates) {
        $cc = Get-ElCenter $candidate
        if (-not $cc) { continue }
        $dy = [math]::Abs([double]$cc[1] - [double]$ac[1])
        if ($dy -gt $SameRowTolerancePx) { continue }
        $dx = [math]::Abs([double]$cc[0] - [double]$ac[0])
        if ($dx -gt $MaxDistancePx) { continue }
        if ($dx -lt $bestDistance) { $bestDistance = $dx; $best = $candidate }
    }
    return $best
}

# Post a left click with the mouse-down and mouse-up in separate frames. The
# real cursor is placed over the target so winit does not emit WM_MOUSELEAVE
# between the frames, and is restored afterwards. This is a posted click, not
# OS-level input injection.
function Post-ClickFrames {
    param([int]$X, [int]$Y, [IntPtr]$Hwnd, [int]$SettleMs = 600)
    $cursor = New-Object RvW+POINT
    [void][RvW]::GetCursorPos([ref]$cursor)
    $origin = Get-WinOrigin $Hwnd
    $sx = $origin[0] + $X; $sy = $origin[1] + $Y
    try {
        # Give the target window keyboard/pointer focus through UIA before
        # posting pointer messages; winit may drop pointer events otherwise.
        try { (Get-UiRoot $Hwnd).SetFocus() } catch { }
        Start-Sleep -Milliseconds 80
        [void][RvW]::SetCursorPos($sx, $sy)
        Start-Sleep -Milliseconds 60
        # PostMessage lparam is in CLIENT coordinates; X/Y are window-relative
        # screenshot coordinates, which include the caption chrome.
        $client = New-Object RvW+POINT
        $client.X = $sx; $client.Y = $sy
        [void][RvW]::ScreenToClient($Hwnd, [ref]$client)
        $lp = [RvW]::MakeLParam($client.X, $client.Y)
        [void][RvW]::PostMessage($Hwnd, 0x0200, [IntPtr]::Zero, $lp)
        Start-Sleep -Milliseconds 40
        [void][RvW]::PostMessage($Hwnd, 0x0201, [IntPtr]1, $lp)
        Start-Sleep -Milliseconds 60
        [void][RvW]::PostMessage($Hwnd, 0x0202, [IntPtr]::Zero, $lp)
        Start-Sleep -Milliseconds $SettleMs
    } finally {
        [void][RvW]::SetCursorPos($cursor.X, $cursor.Y)
    }
    Write-Output "POSTCLICK ($X,$Y) down/up separate frames"
}

# Posted drag: move, down, a frame, interpolated moves, a frame, up. The real
# cursor is kept on the window for the same reason as Post-ClickFrames.
function Post-DragFrames {
    param([int]$X1, [int]$Y1, [int]$X2, [int]$Y2, [IntPtr]$Hwnd, [int]$Steps = 14, [int]$SettleMs = 600)
    $cursor = New-Object RvW+POINT
    [void][RvW]::GetCursorPos([ref]$cursor)
    $origin = Get-WinOrigin $Hwnd
    try {
        [void][RvW]::SetCursorPos(($origin[0] + $X1), ($origin[1] + $Y1))
        Start-Sleep -Milliseconds 60
        $p1 = New-Object RvW+POINT; $p1.X = $origin[0] + $X1; $p1.Y = $origin[1] + $Y1
        [void][RvW]::ScreenToClient($Hwnd, [ref]$p1)
        $p2 = New-Object RvW+POINT; $p2.X = $origin[0] + $X2; $p2.Y = $origin[1] + $Y2
        [void][RvW]::ScreenToClient($Hwnd, [ref]$p2)
        [void][RvW]::PostMessage($Hwnd, 0x0200, [IntPtr]::Zero, [RvW]::MakeLParam($p1.X, $p1.Y))
        Start-Sleep -Milliseconds 40
        [void][RvW]::PostMessage($Hwnd, 0x0201, [IntPtr]1, [RvW]::MakeLParam($p1.X, $p1.Y))
        Start-Sleep -Milliseconds 60
        for ($i = 1; $i -le $Steps; $i++) {
            $x = [int]($p1.X + ($p2.X - $p1.X) * $i / $Steps)
            $y = [int]($p1.Y + ($p2.Y - $p1.Y) * $i / $Steps)
            [void][RvW]::PostMessage($Hwnd, 0x0200, [IntPtr]1, [RvW]::MakeLParam($x, $y))
            Start-Sleep -Milliseconds 30
        }
        Start-Sleep -Milliseconds 60
        [void][RvW]::PostMessage($Hwnd, 0x0202, [IntPtr]::Zero, [RvW]::MakeLParam($p2.X, $p2.Y))
        Start-Sleep -Milliseconds $SettleMs
    } finally {
        [void][RvW]::SetCursorPos($cursor.X, $cursor.Y)
    }
    Write-Output "POSTDRAG ($X1,$Y1)->($X2,$Y2)"
}

# Post a modifier chord as window messages: modifiers down, key down, key up,
# modifiers up. No SendInput is used.
function Post-Chord {
    param([string[]]$Keys, [IntPtr]$Hwnd, [int]$SettleMs = 700)
    $down = 0x0100; $up = 0x0101
    foreach ($key in $Keys) {
        $vk = [Convert]::ToInt32($key, 16)
        $scan = [int][RvW]::MapVirtualKey([uint32]$vk, 0)
        $lp = [IntPtr]([int64](1 -bor ($scan -shl 16)))
        [void][RvW]::PostMessage($Hwnd, $down, [IntPtr]$vk, $lp)
        Start-Sleep -Milliseconds 40
    }
    for ($i = $Keys.Count - 1; $i -ge 0; $i--) {
        $vk = [Convert]::ToInt32($Keys[$i], 16)
        $scan = [int][RvW]::MapVirtualKey([uint32]$vk, 0)
        $lp = [IntPtr]([int64](1 -bor ($scan -shl 16)) -bor 0xC0000000L)
        [void][RvW]::PostMessage($Hwnd, $up, [IntPtr]$vk, $lp)
        Start-Sleep -Milliseconds 40
    }
    Start-Sleep -Milliseconds $SettleMs
    Write-Output ("POSTCHORD " + (($Keys | ForEach-Object { '0x{0}' -f $_ }) -join '+'))
}

# ---- Pointer ownership and opt-in real input -------------------------------
# Only the viewer process this run started may receive input. The helpers below
# are pure so the selftest can prove the refusal rules with no viewer running.

# Return the subset of process-like objects whose Id matches the runner-started
# viewer. An unknown expected pid matches nothing: there is no safe default.
function Select-OwnedProcess {
    param($Processes, [int]$ExpectedPid)
    if ($ExpectedPid -le 0) { return @() }
    return @($Processes | Where-Object { [int]$_.Id -eq $ExpectedPid })
}

# Empty string means real pointer input is ready. Any other value explains why
# it must be refused. Every refusal is reported as SKIP pointer_focus_unavailable
# by the caller; none may become a PASS or a product FAIL.
function Get-PointerAbortReason {
    param(
        [int]$ExpectedPid,
        [int]$CandidatePid,
        [IntPtr]$Hwnd,
        [IntPtr]$ForegroundHwnd,
        [bool]$PointIsUi
    )
    if ($ExpectedPid -le 0) { return 'the runner-started viewer pid is unknown' }
    if ($CandidatePid -le 0) { return 'the target window has no process id' }
    if ($CandidatePid -ne $ExpectedPid) {
        return "window pid $CandidatePid is not the runner-started pid $ExpectedPid"
    }
    if ($Hwnd -eq [IntPtr]::Zero) { return 'the viewer window handle is empty' }
    if ($ForegroundHwnd -ne $Hwnd) { return 'the viewer is not the foreground window' }
    if (-not $PointIsUi) { return 'the point does not belong to the viewer' }
    return ''
}

# Build the SKIP record a refused pointer step returns. Kept separate from the
# Win32 calls so the selftest can assert the status and reason directly.
function Get-PointerRefusal {
    param(
        [int]$ExpectedPid,
        [int]$CandidatePid,
        [IntPtr]$Hwnd,
        [IntPtr]$ForegroundHwnd,
        [bool]$PointIsUi,
        [int]$Index = 0,
        [string]$Kind = 'pointer',
        [string]$Description = ''
    )
    $why = Get-PointerAbortReason -ExpectedPid $ExpectedPid -CandidatePid $CandidatePid `
        -Hwnd $Hwnd -ForegroundHwnd $ForegroundHwnd -PointIsUi $PointIsUi
    if (-not $why) { return $null }
    [pscustomobject]@{
        index       = $Index
        kind        = $Kind
        description = $Description
        status      = 'SKIP'
        reason      = 'pointer_focus_unavailable'
        detail      = $why
        screenshot  = ''
    }
}

function New-PointerSkipRecord {
    param([int]$Index, [string]$Kind, [string]$Description, [string]$Why)
    [pscustomobject]@{
        index       = $Index
        kind        = $Kind
        description = $Description
        status      = 'SKIP'
        reason      = 'pointer_focus_unavailable'
        detail      = $Why
        screenshot  = ''
    }
}

function Get-WindowProcessId {
    param([IntPtr]$Hwnd)
    if ($Hwnd -eq [IntPtr]::Zero) { return 0 }
    $processId = [uint32]0
    [void][RvW]::GetWindowThreadProcessId($Hwnd, [ref]$processId)
    return [int]$processId
}

# Require that the pinned viewer is foreground and owns this screen point.
# Returns a refusal record or $null. Callers then run the real action.
function Test-RealPointerTarget {
    param(
        [IntPtr]$Hwnd,
        [int]$ScreenX,
        [int]$ScreenY,
        [int]$Index = 0,
        [string]$Kind = 'pointer'
    )
    $onUi = Test-PointIsUi -Sx $ScreenX -Sy $ScreenY -Hwnd $Hwnd
    return (Get-PointerRefusal -ExpectedPid $script:E2ePid `
        -CandidatePid (Get-WindowProcessId $Hwnd) -Hwnd $Hwnd `
        -ForegroundHwnd ([RvW]::GetForegroundWindow()) -PointIsUi $onUi `
        -Index $Index -Kind $Kind)
}

# BEGIN OPT-IN REAL POINTER INPUT
# The only Real-* call sites in this runner. Each helper enters one focus
# session, proves the viewer owns the point and is foreground, performs the
# requested real action, then restores the cursor and the previous foreground
# window. A refused guard returns @{ Skip = '<why>' } and sends no input.
function Invoke-RealClickAt {
    param([int]$X, [int]$Y, [IntPtr]$Hwnd, [int]$SettleMs = 600)
    $origin = Get-WinOrigin $Hwnd
    $fg = Enter-Real $Hwnd
    try {
        $refusal = Test-RealPointerTarget -Hwnd $Hwnd -ScreenX ($origin[0] + $X) `
            -ScreenY ($origin[1] + $Y) -Kind 'click'
        if ($refusal) { return @{ Skip = $refusal.detail } }
        $line = Real-Click -X $X -Y $Y -Hwnd $Hwnd -SettleMs $SettleMs
        $text = (@($line) -join ' ')
        if ($text -match 'ABORTED') { return @{ Skip = $text } }
        return @{ Detail = "foreground=$fg $text" }
    } finally { Exit-Real }
}

function Invoke-RealWheelAt {
    param([int]$X, [int]$Y, [int]$Notches, [IntPtr]$Hwnd, [int]$SettleMs = 600)
    $origin = Get-WinOrigin $Hwnd
    $fg = Enter-Real $Hwnd
    try {
        $refusal = Test-RealPointerTarget -Hwnd $Hwnd -ScreenX ($origin[0] + $X) `
            -ScreenY ($origin[1] + $Y) -Kind 'wheel'
        if ($refusal) { return @{ Skip = $refusal.detail } }
        [void][RvW]::SetCursorPos(($origin[0] + $X), ($origin[1] + $Y))
        Start-Sleep -Milliseconds 150
        [RvW]::MouseWheel($Notches * 120)
        Start-Sleep -Milliseconds $SettleMs
        return @{ Detail = "REALWHEEL ($X,$Y) notches=$Notches foreground=$fg" }
    } finally { Exit-Real }
}

function Invoke-RealDragAt {
    param([int]$X1, [int]$Y1, [int]$X2, [int]$Y2, [IntPtr]$Hwnd, [int]$SettleMs = 600)
    $origin = Get-WinOrigin $Hwnd
    $fg = Enter-Real $Hwnd
    try {
        $refusal = Test-RealPointerTarget -Hwnd $Hwnd -ScreenX ($origin[0] + $X1) `
            -ScreenY ($origin[1] + $Y1) -Kind 'drag'
        if ($refusal) { return @{ Skip = $refusal.detail } }
        $line = Real-DragSession -X1 $X1 -Y1 $Y1 -X2 $X2 -Y2 $Y2 `
            -Foreground (([RvW]::GetForegroundWindow()) -eq $Hwnd) `
            -Hwnd $Hwnd -SettleMs $SettleMs
        $text = (@($line) -join ' ')
        if ($text -match 'ABORTED') { return @{ Skip = $text } }
        return @{ Detail = "foreground=$fg $text" }
    } finally { Exit-Real }
}
# END OPT-IN REAL POINTER INPUT

# Viewer-free proof of the refusal and ownership rules. Printed by
# -PointerSelfTestOnly and asserted by scripts/e2e-selftest.ps1.
function Invoke-PointerSelfTest {
    $say = { param([string]$Name, [bool]$Ok)
        if ($Ok) { Write-Output "PASS pointer selftest: $Name" }
        else { Write-Output "FAIL pointer selftest: $Name"; $script:PointerSelfTestFailures++ }
        $script:PointerSelfTestChecks++
    }
    $script:PointerSelfTestChecks = 0
    $script:PointerSelfTestFailures = 0

    $fgRefusal = Get-PointerRefusal -ExpectedPid 200 -CandidatePid 200 `
        -Hwnd ([IntPtr]1) -ForegroundHwnd ([IntPtr]2) -PointIsUi $true
    & $say 'not-foreground gives SKIP pointer_focus_unavailable' `
        ($null -ne $fgRefusal -and $fgRefusal.status -eq 'SKIP' -and
         $fgRefusal.reason -eq 'pointer_focus_unavailable')

    $pointRefusal = Get-PointerRefusal -ExpectedPid 200 -CandidatePid 200 `
        -Hwnd ([IntPtr]1) -ForegroundHwnd ([IntPtr]1) -PointIsUi $false
    & $say 'point-not-on-viewer gives SKIP' `
        ($null -ne $pointRefusal -and $pointRefusal.status -eq 'SKIP' -and
         $pointRefusal.reason -eq 'pointer_focus_unavailable')

    $pidRefusal = Get-PointerRefusal -ExpectedPid 200 -CandidatePid 100 `
        -Hwnd ([IntPtr]1) -ForegroundHwnd ([IntPtr]1) -PointIsUi $true
    & $say 'PID match rejects another window' `
        ($null -ne $pidRefusal -and $pidRefusal.status -eq 'SKIP' -and
         $pidRefusal.detail -match 'not the runner-started pid')

    $unknownPid = Get-PointerRefusal -ExpectedPid 0 -CandidatePid 0 `
        -Hwnd ([IntPtr]1) -ForegroundHwnd ([IntPtr]1) -PointIsUi $true
    & $say 'unknown runner pid is refused' `
        ($null -ne $unknownPid -and $unknownPid.status -eq 'SKIP')

    $ready = Get-PointerRefusal -ExpectedPid 200 -CandidatePid 200 `
        -Hwnd ([IntPtr]1) -ForegroundHwnd ([IntPtr]1) -PointIsUi $true
    & $say 'owned foreground point is allowed' ($null -eq $ready)

    $processes = @(
        [pscustomobject]@{ Id = 100 },
        [pscustomobject]@{ Id = 200 }
    )
    $owned = @(Select-OwnedProcess -Processes $processes -ExpectedPid 200)
    & $say 'PID selection keeps only the runner-started process' `
        ($owned.Count -eq 1 -and [int]$owned[0].Id -eq 200)
    $none = @(Select-OwnedProcess -Processes $processes -ExpectedPid 0)
    & $say 'unknown PID selects no process' ($none.Count -eq 0)

    if ($script:PointerSelfTestFailures -gt 0) {
        Write-Output ("POINTER SELFTEST FAILED: checks={0} failures={1}" -f `
            $script:PointerSelfTestChecks, $script:PointerSelfTestFailures)
        return
    }
    Write-Output ("POINTER SELFTEST OK: {0} checks" -f $script:PointerSelfTestChecks)
}

function Invoke-CliText {
    param([string]$File)
    if (-not $script:CliPath -or -not (Test-Path -LiteralPath $script:CliPath)) {
        throw 'assert_file_text needs a CLI; pass -Cli or place pdfxi.exe beside the viewer'
    }
    $stdout = Join-Path $script:JourneyDir 'logs\cli-stdout.txt'
    $stderr = Join-Path $script:JourneyDir 'logs\cli-stderr.txt'
    $oldTemp = $env:TEMP; $oldTmp = $env:TMP
    try {
        $env:TEMP = $script:ProfileTemp; $env:TMP = $script:ProfileTemp
        $process = Start-Process -FilePath $script:CliPath -ArgumentList @('text', $File) -Wait -PassThru `
            -RedirectStandardOutput $stdout -RedirectStandardError $stderr -NoNewWindow
        $out = ''
        if (Test-Path -LiteralPath $stdout) { $out += (Get-Content -LiteralPath $stdout -Raw) }
        if (Test-Path -LiteralPath $stderr) { $out += (Get-Content -LiteralPath $stderr -Raw) }
        return [pscustomobject]@{ ExitCode = $process.ExitCode; Text = $out }
    } finally {
        $env:TEMP = $oldTemp; $env:TMP = $oldTmp
    }
}

# The e2e clipboard boundary. Tests pass a table with the same keys so no real
# clipboard is touched. GetDataObject/GetText are read-only; SetText and Clear
# are the only writers.
function New-E2eClipboardProvider {
    param([hashtable]$Overrides = @{})
    Add-Type -AssemblyName System.Windows.Forms
    $provider = @{
        Name = 'real'
        GetDataObject = { [System.Windows.Forms.Clipboard]::GetDataObject() }
        GetText = {
            if ([System.Windows.Forms.Clipboard]::ContainsText()) {
                return [string][System.Windows.Forms.Clipboard]::GetText()
            }
            return ''
        }
        SetText = { param([string]$Text) [System.Windows.Forms.Clipboard]::SetText($Text) }
        Clear = { [System.Windows.Forms.Clipboard]::Clear() }
    }
    foreach ($key in $Overrides.Keys) { $provider[$key] = $Overrides[$key] }
    return $provider
}

# Returns Ok plus a reason. A locked or unreadable clipboard is
# clipboard_unreadable (a SKIP), never a false FAIL.
function Test-PdfxiClipboardTextOnly {
    param([Parameter(Mandatory = $true)]$Provider)
    try {
        $object = & $Provider.GetDataObject
    } catch {
        return [pscustomobject]@{ Ok = $false; Reason = "clipboard_unreadable: $($_.Exception.Message)" }
    }
    if ($null -eq $object) { return [pscustomobject]@{ Ok = $true; Reason = '' } }
    try {
        $formats = @($object.GetFormats($false))
    } catch {
        return [pscustomobject]@{ Ok = $false; Reason = "clipboard_unreadable: $($_.Exception.Message)" }
    }
    if (-not $formats.Count) { return [pscustomobject]@{ Ok = $true; Reason = '' } }
    $textFormats = @('UnicodeText', 'Text', 'OEMText', 'Locale', 'System.String')
    foreach ($format in $formats) {
        if ($textFormats -contains [string]$format) { continue }
        return [pscustomobject]@{ Ok = $false; Reason = 'clipboard_not_text_only' }
    }
    return [pscustomobject]@{ Ok = $true; Reason = '' }
}

function Restore-E2eClipboardText {
    # e2e saves only the text value: the preflight refuses every non-text
    # format. It does not preserve the exact alias set, because SetText writes
    # the string back as UnicodeText. An empty clip is restored with Clear
    # because SetText('') throws. This documented limit is repeated in evidence.
    #
    # A transient clipboard-busy failure is retried a bounded number of times,
    # then the final failure is thrown so the caller can surface it instead of
    # swallowing it. Returns $true after a successful restore.
    param(
        [Parameter(Mandatory = $true)]$Provider,
        $SavedText,
        [int]$Retries = 5,
        [int]$DelayMs = 200
    )
    if ($Retries -lt 1) { $Retries = 1 }
    $lastError = $null
    for ($attempt = 1; $attempt -le $Retries; $attempt++) {
        try {
            if ([string]::IsNullOrEmpty($SavedText)) { & $Provider.Clear }
            else { & $Provider.SetText ([string]$SavedText) }
            return $true
        } catch {
            $lastError = $_
            if ($attempt -lt $Retries) { Start-Sleep -Milliseconds $DelayMs }
        }
    }
    throw "clipboard could not be restored after $Retries attempt(s): $($lastError.Exception.Message)"
}

function Restore-JourneyClipboard {
    # The journey finally path: one bounded restore attempt chain, then a
    # visible warning. Returns 'ok' or 'failed: <message>'. The journey status
    # still reflects the product under test; the warning is carried in the
    # result and triage instead of being swallowed by an empty catch.
    param(
        [Parameter(Mandatory = $true)]$Provider,
        $SavedText,
        [int]$Retries = 5,
        [int]$DelayMs = 200
    )
    try {
        [void](Restore-E2eClipboardText -Provider $Provider -SavedText $SavedText `
            -Retries $Retries -DelayMs $DelayMs)
        return 'ok'
    } catch {
        $warning = "clipboard restore failed after a bounded retry: $($_.Exception.Message)"
        Write-Warning $warning
        return "failed: $($_.Exception.Message)"
    }
}

function New-E2eTestDataObject {
    param([hashtable]$Formats)
    $object = New-Object System.Windows.Forms.DataObject
    foreach ($key in $Formats.Keys) { $object.SetData($key, $false, $Formats[$key]) }
    return $object
}

# Viewer-free proof of the clipboard pre-flight and text restore. In-memory
# DataObjects and fake provider tables stand in for the owner's clipboard; the
# real clipboard is never read or written.
function Invoke-ClipboardSelfTest {
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    $script:ClipboardSelfTestChecks = 0
    $script:ClipboardSelfTestFailures = 0
    $script:E2eLastSetText = $null
    $script:E2eLastClear = $false
    $say = {
        param([bool]$Ok, [string]$Name)
        if ($Ok) {
            $script:ClipboardSelfTestChecks++
            Write-Output "PASS clipboard selftest: $Name"
        } else {
            $script:ClipboardSelfTestFailures++
            Write-Output "FAIL clipboard selftest: $Name"
        }
    }

    $emptyProvider = @{
        GetDataObject = { New-Object System.Windows.Forms.DataObject }
        GetText = { '' }
        SetText = { param([string]$Text) $script:E2eLastSetText = $Text }
        Clear = { $script:E2eLastClear = $true }
    }
    $emptyCheck = Test-PdfxiClipboardTextOnly -Provider $emptyProvider
    & $say ($emptyCheck.Ok) 'an empty clipboard is text-only'

    $textProvider = @{
        GetDataObject = { New-E2eTestDataObject @{ 'UnicodeText' = 'hello'; 'Text' = 'hello' } }
        GetText = { 'hello' }
        SetText = { param([string]$Text) $script:E2eLastSetText = $Text }
        Clear = { $script:E2eLastClear = $true }
    }
    & $say ((Test-PdfxiClipboardTextOnly -Provider $textProvider).Ok) 'a text-only clipboard is text-only'

    $pictureProvider = @{
        GetDataObject = {
            New-E2eTestDataObject @{
                'Bitmap' = (New-Object System.Drawing.Bitmap 2, 2)
                'DeviceIndependentBitmap' = (New-Object System.IO.MemoryStream)
            }
        }
    }
    $pictureCheck = Test-PdfxiClipboardTextOnly -Provider $pictureProvider
    & $say (-not $pictureCheck.Ok -and $pictureCheck.Reason -eq 'clipboard_not_text_only') 'a picture clipboard is not text-only'

    $fileProvider = @{ GetDataObject = { New-E2eTestDataObject @{ 'FileDrop' = [string[]]@('C:\tmp\alpha.txt') } } }
    & $say (-not (Test-PdfxiClipboardTextOnly -Provider $fileProvider).Ok) 'a file-list clipboard is not text-only'

    $mixedProvider = @{
        GetDataObject = {
            New-E2eTestDataObject @{
                'UnicodeText' = 'hello'
                'HTML Format' = '<b>hello</b>'
                'FileDrop' = [string[]]@('C:\tmp\alpha.txt')
            }
        }
    }
    & $say (-not (Test-PdfxiClipboardTextOnly -Provider $mixedProvider).Ok) 'a mixed-format clipboard is not text-only'

    $customProvider = @{ GetDataObject = { New-E2eTestDataObject @{ 'CustomFormat' = [byte[]](9, 8, 7) } } }
    & $say (-not (Test-PdfxiClipboardTextOnly -Provider $customProvider).Ok) 'a custom-format clipboard is not text-only'

    $lockedProvider = @{
        GetDataObject = { throw (New-Object System.IO.IOException('clipboard is locked')) }
    }
    $lockedCheck = Test-PdfxiClipboardTextOnly -Provider $lockedProvider
    & $say (-not $lockedCheck.Ok -and $lockedCheck.Reason -match '^clipboard_unreadable') `
        'a locked clipboard is clipboard_unreadable (SKIP), not a FAIL'

    $script:E2eLastSetText = $null
    $script:E2eLastClear = $false
    [void](Restore-E2eClipboardText -Provider $emptyProvider -SavedText '')
    & $say ($script:E2eLastClear -and $null -eq $script:E2eLastSetText) `
        'restoring an empty clip calls Clear, never SetText("")'

    $script:E2eLastSetText = $null
    $script:E2eLastClear = $false
    [void](Restore-E2eClipboardText -Provider $textProvider -SavedText 'keep me')
    & $say ($script:E2eLastSetText -eq 'keep me' -and -not $script:E2eLastClear) `
        'restoring a text clip calls SetText with the saved string'

    # Bounded retry: two transient "clipboard busy" failures must not lose the
    # saved text, and an exhausted retry must throw a reason instead of
    # returning silently.
    $script:E2eSetTextAttempts = 0
    $script:E2eLastSetText = $null
    $flakyProvider = @{
        GetDataObject = { New-Object System.Windows.Forms.DataObject }
        GetText = { 'keep me' }
        SetText = {
            param([string]$Text)
            $script:E2eSetTextAttempts++
            if ($script:E2eSetTextAttempts -lt 3) {
                throw (New-Object System.IO.IOException('simulated clipboard busy'))
            }
            $script:E2eLastSetText = $Text
        }
        Clear = { $script:E2eLastClear = $true }
    }
    $flakyRestored = Restore-E2eClipboardText -Provider $flakyProvider -SavedText 'keep me' -Retries 5 -DelayMs 1
    & $say ($flakyRestored -eq $true -and $script:E2eSetTextAttempts -eq 3 -and
            $script:E2eLastSetText -eq 'keep me') `
        'restore retries two transient clipboard-busy failures then succeeds'

    $script:E2eSetTextAttempts = 0
    $deadProvider = @{
        GetDataObject = { New-Object System.Windows.Forms.DataObject }
        GetText = { 'keep me' }
        SetText = {
            param([string]$Text)
            $script:E2eSetTextAttempts++
            throw (New-Object System.IO.IOException('simulated clipboard busy'))
        }
        Clear = { $script:E2eLastClear = $true }
    }
    $deadThrew = $false
    $deadMessage = ''
    try {
        Restore-E2eClipboardText -Provider $deadProvider -SavedText 'keep me' -Retries 3 -DelayMs 1 | Out-Null
    } catch {
        $deadThrew = $true
        $deadMessage = $_.Exception.Message
    }
    & $say ($deadThrew -and $script:E2eSetTextAttempts -eq 3 -and
            $deadMessage -match 'after 3 attempt') `
        'an exhausted restore throws after the bounded retry instead of returning silently'

    $script:E2eSetTextAttempts = 0
    $restoreWarnings = @()
    $journeyRestore = Restore-JourneyClipboard -Provider $deadProvider -SavedText 'keep me' `
        -Retries 2 -DelayMs 1 -WarningVariable restoreWarnings
    & $say ($journeyRestore.StartsWith('failed:') -and $script:E2eSetTextAttempts -eq 2 -and
            @($restoreWarnings).Count -eq 1 -and
            [string]$restoreWarnings[0] -match 'clipboard restore failed after a bounded retry') `
        'a failed journey restore returns failed and emits a visible warning'

    # The early pre-flight SKIP is taken before JourneyDir exists, so it cannot
    # read the later result's clipboard_restore. It must still carry the field
    # (T-0528.md:45): a non-text clipboard is not saved and the result schema is
    # uniform. Invoke-Journey returns here before touching RunDir or the viewer.
    $savedProvider = $script:E2eClipboardProvider
    $script:E2eClipboardProvider = $pictureProvider
    try {
        $fakeJourney = [pscustomobject]@{
            Id = 'selftest-clipboard-preflight'
            Title = 'pre-flight clipboard skip'
            Suite = 'selftest'
            Requires = ''
            NeedsPointerInput = $false
            Definition = [pscustomobject]@{
                steps = @([pscustomobject]@{ kind = 'assert_clipboard' })
            }
        }
        $earlySkip = Invoke-Journey -JourneyInfo $fakeJourney -ViewerHwnd ([IntPtr]::Zero)
    } finally {
        $script:E2eClipboardProvider = $savedProvider
    }
    & $say ($earlySkip.status -eq 'SKIP' -and
            [string]$earlySkip.clipboard_restore -eq 'not_saved') `
        'a pre-flight clipboard skip before JourneyDir exists reports clipboard_restore=not_saved'

    if ($script:ClipboardSelfTestFailures -gt 0) {
        Write-Output ("CLIPBOARD PRECHECK SELFTEST FAILED: checks={0} failures={1}" -f $script:ClipboardSelfTestChecks, $script:ClipboardSelfTestFailures)
        return
    }
    Write-Output ("CLIPBOARD PRECHECK SELFTEST OK: {0} checks" -f $script:ClipboardSelfTestChecks)
}
function Invoke-E2eStep {
    param($Step, [int]$Index, [IntPtr]$Hwnd)
    $kind = [string]$Step.kind
    $description = [string]$Step.description
    if (-not $description) { $description = $kind }
    $detail = ''
    $screenshot = ''
    $shotName = 'screenshots/step-{0:D2}-{1}' -f $Index, $kind

    switch ($kind) {
        'wait_uia' {
            $pattern = [string]$Step.pattern
            $timeoutMs = StepInt $Step 'timeout_ms' 15000
            $deadline = (Get-Date).AddMilliseconds($timeoutMs)
            $found = $false
            while ((Get-Date) -lt $deadline) {
                if (@(Get-ElsByName -Name $pattern -Regex).Count -gt 0) { $found = $true; break }
                if (@(Get-UiProc).Count -eq 0) { throw 'viewer exited while waiting for UIA' }
                Start-Sleep -Milliseconds 250
            }
            if (-not $found) { throw "UIA pattern /$pattern/ not found within $timeoutMs ms" }
            $detail = "found /$pattern/"
        }
        'invoke' {
            $name = [string]$Step.name
            $asRegex = [bool]$Step.regex
            $hits = @(Get-ElsByName -Name $name -Regex:$asRegex -Type ([string]$Step.type))
            if (-not $hits.Count) { throw "invoke target '$name' not found" }
            $line = Invoke-El -Name $name -Regex:$asRegex -Type ([string]$Step.type) `
                -Index (StepInt $Step 'index' 0) -SettleMs (StepInt $Step 'settle_ms' 600)
            $detail = ($line -join ' ')
        }
        'invoke_near' {
            $target = Find-NearElement -Anchor ([string]$Step.anchor) -Name ([string]$Step.name) `
                -MaxDistancePx (StepInt $Step 'max_distance_px' 200) `
                -SameRowTolerancePx (StepInt $Step 'same_row_tolerance_px' 16)
            if (-not $target) {
                throw "'$($Step.name)' not found next to '$($Step.anchor)'"
            }
            $pattern = $null
            if ($target.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) {
                $pattern.Invoke()
                Start-Sleep -Milliseconds (StepInt $Step 'settle_ms' 700)
                $detail = "invoked '$($Step.name)' next to '$($Step.anchor)'"
            } else {
                throw "'$($Step.name)' near '$($Step.anchor)' has no InvokePattern"
            }
        }
        'set_value' {
            $name = [string]$Step.name
            if (@(Get-ElsByName -Name $name -Type ([string]$Step.type)).Count -eq 0) {
                throw "set_value target '$name' not found"
            }
            $line = Set-ElValue -Name $name -Value ([string]$Step.value) -Type ([string]$Step.type) `
                -Index (StepInt $Step 'index' 0)
            if ("$line" -notmatch 'ok now=') { throw "set_value failed: $line" }
            $detail = ($line -join ' ')
        }
        'click' {
            if ($PointerInput) {
                $real = Invoke-RealClickAt -X ([int]$Step.x) -Y ([int]$Step.y) -Hwnd $Hwnd `
                    -SettleMs (StepInt $Step 'settle_ms' 600)
                if ($real.Skip) {
                    return (New-PointerSkipRecord -Index $Index -Kind $kind `
                        -Description $description -Why $real.Skip)
                }
                $detail = $real.Detail
            } else {
                $line = Post-ClickFrames -X ([int]$Step.x) -Y ([int]$Step.y) -Hwnd $Hwnd `
                    -SettleMs (StepInt $Step 'settle_ms' 600)
                $detail = ($line -join ' ')
            }
        }
        'click_el' {
            $hit = @(Get-ElsByName -Name ([string]$Step.name) -Type ([string]$Step.type) -Regex:$([bool]$Step.regex)) |
                Select-Object -First 1
            if (-not $hit) { throw "click_el target '$($Step.name)' not found" }
            $r = $hit.Current.BoundingRectangle
            if ($r.IsEmpty) { throw "click_el target '$($Step.name)' has an empty rectangle" }
            $cx = [int]($r.X + $r.Width / 2.0); $cy = [int]($r.Y + $r.Height / 2.0)
            if ($PointerInput) {
                $origin = Get-WinOrigin $Hwnd
                $real = Invoke-RealClickAt -X ($cx - $origin[0]) -Y ($cy - $origin[1]) `
                    -Hwnd $Hwnd -SettleMs (StepInt $Step 'settle_ms' 600)
                if ($real.Skip) {
                    return (New-PointerSkipRecord -Index $Index -Kind $kind `
                        -Description $description -Why $real.Skip)
                }
                $detail = "target='$($Step.name)' screen=($cx,$cy) $($real.Detail)"
            } else {
                $line = Click-Screen -X $cx -Y $cy -Hwnd $Hwnd -SettleMs (StepInt $Step 'settle_ms' 600)
                $detail = "target='$($Step.name)' screen=($cx,$cy) $($line -join ' ')"
            }
        }
        'harness_click' {
            try { [void][RvW]::SetForegroundWindow($Hwnd) } catch { }
            try { (Get-UiRoot $Hwnd).SetFocus() } catch { }
            Start-Sleep -Milliseconds 120
            $line = Click-Pt -X ([int]$Step.x) -Y ([int]$Step.y) -Hwnd $Hwnd `
                -SettleMs (StepInt $Step 'settle_ms' 600)
            $detail = ($line -join ' ')
        }
        'click_page_fraction' {
            $boundShot = 'screenshots/page-bounds-{0:D2}' -f $Index
            Shot -Name $boundShot | Out-Null
            $png = Join-Path $script:RvDir ($boundShot + '.png')
            $bounds = Get-PageBoundsFromImage -Png $png
            if (-not $bounds) { throw "could not detect the white page rectangle in $png" }
            $x = [int]($bounds[0] + $bounds[2] * [double]$Step.fx)
            $y = [int]($bounds[1] + $bounds[3] * [double]$Step.fy)
            if ($PointerInput) {
                $real = Invoke-RealClickAt -X $x -Y $y -Hwnd $Hwnd `
                    -SettleMs (StepInt $Step 'settle_ms' 700)
                if ($real.Skip) {
                    return (New-PointerSkipRecord -Index $Index -Kind $kind `
                        -Description $description -Why $real.Skip)
                }
                $detail = "page=($($bounds[0]),$($bounds[1]),$($bounds[2])x$($bounds[3])) click=($x,$y) $($real.Detail)"
            } else {
                $line = Post-ClickFrames -X $x -Y $y -Hwnd $Hwnd -SettleMs (StepInt $Step 'settle_ms' 700)
                $detail = "page=($($bounds[0]),$($bounds[1]),$($bounds[2])x$($bounds[3])) click=($x,$y) $($line -join ' ')"
            }
        }
        'type' {
            $line = Post-Text -Text ([string]$Step.text) -Hwnd $Hwnd
            $detail = ($line -join ' ')
        }
        'key' {
            $keys = @($Step.keys)
            if (-not $keys.Count) { $keys = @([string]$Step.vk) }
            $line = Post-Chord -Keys $keys -Hwnd $Hwnd -SettleMs (StepInt $Step 'settle_ms' 700)
            $detail = ($line -join ' ')
        }
        'wheel' {
            $notches = StepInt $Step 'notches' -3
            if ($PointerInput) {
                $real = Invoke-RealWheelAt -X ([int]$Step.x) -Y ([int]$Step.y) -Notches $notches `
                    -Hwnd $Hwnd -SettleMs (StepInt $Step 'settle_ms' 600)
                if ($real.Skip) {
                    return (New-PointerSkipRecord -Index $Index -Kind $kind `
                        -Description $description -Why $real.Skip)
                }
                $detail = $real.Detail
            } else {
                $line = Wheel-Pt -X ([int]$Step.x) -Y ([int]$Step.y) -Notches $notches `
                    -Hwnd $Hwnd -SettleMs (StepInt $Step 'settle_ms' 600)
                $detail = ($line -join ' ')
            }
        }
        'drag' {
            if ($PointerInput) {
                $real = Invoke-RealDragAt -X1 ([int]$Step.x1) -Y1 ([int]$Step.y1) `
                    -X2 ([int]$Step.x2) -Y2 ([int]$Step.y2) -Hwnd $Hwnd `
                    -SettleMs (StepInt $Step 'settle_ms' 600)
                if ($real.Skip) {
                    return (New-PointerSkipRecord -Index $Index -Kind $kind `
                        -Description $description -Why $real.Skip)
                }
                $detail = $real.Detail
            } else {
                $line = Post-DragFrames -X1 ([int]$Step.x1) -Y1 ([int]$Step.y1) -X2 ([int]$Step.x2) -Y2 ([int]$Step.y2) `
                    -Hwnd $Hwnd -SettleMs (StepInt $Step 'settle_ms' 600)
                $detail = ($line -join ' ')
            }
        }
        'assert_uia' {
            $pattern = [string]$Step.pattern
            $hits = @(Get-ElsByName -Name $pattern -Regex -Type ([string]$Step.type))
            $min = if ($null -ne $Step.min_hits) { [int]$Step.min_hits } else { 1 }
            if ($hits.Count -lt $min) {
                throw "expected at least $min UIA element(s) matching /$pattern/, found $($hits.Count)"
            }
            if ($Step.absent) {
                $absent = @(Get-ElsByName -Name ([string]$Step.absent) -Regex)
                if ($absent.Count -gt 0) { throw "unexpected UIA element(s) matching /$($Step.absent)/" }
            }
            $sample = @($hits | Select-Object -First 3 | ForEach-Object { $_.Current.Name }) -join ' | '
            $detail = "hits=$($hits.Count) sample=$sample"
        }
        'assert_near_uia' {
            $anchor = [string]$Step.anchor
            $names = @($Step.names)
            $maxDistance = StepInt $Step 'max_distance_px' 200
            $rowTolerance = StepInt $Step 'same_row_tolerance_px' 16
            $missing = @()
            foreach ($name in $names) {
                $allHits = @(Get-ElsByName -Name $name -Type 'Button')
                if (-not $allHits.Count) {
                    $missing += "$name (not found)"
                    continue
                }
                $near = Find-NearElement -Anchor $anchor -Name $name `
                    -MaxDistancePx $maxDistance -SameRowTolerancePx $rowTolerance
                if (-not $near) {
                    $missing += "$name (found but not next to $anchor)"
                }
            }
            if ($missing.Count) {
                throw "controls next to '$anchor' not found: $($missing -join '; ')"
            }
            $detail = "found $($names -join ', ') next to '$anchor'"
        }
        'save_as' {
            $target = Resolve-Tokens ([string]$Step.path)
            $timeoutMs = StepInt $Step 'timeout_ms' 10000
            $deadline = (Get-Date).AddMilliseconds($timeoutMs)
            $found = $false
            while ((Get-Date) -lt $deadline) {
                if (@(Get-Dialogs | Where-Object { [RvW]::Class($_) -eq '#32770' }).Count -gt 0) {
                    $found = $true; break
                }
                Start-Sleep -Milliseconds 250
            }
            if (-not $found) { throw 'Save As dialog did not appear' }
            $line = Fill-FileDialog -Path $target -SettleMs (StepInt $Step 'settle_ms' 2500)
            if (-not (Test-Path -LiteralPath $target -PathType Leaf)) {
                throw "Save As did not create $target"
            }
            $detail = ($line -join ' ')
        }
        'assert_clipboard' {
            try {
                $text = [string](& $script:E2eClipboardProvider.GetText)
            } catch {
                return [pscustomobject]@{
                    index = $Index; kind = $kind; description = $description
                    status = 'SKIP'; reason = 'clipboard_unreadable'
                    detail = $_.Exception.Message; screenshot = ''
                }
            }
            if ($Step.contains -and $text -notlike "*$($Step.contains)*") {
                throw "clipboard does not contain '$($Step.contains)'"
            }
            $detail = "clipboard length=$($text.Length)"
        }
        'assert_file_text' {
            $file = Resolve-Tokens ([string]$Step.file)
            $result = Invoke-CliText -File $file
            if ($result.ExitCode -ne 0) { throw "pdfxi text exited $($result.ExitCode): $($result.Text.Trim())" }
            if ($Step.contains -and $result.Text -notlike "*$($Step.contains)*") {
                throw "saved file does not contain '$($Step.contains)': $($result.Text.Trim())"
            }
            $detail = "pdfxi text ok: $($result.Text.Trim())"
        }
        'assert_no_hang' {
            $procs = @(Get-UiProc)
            if (-not $procs.Count) { throw 'viewer is not running' }
            $window = Get-UiWin
            if ([RvW]::IsHungAppWindow($window)) { throw 'viewer window is hung' }
            $detail = "pid=$($procs[0].Id) responding=$($procs[0].Responding)"
        }
        'shot' {
            $line = Shot -Name $shotName
            $screenshot = (Join-Path $script:RvDir "$shotName.png") -replace '/', '\'
            $detail = ($line -join ' ')
        }
        'assert_pixels' {
            $line = Shot -Name $shotName
            $screenshot = (Join-Path $script:RvDir "$shotName.png") -replace '/', '\'
            if (-not (Test-Path -LiteralPath $screenshot)) { throw "screenshot was not written: $screenshot" }
            $detail = ($line -join ' ')
        }
        'end' {
            $detail = 'journey end'
        }
        default {
            throw "unknown step kind '$kind'"
        }
    }

    return [pscustomobject]@{
        index       = $Index
        kind        = $kind
        description = $description
        status      = 'PASS'
        detail      = $detail
        screenshot  = $screenshot
    }
}

function Get-OcrAvailable {
    # A2 journeys declare requires: windows_ocr. Check the language data without
    # injecting input or launching a UI tool.
    $candidates = @(
        (Join-Path $env:SystemRoot 'System32\en-US\Windows.Media.Ocr.dll.mui'),
        (Join-Path $env:SystemRoot 'System32\Windows.Media.Ocr.dll')
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) { return $true }
    }
    return $false
}

function Invoke-Journey {
    param($JourneyInfo, [IntPtr]$ViewerHwnd)
    $definition = $JourneyInfo.Definition
    $id = $JourneyInfo.Id
    Write-Host "JOURNEY $id suite=$($JourneyInfo.Suite) requires=$($JourneyInfo.Requires) pointer=$($JourneyInfo.NeedsPointerInput)"

    # Report a capability skip, never a failure: a headless host cannot click,
    # so pointer journeys are unproven here rather than genuinely reproduced.
    if ($JourneyInfo.NeedsPointerInput -and -not $PointerInput) {
        return [pscustomobject]@{
            id = $id; title = $JourneyInfo.Title; suite = $JourneyInfo.Suite
            requires = $JourneyInfo.Requires; status = 'SKIP'
            reason = 'pointer_input_unavailable'; steps = @(); screenshots = @()
            failing_step = ''; needs_pointer_input = $true
        }
    }

    if ($JourneyInfo.Requires -eq 'windows_ocr' -and -not (Get-OcrAvailable)) {
        return [pscustomobject]@{
            id = $id; title = $JourneyInfo.Title; suite = $JourneyInfo.Suite
            requires = $JourneyInfo.Requires; status = 'SKIP'; reason = 'windows_ocr unavailable'
            steps = @(); screenshots = @(); failing_step = ''
            needs_pointer_input = [bool]$JourneyInfo.NeedsPointerInput
        }
    }

    # A clipboard journey saves and restores the text value only. A non-text
    # clip, or a locked/unreadable clipboard, skips before the viewer starts so
    # the journey cannot destroy it and a lock is not reported as a failure.
    $needsClipboard = @($definition.steps | Where-Object { $_.kind -eq 'assert_clipboard' }).Count -gt 0
    if ($needsClipboard) {
        $clipboardCheck = Test-PdfxiClipboardTextOnly -Provider $script:E2eClipboardProvider
        if (-not $clipboardCheck.Ok) {
            return [pscustomobject]@{
                id = $id; title = $JourneyInfo.Title; suite = $JourneyInfo.Suite
                requires = $JourneyInfo.Requires; status = 'SKIP'
                reason = $clipboardCheck.Reason; steps = @(); screenshots = @()
                failing_step = ''; needs_pointer_input = [bool]$JourneyInfo.NeedsPointerInput
                clipboard_restore = 'not_saved'
            }
        }
    }

    $script:JourneyDir = Join-Path $script:RunDir $id
    $script:ProfileDir = Join-Path $script:JourneyDir 'profile'
    $script:ProfileTemp = Join-Path $script:ProfileDir 'Temp'
    foreach ($path in @(
        (Join-Path $script:ProfileDir 'AppData\PDFXI'),
        (Join-Path $script:ProfileDir 'LocalAppData\PDFXI\logs'),
        $script:ProfileTemp,
        (Join-Path $script:JourneyDir 'screenshots'),
        (Join-Path $script:JourneyDir 'logs')
    )) { New-Item -ItemType Directory -Force -Path $path | Out-Null }

    Copy-Item -LiteralPath $JourneyInfo.Path -Destination (Join-Path $script:JourneyDir 'journey.json') -Force
    if ($null -ne $definition.fixtures_to_copy) {
        foreach ($pair in $definition.fixtures_to_copy) {
            $source = Resolve-Tokens ([string]$pair.from)
            $target = Resolve-Tokens ([string]$pair.to)
            $parent = Split-Path $target -Parent
            if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
            Copy-Item -LiteralPath $source -Destination $target -Force
            Write-Host "FIXTURE COPY $source -> $target"
        }
    }
    if ($null -ne $definition.seed_recents) {
        Seed-Library -Count ([int]$definition.seed_recents) | Out-Null
    }

    $RvDirWas = $script:RvDir
    $script:RvDir = $script:JourneyDir
    $appDataWas = $env:APPDATA; $localWas = $env:LOCALAPPDATA
    $tempWas = $env:TEMP; $tmpWas = $env:TMP
    $steps = @(); $screenshots = @(); $failing = ''
    $skipReason = ''
    $clipboardStep = $needsClipboard
    $savedClipboard = $null
    $clipboardSaved = $false
    $clipboardRestore = if ($needsClipboard) { 'not_saved' } else { 'not_applicable' }
    try {
        Add-Type -AssemblyName System.Windows.Forms
        if ($clipboardStep) {
            # Re-check at the moment of the save: the clipboard may have changed
            # since the journey pre-flight. A non-text or locked clipboard is
            # left untouched and the journey becomes a SKIP.
            $clipboardCheck = Test-PdfxiClipboardTextOnly -Provider $script:E2eClipboardProvider
            if ($clipboardCheck.Ok) {
                try {
                    $savedClipboard = [string](& $script:E2eClipboardProvider.GetText)
                    $clipboardSaved = $true
                } catch {
                    $skipReason = "clipboard_unreadable: $($_.Exception.Message)"
                }
            } else {
                $skipReason = $clipboardCheck.Reason
            }
        }
        if ($skipReason) {
            return [pscustomobject]@{
                id = $id; title = $JourneyInfo.Title; suite = $JourneyInfo.Suite
                requires = $JourneyInfo.Requires; status = 'SKIP'
                reason = $skipReason; steps = @(); screenshots = @()
                failing_step = ''; dir = $script:JourneyDir
                needs_pointer_input = [bool]$JourneyInfo.NeedsPointerInput
                clipboard_restore = $clipboardRestore
            }
        }
        $env:APPDATA = Join-Path $script:ProfileDir 'AppData'
        $env:LOCALAPPDATA = Join-Path $script:ProfileDir 'LocalAppData'
        $env:TEMP = $script:ProfileTemp
        $env:TMP = $script:ProfileTemp
        $arguments = @()
        if ($definition.launch -and $definition.launch.args) {
            foreach ($arg in $definition.launch.args) {
                $resolved = Resolve-Tokens ([string]$arg)
                if ($resolved -match '\s') { $resolved = '"{0}"' -f $resolved }
                $arguments += $resolved
            }
        }
        # Pin every window lookup to the process this run starts. The owner may
        # have another viewer from the same executable open; that one is never
        # clicked, focused or closed.
        $script:E2ePid = 0
        $startLine = Start-Ui -ArgList $arguments -WaitMs 2500 -Width 1600 -Height 1000
        $pidMatch = [regex]::Match((@($startLine) -join ' '), 'pid=(\d+)')
        if ($pidMatch.Success) { $script:E2ePid = [int]$pidMatch.Groups[1].Value }
        Add-Content -LiteralPath (Join-Path $script:JourneyDir 'logs\journey.log') -Value ($startLine -join ' ')
        # The child inherited the isolated environment during Start-Ui; restore
        # the parent variables immediately afterwards.
        $env:APPDATA = $appDataWas; $env:LOCALAPPDATA = $localWas
        $env:TEMP = $tempWas; $env:TMP = $tmpWas

        $window = Get-UiWin
        Add-Content -LiteralPath (Join-Path $script:JourneyDir 'logs\journey.log') `
            -Value "WINDOW hwnd=$window dpi=$([RvW]::GetDpiForWindow($window))"

        # A shared-folder journey is meaningful only when the rail actually
        # exposes the Shared button. Probe the journey's own viewer window with
        # UIA (no input) for up to ~3 s. If it is absent the capability is not
        # available on this host, so report an explicit SKIP with no steps
        # instead of a false failure at the first `invoke`. Other journeys are
        # never probed and never skipped by this rule.
        if ($JourneyInfo.Requires -eq 'shared_folder') {
            $deadline = (Get-Date).AddMilliseconds(3000)
            $sharedFound = $false
            while ((Get-Date) -lt $deadline) {
                if (@(Get-ElsByName -Name 'Shared' -Type 'Button' -Hwnd $window).Count -gt 0) {
                    $sharedFound = $true; break
                }
                if (@(Get-UiProc).Count -eq 0) { break }
                Start-Sleep -Milliseconds 250
            }
            if (-not $sharedFound) { $skipReason = 'shared_folder_unavailable' }
        }

        $index = 0
        if (-not $skipReason) {
        foreach ($step in $definition.steps) {
            $index++
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            $record = $null
            try {
                $record = Invoke-E2eStep -Step $step -Index $index -Hwnd $window
            } catch {
                $record = [pscustomobject]@{
                    index = $index; kind = ([string]$step.kind)
                    description = ([string]$step.description)
                    status = 'FAIL'; detail = $_.Exception.Message; screenshot = ''
                }
                $shotName = 'screenshots/failure-step-{0:D2}-{1}' -f $index, (($step.kind -replace '[^A-Za-z0-9]', ''))
                try { Shot -Name $shotName | Out-Null; $record.screenshot = (Join-Path $script:RvDir "$shotName.png") -replace '/', '\' } catch { }
                try {
                    $tree = Get-TreeLines
                    [System.IO.File]::WriteAllLines(
                        (Join-Path $script:JourneyDir 'logs\failure-uia-tree.txt'), [string[]]$tree)
                } catch { }
                try {
                    $tail = Get-Content -LiteralPath (Join-Path $script:RvDir 'ui-stderr.txt') -Tail 30
                    [System.IO.File]::WriteAllLines(
                        (Join-Path $script:JourneyDir 'logs\failure-stderr.txt'), [string[]]$tail)
                } catch { }
                $failing = "$($index):$($step.kind): $($step.description)"
            }
            $sw.Stop()
            $record | Add-Member -NotePropertyName elapsed_ms -NotePropertyValue ([int]$sw.ElapsedMilliseconds) -Force
            $steps += $record
            if ($record.screenshot) { $screenshots += $record.screenshot }
            if ($record.status -eq 'SKIP') {
                # A refused real pointer step is an environmental skip, never a
                # pass and never a product failure.
                $skipReason = if ($record.reason) { [string]$record.reason } else { 'pointer_focus_unavailable' }
                break
            }
            if ($record.status -eq 'FAIL') { break }
        }
        } # end if (-not $skipReason)
        $status = if ($skipReason) { 'SKIP' }
            elseif ($steps.Count -and @($steps | Where-Object { $_.status -eq 'FAIL' }).Count) { 'FAIL' }
            else { 'PASS' }
    } finally {
        if ($clipboardStep -and $clipboardSaved) {
            $clipboardRestore = Restore-JourneyClipboard -Provider $script:E2eClipboardProvider `
                -SavedText $savedClipboard -Retries 5 -DelayMs 200
            if ($clipboardRestore.StartsWith('failed:')) {
                try {
                    Add-Content -LiteralPath (Join-Path $script:JourneyDir 'logs\journey.log') `
                        -Value "WARNING: clipboard restore failed after a bounded retry: $($clipboardRestore.Substring(8))"
                } catch { }
            }
        }
        try { Stop-Ui -WaitMs 4000 -Force | Out-Null } catch { }
        $env:APPDATA = $appDataWas; $env:LOCALAPPDATA = $localWas
        $env:TEMP = $tempWas; $env:TMP = $tmpWas
        $script:RvDir = $RvDirWas
    }

    return [pscustomobject]@{
        id = $id; title = $JourneyInfo.Title; suite = $JourneyInfo.Suite
        requires = $JourneyInfo.Requires; bug = ([string]$definition.bug)
        status = $status; reason = $skipReason; steps = $steps; screenshots = $screenshots
        failing_step = $failing; dir = $script:JourneyDir
        needs_pointer_input = [bool]$JourneyInfo.NeedsPointerInput
        clipboard_restore = $clipboardRestore
    }
}

function Write-Reports {
    param($Results, [string]$ReportPath, [string]$TriagePath, [string]$MarkdownPath)
    $summary = [ordered]@{
        passed  = @($Results | Where-Object { $_.status -eq 'PASS' }).Count
        failed  = @($Results | Where-Object { $_.status -eq 'FAIL' }).Count
        skipped = @($Results | Where-Object { $_.status -eq 'SKIP' }).Count
    }
    $report = [ordered]@{
        schema_version = 1
        suite          = $Suite
        pointer_input  = [bool]$PointerInput
        exe            = $script:ViewerPath
        cli            = $script:CliPath
        run_id         = $script:RunId
        started_utc    = $script:StartedUtc
        finished_utc   = (Get-Date).ToUniversalTime().ToString('o')
        summary        = $summary
        journeys       = $Results
    }
    $report | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $ReportPath -Encoding UTF8

    $md = @('# PDFXI e2e report', '', "- run_id: $($script:RunId)", "- suite: $Suite",
        "- pointer_input: $([bool]$PointerInput)",
        "- exe: $($script:ViewerPath)", "- passed: $($summary.passed)",
        "- failed: $($summary.failed)", "- skipped: $($summary.skipped)", '',
        '| Journey | Suite | Requires | Status | Reason | Failing step |',
        '|---|---|---|---|---|---|')
    foreach ($item in $Results) {
        $md += "| $($item.id) | $($item.suite) | $($item.requires) | $($item.status) | $($item.reason) | $($item.failing_step) |"
    }
    $md += @('', 'JSON report: `report.json`. Triage: `triage.md`.')
    $md | Set-Content -LiteralPath $MarkdownPath -Encoding UTF8

    $triage = @('# PDFXI e2e triage', '')
    $failures = @($Results | Where-Object { $_.status -eq 'FAIL' })
    if (-not $failures.Count) {
        $triage += 'No failing journeys in this run.'
    }
    $skips = @($Results | Where-Object { $_.status -eq 'SKIP' })
    if ($skips.Count) {
        $triage += @('', '## Skipped journeys (capability unavailable, not a failure)', '')
        foreach ($item in $skips) { $triage += "- $($item.id): $($item.reason)" }
        $triage += ''
    }
    $restoreWarnings = @($Results | Where-Object {
        $_.clipboard_restore -and ([string]$_.clipboard_restore).StartsWith('failed:') })
    if ($restoreWarnings.Count) {
        $triage += @('', '## Clipboard restore warnings (harness, not a product failure)', '')
        foreach ($item in $restoreWarnings) { $triage += "- $($item.id): $($item.clipboard_restore)" }
        $triage += ''
    }
    foreach ($item in $failures) {
        $failedStep = @($item.steps | Where-Object { $_.status -eq 'FAIL' } | Select-Object -First 1)
        $triage += @(
            "## $($item.id)",
            '',
            "- suite: $($item.suite)",
            "- tracker item: $($item.bug) (do not assign a BUG-NNN from the runner)",
            "- failing step: $($item.failing_step)",
            "- expected: $($failedStep.description)",
            "- actual: $($failedStep.detail)",
            "- screenshot: $($failedStep.screenshot)",
            "- artifacts: $($item.dir)",
            '',
            'Suggested bug entry: TBD (needs human triage).',
            ''
        )
    }
    $triage | Set-Content -LiteralPath $TriagePath -Encoding UTF8
}

# --- main -------------------------------------------------------------------

if (-not (Test-NoInputInjection)) {
    Write-Output $script:StaticCheckDetail
    exit 2
}
Write-Output $script:StaticCheckDetail
if ($SelfCheckOnly) { exit 0 }
if ($PointerSelfTestOnly) {
    Invoke-PointerSelfTest
    if ($script:PointerSelfTestFailures -gt 0) { exit 1 }
    exit 0
}
if ($ClipboardSelfTestOnly) {
    Invoke-ClipboardSelfTest
    if ($script:ClipboardSelfTestFailures -gt 0) { exit 1 }
    exit 0
}

Load-Journeys
$journeys = $script:AllJourneys
# Coverage is a pure static gate: it needs the journey definitions but never a
# viewer or CLI. Dispatch it before any exe resolution so -Coverage works on a
# machine with no installed build. -List and normal runs are unaffected.
if ($Coverage) {
    Invoke-CapabilityCoverage -Journeys $journeys -ExpectExtra $CoverageExpectExtra
    exit $script:CoverageExitCode
}
if ($List) {
    Write-Output 'SUITE    ID                             REQUIRES       POINTER TITLE'
    foreach ($item in $journeys) {
        $req = if ($item.Requires) { $item.Requires } else { '-' }
        $pointer = if ($item.NeedsPointerInput) { 'yes' } else { '-' }
        $line = '{0,-8} {1,-31} {2,-14} {3,-7} {4}' -f @($item.Suite, $item.Id, $req, $pointer, $item.Title)
        Write-Output $line
    }
    $pointerCount = @($journeys | Where-Object { $_.NeedsPointerInput }).Count
    Write-Output ("E2E LIST OK: {0} journeys ({1} pointer_input; use -PointerInput on an interactive host)" -f $journeys.Count, $pointerCount)
    exit 0
}

if ($Journey) {
    $wanted = @($Journey -split ',')
    $selected = @($journeys | Where-Object { $wanted -contains $_.Id })
} else {
    $selected = @($journeys | Where-Object { $_.Suite -eq $Suite })
}
if (-not $selected.Count) {
    Write-Output "E2E FAILED: no journeys selected (suite=$Suite journey=$Journey)"
    exit 1
}

if (-not $Exe) { $Exe = Join-Path $env:LOCALAPPDATA 'Programs\PDFXI\pdfxi-ui.exe' }
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    Write-Output "E2E FAILED: viewer not found: $Exe"
    exit 1
}
$script:ViewerPath = (Resolve-Path -LiteralPath $Exe).Path
# Stop before the first journey window when the viewer cannot load PDFium.
. (Join-Path $PSScriptRoot 'pdfium-preflight.ps1')
$PdfiumPath = Assert-ViewerPdfium -Exe $script:ViewerPath -PdfiumPath $PdfiumPath
if (-not $Cli) {
    $candidate = Join-Path (Split-Path $script:ViewerPath -Parent) 'pdfxi.exe'
    if (Test-Path -LiteralPath $candidate -PathType Leaf) { $Cli = $candidate }
}
$script:CliPath = if ($Cli) { (Resolve-Path -LiteralPath $Cli).Path } else { '' }

# ui-harness.ps1 resets $script:RvDir/$script:RvUi/$script:RvCli when it is
# dot-sourced. Save and restore the runner's own values so a later harness
# default cannot redirect screenshots or the viewer path.
$rvDirBeforeHarness = $script:RvDir
$rvCliBeforeHarness = $script:RvCli
. (Join-Path $PSScriptRoot 'ui-harness.ps1')
if ($rvDirBeforeHarness) { $script:RvDir = $rvDirBeforeHarness }
if ($rvCliBeforeHarness) { $script:RvCli = $rvCliBeforeHarness }
$script:RvUi = $script:ViewerPath
$script:E2ePid = 0

# Replace the harness lookups with pid-pinned versions. Only the process this
# run started may be focused, clicked, screenshotted or closed.
function Get-UiProc {
    $procs = @(Get-Process pdfxi-ui -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $script:RvUi })
    return @(Select-OwnedProcess -Processes $procs -ExpectedPid $script:E2ePid)
}

function Get-UiWin {
    $procs = @(Get-UiProc)
    if (-not $procs.Count) { throw 'the runner-started pdfxi-ui is not running' }
    $best = [IntPtr]::Zero; $area = 0
    foreach ($process in $procs) {
        foreach ($h in [RvW]::WindowsOf([uint32]$process.Id)) {
            $r = New-Object RvW+RECT
            [void][RvW]::GetWindowRect($h, [ref]$r)
            $a = ($r.R - $r.L) * ($r.B - $r.T)
            if ($a -gt $area) { $area = $a; $best = $h }
        }
    }
    if ($best -eq [IntPtr]::Zero) { throw 'no visible window for the runner-started viewer' }
    return $best
}

$script:StartedUtc = (Get-Date).ToUniversalTime().ToString('o')
# The clipboard boundary the journey pre-flight, save, restore and
# assert_clipboard step all use. Creating it only Add-Type loads WinForms; it
# does not read or write the clipboard.
$script:E2eClipboardProvider = New-E2eClipboardProvider
$baseOut = Resolve-E2ePath $OutDir
if (-not $baseOut) { $baseOut = Join-Path $script:Root 'target\e2e' }
$script:RunId = 'e2e-{0}-{1}' -f $Suite, (Get-Date -Format 'yyyyMMdd-HHmmss')
$script:RunDir = Join-Path $baseOut $script:RunId
New-Item -ItemType Directory -Force -Path $script:RunDir | Out-Null
Write-Output "E2E RUN $($script:RunDir)"

$results = @()
foreach ($item in $selected) {
    $result = Invoke-Journey -JourneyInfo $item -ViewerHwnd ([IntPtr]::Zero)
    $results += $result
    $statusText = if ($result.reason) { "$($result.status) ($($result.reason))" } else { [string]$result.status }
    Write-Output ("JOURNEY {0} {1} failing_step={2}" -f $result.id, $statusText, $result.failing_step)
}

Write-Reports -Results $results -ReportPath (Join-Path $script:RunDir 'report.json') `
    -TriagePath (Join-Path $script:RunDir 'triage.md') `
    -MarkdownPath (Join-Path $script:RunDir 'report.md')

$failed = @($results | Where-Object { $_.status -eq 'FAIL' }).Count
if ($failed -gt 0) {
    Write-Output "E2E FAILED: $failed journey(s) failed; report=$($script:RunDir)\report.json"
    exit 1
}
Write-Output "E2E OK: report=$($script:RunDir)\report.json"
exit 0
